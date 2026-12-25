//! A structure of the kernel at an address, read field by field by name.

use ug_profile::{Field, Layout};

use crate::error::KernelError;
use crate::kernel::Kernel;

#[derive(Clone, Copy)]
pub struct Object<'k> {
    kernel: &'k Kernel,
    name: &'k str,
    layout: &'k Layout,
    address: u64,
}

impl Kernel {
    /// The structure `name` at a running address.
    pub fn object<'k>(&'k self, name: &str, address: u64) -> Result<Object<'k>, KernelError> {
        let (name, layout) = self
            .profile()
            .types
            .structs
            .get_key_value(name)
            .ok_or_else(|| KernelError::NoField(format!("structure {name}")))?;
        Ok(Object {
            kernel: self,
            name,
            layout,
            address,
        })
    }

    /// The structure a symbol of the image is.
    pub fn global<'k>(&'k self, symbol: &str, name: &str) -> Result<Object<'k>, KernelError> {
        self.object(name, self.symbol(symbol)?)
    }
}

impl<'k> Object<'k> {
    pub fn address(&self) -> u64 {
        self.address
    }

    pub fn size(&self) -> u32 {
        self.layout.size
    }

    pub fn has(&self, field: &str) -> bool {
        self.layout.fields.contains_key(field)
    }

    pub fn field(&self, field: &str) -> Result<&'k Field, KernelError> {
        self.layout
            .fields
            .get(field)
            .ok_or_else(|| KernelError::NoField(format!("{}.{field}", self.name)))
    }

    /// The running address of a field.
    pub fn at(&self, field: &str) -> Result<u64, KernelError> {
        Ok(self.address.wrapping_add(self.field(field)?.offset.into()))
    }

    /// A number of up to 8 bytes, a bit field and a pointer among them.
    pub fn number(&self, field: &str) -> Result<u64, KernelError> {
        let found = self.field(field)?;
        let size = found.size as usize;
        if size == 0 || size > 8 {
            return Err(KernelError::NoField(format!(
                "number at {}.{field}, which has {size} bytes",
                self.name
            )));
        }
        let mut bytes = [0; 8];
        self.kernel.read(self.at(field)?, &mut bytes[..size])?;
        let value = u64::from_le_bytes(bytes);
        Ok(match found.bits {
            Some((first, width)) => {
                (value >> first) & (u64::MAX >> (64 - u32::from(width).min(64)))
            }
            None => value,
        })
    }

    /// A signed number of the field's width.
    pub fn signed(&self, field: &str) -> Result<i64, KernelError> {
        let bits = 8 * self.field(field)?.size.min(8);
        let value = self.number(field)?;
        Ok((value << (64 - bits)) as i64 >> (64 - bits))
    }

    pub fn bytes(&self, field: &str) -> Result<Vec<u8>, KernelError> {
        let size = self.field(field)?.size as usize;
        self.kernel.bytes(self.at(field)?, size)
    }

    /// A character array up to its closing zero.
    pub fn text(&self, field: &str) -> Result<String, KernelError> {
        let bytes = self.bytes(field)?;
        let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
        Ok(String::from_utf8_lossy(&bytes[..end]).into_owned())
    }

    /// A structure held inside this one.
    pub fn member(&self, field: &str) -> Result<Object<'k>, KernelError> {
        let ty = &self.field(field)?.ty;
        self.kernel.object(ty, self.at(field)?)
    }

    /// The structure a pointer field leads to; nothing for a null pointer.
    pub fn follow(&self, field: &str) -> Result<Option<Object<'k>>, KernelError> {
        let found = self.field(field)?;
        let target = found
            .points_to()
            .ok_or_else(|| KernelError::NoField(format!("pointer at {}.{field}", self.name)))?;
        match self.number(field)? {
            0 => Ok(None),
            address => self.kernel.object(target, address).map(Some),
        }
    }

    /// The `index`th element of an array field: its address.
    pub fn element(&self, field: &str, index: u64) -> Result<u64, KernelError> {
        let found = self.field(field)?;
        let missing = || KernelError::NoField(format!("element {index} of {}.{field}", self.name));
        let (element, length) = found.array().ok_or_else(missing)?;
        // A length of 0 is a flexible array: as long as its owner says.
        if length != 0 && index >= u64::from(length) {
            return Err(missing());
        }
        let size = self.kernel.profile().types.size_of(element);
        let size = u64::from(size.ok_or_else(missing)?);
        Ok(self.at(field)?.wrapping_add(index.wrapping_mul(size)))
    }
}
