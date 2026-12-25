//! BTF, the compact type format of the Linux kernel
//! (Documentation/bpf/btf.rst), read into a [`TypeTable`].

use std::collections::HashMap;

use crate::elf;
use crate::error::ProfileError;
use crate::types::{Field, Layout, TypeTable};

const MAGIC: u16 = 0xeb9f;
/// Anonymous types nested deeper than any kernel's: a loop in broken BTF.
const DEEPEST: u32 = 32;

const INT: u32 = 1;
const PTR: u32 = 2;
const ARRAY: u32 = 3;
const STRUCT: u32 = 4;
const UNION: u32 = 5;
const ENUM: u32 = 6;
const FWD: u32 = 7;
const TYPEDEF: u32 = 8;
const VOLATILE: u32 = 9;
const CONST: u32 = 10;
const RESTRICT: u32 = 11;
const FUNC: u32 = 12;
const FUNC_PROTO: u32 = 13;
const VAR: u32 = 14;
const DATASEC: u32 = 15;
const FLOAT: u32 = 16;
const DECL_TAG: u32 = 17;
const TYPE_TAG: u32 = 18;
const ENUM64: u32 = 19;

#[derive(Clone, Copy)]
struct Type {
    name: u32,
    kind: u32,
    flag: bool,
    length: usize,
    /// The size of the type, or the type it refers to.
    word: u32,
    /// Where what follows the header starts in the type section.
    rest: usize,
}

struct Btf<'a> {
    types: &'a [u8],
    strings: &'a [u8],
    all: Vec<Type>,
    /// The name an anonymous structure has through a typedef.
    typedefs: HashMap<u32, u32>,
}

fn word(bytes: &[u8], at: usize) -> Result<u32, ProfileError> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| ProfileError::Btf(format!("cut off at {at:#x}")))
}

impl<'a> Btf<'a> {
    fn open(data: &'a [u8]) -> Result<Self, ProfileError> {
        if data.get(..2) != Some(&MAGIC.to_le_bytes()) {
            return Err(ProfileError::Btf("no little-endian magic".into()));
        }
        let header = word(data, 4)? as usize;
        let section = |offset: usize, length: usize| {
            let start = header.checked_add(word(data, offset)? as usize);
            let end = start.and_then(|s| s.checked_add(word(data, length).ok()? as usize));
            start
                .zip(end)
                .and_then(|(s, e)| data.get(s..e))
                .ok_or_else(|| ProfileError::Btf("a section outside the data".into()))
        };
        let mut btf = Btf {
            types: section(8, 12)?,
            strings: section(16, 20)?,
            all: vec![Type {
                name: 0,
                kind: 0,
                flag: false,
                length: 0,
                word: 0,
                rest: 0,
            }],
            typedefs: HashMap::new(),
        };
        btf.index()?;
        Ok(btf)
    }

    fn index(&mut self) -> Result<(), ProfileError> {
        let mut at = 0;
        while at < self.types.len() {
            let info = word(self.types, at + 4)?;
            let this = Type {
                name: word(self.types, at)?,
                kind: (info >> 24) & 0x1f,
                flag: info >> 31 == 1,
                length: (info & 0xffff) as usize,
                word: word(self.types, at + 8)?,
                rest: at + 12,
            };
            let follows = match this.kind {
                INT | VAR | DECL_TAG => 4,
                ARRAY => 12,
                STRUCT | UNION | DATASEC | ENUM64 => 12 * this.length,
                ENUM | FUNC_PROTO => 8 * this.length,
                PTR | FWD | TYPEDEF | VOLATILE | CONST | RESTRICT | FUNC | FLOAT | TYPE_TAG => 0,
                other => return Err(ProfileError::Btf(format!("unknown kind {other}"))),
            };
            if this.kind == TYPEDEF {
                self.typedefs.insert(this.word, this.name);
            }
            self.all.push(this);
            at = this.rest + follows;
        }
        Ok(())
    }

