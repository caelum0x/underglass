//! Structure layouts: where every field sits and what it is.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    #[serde(rename = "o")]
    pub offset: u32,
    #[serde(rename = "s")]
    pub size: u32,
    /// `u32`, `char[16]`, `*task_struct`, `list_head`: pointers start with `*`,
    /// arrays end with their length, structures are their name.
    #[serde(rename = "t")]
    pub ty: String,
    /// For a bit field: its first bit counted from `offset`, and its width.
    #[serde(rename = "b", default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<(u8, u8)>,
}

impl Field {
    /// The structure a pointer field points to.
    pub fn points_to(&self) -> Option<&str> {
        self.ty.strip_prefix('*')
    }

    /// The element type and length of an array field.
    pub fn array(&self) -> Option<(&str, u32)> {
        array(&self.ty)
    }
}

fn array(ty: &str) -> Option<(&str, u32)> {
    let (element, rest) = ty.strip_suffix(']')?.rsplit_once('[')?;
    Some((element, rest.parse().ok()?))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    #[serde(rename = "s")]
    pub size: u32,
    /// The fields of anonymous structures and unions inside are listed here too.
    #[serde(rename = "f")]
    pub fields: BTreeMap<String, Field>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeTable {
    pub structs: BTreeMap<String, Layout>,
    /// Anonymous enumerations are together under the empty name.
    pub enums: BTreeMap<String, BTreeMap<String, i64>>,
}

impl TypeTable {
    pub fn layout(&self, name: &str) -> Option<&Layout> {
        self.structs.get(name)
    }

    pub fn field(&self, structure: &str, field: &str) -> Option<&Field> {
        self.layout(structure)?.fields.get(field)
    }

    pub fn variant(&self, enumeration: &str, name: &str) -> Option<i64> {
        self.enums.get(enumeration)?.get(name).copied()
    }

    /// Bytes of a type written as in [`Field::ty`].
    pub fn size_of(&self, ty: &str) -> Option<u32> {
        if ty.starts_with('*') {
            return Some(8);
        }
        if let Some((element, length)) = array(ty) {
            return self.size_of(element)?.checked_mul(length);
        }
        match ty {
            "char" | "u8" | "s8" | "bool" => Some(1),
            "u16" | "s16" => Some(2),
            "u32" | "s32" => Some(4),
            "u64" | "s64" => Some(8),
            _ => self.layout(ty).map(|l| l.size),
        }
    }
}
