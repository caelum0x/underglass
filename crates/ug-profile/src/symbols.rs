//! Names and link-time addresses, looked up both ways.

use std::collections::HashMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    /// The address the image was linked at; a running kernel adds its slide.
    pub address: u64,
    /// The letter the image gives it. It is not a sure sign of code (this
    /// kernel marks `init_task` `T`): for code compare with `_text..._etext`.
    pub kind: char,
    pub name: String,
}

impl Symbol {
    /// Padding and boundary labels that share an address with a real function.
    fn is_label(&self) -> bool {
        self.name.starts_with("__pfx_")
            || self.name.starts_with("__cfi_")
            || self.name.starts_with(".L")
            || self.name.ends_with("_text_start")
            || self.name.ends_with("_text_end")
    }
}

#[derive(Debug, Clone, Default)]
pub struct Symbols {
    sorted: Vec<Symbol>,
    by_name: HashMap<String, usize>,
}

impl Symbols {
    pub fn new(mut all: Vec<Symbol>) -> Self {
        all.sort_by_key(|s| s.address);
        let mut by_name = HashMap::with_capacity(all.len());
        for (index, symbol) in all.iter().enumerate() {
            // Several static symbols may share a name: the global one wins.
            let global = symbol.kind.is_ascii_uppercase();
            let slot = by_name.entry(symbol.name.clone()).or_insert(index);
            if global && !all[*slot].kind.is_ascii_uppercase() {
                *slot = index;
            }
        }
        Self {
            sorted: all,
            by_name,
        }
    }

    pub fn len(&self) -> usize {
        self.sorted.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sorted.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Symbol> {
        self.sorted.iter()
    }

    pub fn get(&self, name: &str) -> Option<&Symbol> {
        self.by_name.get(name).map(|at| &self.sorted[*at])
    }

    pub fn address(&self, name: &str) -> Option<u64> {
        self.get(name).map(|s| s.address)
    }

    /// The symbol `address` lies in, and how far into it.
    pub fn at(&self, address: u64) -> Option<(&Symbol, u64)> {
        let after = self.sorted.partition_point(|s| s.address <= address);
        let nearest = self.sorted[..after].last()?.address;
        let first = self.sorted[..after].partition_point(|s| s.address < nearest);
        let here = &self.sorted[first..after];
        let symbol = here.iter().find(|s| !s.is_label()).unwrap_or(&here[0]);
        Some((symbol, address - nearest))
    }
}

/// On disk: the step from the address before, then the letter and the name.
impl Serialize for Symbols {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut before = 0;
        serializer.collect_seq(self.sorted.iter().map(|symbol| {
            let step = symbol.address - before;
            before = symbol.address;
            (step, format!("{}{}", symbol.kind, symbol.name))
        }))
    }
}

impl<'de> Deserialize<'de> for Symbols {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let steps = Vec::<(u64, String)>::deserialize(deserializer)?;
        let mut address = 0u64;
        let all = steps.into_iter().map(|(step, mut name)| {
            address = address.wrapping_add(step);
            let kind = if name.is_empty() { '?' } else { name.remove(0) };
            Symbol {
                address,
                kind,
                name,
            }
        });
        Ok(Self::new(all.collect()))
    }
}