    fn text(&self, at: u32) -> &'a str {
        let from = self.strings.get(at as usize..).unwrap_or_default();
        let end = from.iter().position(|b| *b == 0).unwrap_or(from.len());
        std::str::from_utf8(&from[..end]).unwrap_or_default()
    }

    /// Past typedefs and qualifiers to the type itself.
    fn resolve(&self, mut id: u32) -> (u32, Type) {
        for _ in 0..DEEPEST {
            match self.all.get(id as usize) {
                Some(t) if matches!(t.kind, TYPEDEF | VOLATILE | CONST | RESTRICT | TYPE_TAG) => {
                    id = t.word
                }
                Some(t) => return (id, *t),
                None => break,
            }
        }
        (0, self.all[0])
    }

    fn named(&self, id: u32, t: &Type) -> Option<String> {
        let own = self.text(t.name);
        if !own.is_empty() {
            return Some(own.to_owned());
        }
        let alias = self.text(*self.typedefs.get(&id)?);
        (!alias.is_empty()).then(|| alias.to_owned())
    }

    fn size(&self, id: u32, depth: u32) -> u32 {
        let (_, t) = self.resolve(id);
        match t.kind {
            INT | STRUCT | UNION | ENUM | ENUM64 | FLOAT => t.word,
            PTR => 8,
            ARRAY if depth < DEEPEST => {
                let element = word(self.types, t.rest).unwrap_or(0);
                let count = word(self.types, t.rest + 8).unwrap_or(0);
                self.size(element, depth + 1).saturating_mul(count)
            }
            _ => 0,
        }
    }

    fn integer(&self, t: &Type) -> String {
        let name = self.text(t.name);
        match (name, t.word) {
            ("char", _) => "char".into(),
            ("_Bool", _) => "bool".into(),
            (_, size @ (1 | 2 | 4 | 8)) => {
                let sign = if name.contains("unsigned") { 'u' } else { 's' };
                format!("{sign}{}", size * 8)
            }
            _ => name.to_owned(),
        }
    }

    /// The type as [`Field::ty`] writes it. `anonymous` names a structure that has no name.
    fn describe(&self, id: u32, anonymous: &str, depth: u32) -> String {
        let (id, t) = self.resolve(id);
        if depth > DEEPEST {
            return "?".into();
        }
        match t.kind {
            0 => "void".into(),
            INT | FLOAT => self.integer(&t),
            PTR => format!("*{}", self.describe(t.word, "?", depth + 1)),
            ARRAY => {
                let element = word(self.types, t.rest).unwrap_or(0);
                let count = word(self.types, t.rest + 8).unwrap_or(0);
                format!("{}[{count}]", self.describe(element, anonymous, depth + 1))
            }
            STRUCT | UNION | FWD => self.named(id, &t).unwrap_or_else(|| anonymous.to_owned()),
            ENUM | ENUM64 => format!("{}{}", if t.flag { 's' } else { 'u' }, t.word * 8),
            FUNC_PROTO => "fn".into(),
            _ => "?".into(),
        }
    }

    /// The structure behind a member's type, through any array, if it has no name.
    fn anonymous_inside(&self, mut id: u32) -> Option<Type> {
        for _ in 0..DEEPEST {
            let (at, t) = self.resolve(id);
            match t.kind {
                ARRAY => id = word(self.types, t.rest).ok()?,
                STRUCT | UNION if self.named(at, &t).is_none() => return Some(t),
                _ => return None,
            }
        }
        None
    }

    /// Adds the members of `t`, which starts `base` bits into `name`.
    fn members(
        &self,
        name: &str,
        t: &Type,
        base: u32,
        depth: u32,
        layout: &mut Layout,
        table: &mut TypeTable,
    ) -> Result<(), ProfileError> {
        for member in 0..t.length {
            let at = t.rest + member * 12;
            let field = self.text(word(self.types, at)?);
            let id = word(self.types, at + 4)?;
            let place = word(self.types, at + 8)?;
            let (bit, width) = if t.flag {
                (place & 0x00ff_ffff, place >> 24)
            } else {
                (place, 0)
            };
            let bit = base + bit;
            if field.is_empty() {
                let (_, inner) = self.resolve(id);
                if matches!(inner.kind, STRUCT | UNION) && depth < DEEPEST {
                    self.members(name, &inner, bit, depth + 1, layout, table)?;
                }
                continue;
            }
            let anonymous = format!("{name}.{field}");
            if let Some(inner) = self.anonymous_inside(id)
                && depth < DEEPEST
            {
                let mut nested = Layout {
                    size: inner.word,
                    fields: Default::default(),
                };
                self.members(&anonymous, &inner, 0, depth + 1, &mut nested, table)?;
                table.structs.insert(anonymous.clone(), nested);
            }
            let bits = (width > 0).then_some(((bit % 8) as u8, width as u8));
            layout.fields.entry(field.to_owned()).or_insert(Field {
                offset: bit / 8,
                size: match bits {
                    Some((first, width)) => (u32::from(first) + u32::from(width)).div_ceil(8),
                    None => self.size(id, 0),
                },
                ty: self.describe(id, &anonymous, 0),
                bits,
            });
        }
        Ok(())
    }

    fn table(&self) -> Result<TypeTable, ProfileError> {
        let mut table = TypeTable::default();
        for (id, t) in self.all.iter().enumerate() {
            match t.kind {
                STRUCT | UNION => {
                    let Some(name) = self.named(id as u32, t) else {
                        continue;
                    };
                    // Two units may declare one name; the fuller one is kept.
                    if table.structs.get(&name).is_some_and(|l| l.size >= t.word) {
                        continue;
                    }
                    let mut layout = Layout {
                        size: t.word,
                        fields: Default::default(),
                    };
                    self.members(&name, t, 0, 0, &mut layout, &mut table)?;
                    table.structs.insert(name, layout);
                }
                ENUM | ENUM64 => {
                    let name = self.named(id as u32, t).unwrap_or_default();
                    let variants = table.enums.entry(name).or_default();
                    let stride = if t.kind == ENUM { 8 } else { 12 };
                    for variant in 0..t.length {
                        let at = t.rest + variant * stride;
                        let low = word(self.types, at + 4)?;
                        let value = if t.kind == ENUM64 {
                            (u64::from(word(self.types, at + 8)?) << 32 | u64::from(low)) as i64
                        } else if t.flag {
                            i64::from(low as i32)
                        } else {
                            i64::from(low)
                        };
                        let variant = self.text(word(self.types, at)?);
                        variants.insert(variant.to_owned(), value);
                    }
                }
                _ => {}
            }
        }
        Ok(table)
    }
}

/// Reads raw BTF, or the `.BTF` section of an ELF file.
pub fn parse(data: &[u8]) -> Result<TypeTable, ProfileError> {
    let data = if elf::is_elf(data) {
        elf::section(data, ".BTF")?
            .ok_or_else(|| ProfileError::Btf("the ELF file has no .BTF section".into()))?
    } else {
        data
    };
    Btf::open(data)?.table()
}
