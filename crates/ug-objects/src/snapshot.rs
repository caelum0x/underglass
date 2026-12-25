//! One copy of a kernel structure, taken in a single read and decoded by the
//! profile. The fields of one copy belong to one moment; fields read one by one
//! from a running machine need not.

use ug_kernel::{Kernel, KernelError};
use ug_profile::Field;

/// No structure asked for here is this large: more is a broken profile.
const LARGEST: u32 = 64 << 10;

/// A field by a path such as `thread.sp`, with its offset from the start of
/// `structure`.
pub fn field<'k>(
    kernel: &'k Kernel,
    structure: &str,
    path: &str,
) -> Result<(u32, &'k Field), KernelError> {
    let missing = || KernelError::NoField(format!("{structure}.{path}"));
    let types = &kernel.profile().types;
    let mut layout = types.layout(structure).ok_or_else(missing)?;
    let mut offset = 0;
    let mut parts = path.split('.').peekable();
    while let Some(part) = parts.next() {
        let found = layout.fields.get(part).ok_or_else(missing)?;
        offset += found.offset;
        if parts.peek().is_none() {
            return Ok((offset, found));
        }
        layout = types.layout(&found.ty).ok_or_else(missing)?;
    }
    Err(missing())
}

/// The offset of a field: what is taken off a member's address to reach its owner.
pub fn offset(kernel: &Kernel, structure: &str, path: &str) -> Result<u64, KernelError> {
    Ok(field(kernel, structure, path)?.0.into())
}

/// The size of a structure.
pub fn size(kernel: &Kernel, structure: &str) -> Result<u64, KernelError> {
    let layout = kernel.profile().types.layout(structure);
    let layout = layout.ok_or_else(|| KernelError::NoField(format!("structure {structure}")))?;
    Ok(layout.size.into())
}

/// The value the profile's kernel gives a name of an enumeration.
pub fn variant(kernel: &Kernel, enumeration: &str, name: &str) -> Result<u64, KernelError> {
    let value = kernel.profile().types.variant(enumeration, name);
    value
        .map(|v| v as u64)
        .ok_or_else(|| KernelError::NoField(format!("{enumeration}::{name}")))
}

pub struct Snapshot<'k> {
    kernel: &'k Kernel,
    structure: &'static str,
    address: u64,
    bytes: Vec<u8>,
}

impl<'k> Snapshot<'k> {
    pub fn take(
        kernel: &'k Kernel,
        structure: &'static str,
        address: u64,
    ) -> Result<Self, KernelError> {
        let length = size(kernel, structure)?;
        if length > u64::from(LARGEST) {
            return Err(KernelError::NoField(format!("a {structure} that fits")));
        }
        Ok(Self {
            kernel,
            structure,
            address,
            bytes: kernel.bytes(address, length as usize)?,
        })
    }

    pub fn address(&self) -> u64 {
        self.address
    }

    /// The running address of a field.
    pub fn at(&self, path: &str) -> Result<u64, KernelError> {
        Ok(self.address + offset(self.kernel, self.structure, path)?)
    }

    pub fn bytes(&self, path: &str) -> Result<&[u8], KernelError> {
        let (start, field) = field(self.kernel, self.structure, path)?;
        let (start, length) = (start as usize, field.size as usize);
        self.bytes
            .get(start..start + length)
            .ok_or_else(|| KernelError::NoField(format!("{}.{path}", self.structure)))
    }

    /// A number of up to 8 bytes: a pointer or a bit field among them.
    pub fn number(&self, path: &str) -> Result<u64, KernelError> {
        let (_, field) = field(self.kernel, self.structure, path)?;
        let bytes = self.bytes(path)?;
        if bytes.is_empty() || bytes.len() > 8 {
            return Err(KernelError::NoField(format!(
                "number at {}.{path}",
                self.structure
            )));
        }
        let value = little(bytes);
        Ok(match field.bits {
            Some((first, width)) => {
                (value >> first) & (u64::MAX >> (64 - u32::from(width).clamp(1, 64)))
            }
            None => value,
        })
    }

    pub fn signed(&self, path: &str) -> Result<i64, KernelError> {
        let bits = 8 * self.bytes(path)?.len().clamp(1, 8) as u32;
        Ok((self.number(path)? << (64 - bits)) as i64 >> (64 - bits))
    }

    /// A character array up to its closing zero.
    pub fn text(&self, path: &str) -> Result<String, KernelError> {
        let bytes = self.bytes(path)?;
        let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
        Ok(String::from_utf8_lossy(&bytes[..end]).into_owned())
    }
}

/// Up to 8 bytes as the little-endian number they are.
pub fn little(bytes: &[u8]) -> u64 {
    bytes.iter().rev().fold(0, |n, b| n << 8 | u64::from(*b))
}
