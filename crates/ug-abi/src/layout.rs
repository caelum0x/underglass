//! The arguments of the three ioctls, byte for byte.

use std::fmt;

use crate::error::AbiError;

/// The page of the host module, and of every x86-64 guest it runs.
pub const PAGE_SIZE: u64 = 4096;
/// Bytes of a name, the closing zero included.
pub const NAME_SIZE: usize = 64;
/// The most regions the module tells in one `regions` call.
pub const MOST_LISTED: usize = 4096;

/// A region, layer or memory name as the module holds it: zero padded.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Name(pub [u8; NAME_SIZE]);

impl Name {
    pub const EMPTY: Name = Name([0; NAME_SIZE]);

    pub fn new(text: &str) -> Result<Self, AbiError> {
        let bytes = text.as_bytes();
        if bytes.is_empty() || bytes.len() >= NAME_SIZE || bytes.contains(&0) {
            return Err(AbiError::BadName(text.to_owned()));
        }
        let mut name = [0; NAME_SIZE];
        name[..bytes.len()].copy_from_slice(bytes);
        Ok(Self(name))
    }

    /// The text up to the first zero byte.
    pub fn text(&self) -> String {
        let end = self.0.iter().position(|b| *b == 0).unwrap_or(NAME_SIZE);
        String::from_utf8_lossy(&self.0[..end]).into_owned()
    }

    pub fn is_empty(&self) -> bool {
        self.0[0] == 0
    }
}

impl fmt::Debug for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.text())
    }
}

/// What the module says when it understood a call and will not do it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    NoSuchLayer,
    NoSuchRegion,
    Other(u32),
}

impl Failure {
    pub fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => None,
            1 => Some(Self::NoSuchLayer),
            2 => Some(Self::NoSuchRegion),
            other => Some(Self::Other(other)),
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSuchLayer => f.write_str("no such layer (the machine was captured or stopped)"),
            Self::NoSuchRegion => f.write_str("no such region (the machine stopped)"),
            Self::Other(code) => write!(f, "failure code {code}"),
        }
    }
}

/// A run of bytes of a region, both numbers page multiples.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pages {
    pub from: u64,
    pub size: u64,
}

/// One region as the `regions` listing tells it.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Listed {
    pub region: Name,
    pub own: Name,
    pub memory: Name,
    pub size: u64,
    /// Pages of the own layer in memory.
    pub held: u64,
    /// Pages of the own layer put away.
    pub away: u64,
    pub taken: u32,
    pub mapped: u32,
}

impl Default for Listed {
    fn default() -> Self {
        Self {
            region: Name::EMPTY,
            own: Name::EMPTY,
            memory: Name::EMPTY,
            size: 0,
            held: 0,
            away: 0,
            taken: 0,
            mapped: 0,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Regions {
    pub entries: u64,
    pub capacity: u64,
    pub from: u64,
    pub count: u64,
    pub total: u64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Holds {
    pub layer: Name,
    pub runs: u64,
    pub capacity: u64,
    pub count: u64,
    pub failure: u32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Read {
    pub region: Name,
    pub from: u64,
    pub size: u64,
    pub buffer: u64,
    /// Where the runs that are all zeros are named; their bytes are not copied.
    pub zeros: u64,
    pub capacity: u64,
    pub count: u64,
    pub failure: u32,
    pub reserved: u32,
}

/// `_IOWR('x', number, T)`: the module takes no other direction.
const fn read_write<T>(number: u32) -> u32 {
    (3 << 30) | ((size_of::<T>() as u32) << 16) | ((b'x' as u32) << 8) | number
}

pub const HOLDS: u32 = read_write::<Holds>(8);
pub const READ: u32 = read_write::<Read>(14);
pub const REGIONS: u32 = read_write::<Regions>(16);

// A layout that drifts stops the build instead of reading the wrong bytes.
const _: () = {
    assert!(size_of::<Name>() == 64);
    assert!(size_of::<Pages>() == 16);
    assert!(size_of::<Listed>() == 224);
    assert!(std::mem::offset_of!(Listed, own) == 64);
    assert!(std::mem::offset_of!(Listed, memory) == 128);
    assert!(std::mem::offset_of!(Listed, size) == 192);
    assert!(std::mem::offset_of!(Listed, held) == 200);
    assert!(std::mem::offset_of!(Listed, taken) == 216);
    assert!(size_of::<Regions>() == 40);
    assert!(size_of::<Holds>() == 96);
    assert!(std::mem::offset_of!(Holds, runs) == 64);
    assert!(std::mem::offset_of!(Holds, failure) == 88);
    assert!(size_of::<Read>() == 120);
    assert!(std::mem::offset_of!(Read, from) == 64);
    assert!(std::mem::offset_of!(Read, buffer) == 80);
    assert!(std::mem::offset_of!(Read, failure) == 112);
    assert!(HOLDS == 0xc060_7808);
    assert!(READ == 0xc078_780e);
    assert!(REGIONS == 0xc028_7810);
};
