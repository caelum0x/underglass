use crate::error::MemError;
use crate::run::Run;

/// Something that gives whole pages of guest physical memory.
pub trait PageSource: Send + Sync {
    /// One past the highest guest physical address.
    fn size(&self) -> u64;

    /// Fills `into` from `gpa` on. Both are page multiples.
    fn fetch(&self, gpa: u64, into: &mut [u8]) -> Result<(), MemError>;

    /// The runs of the machine's own layer: what it wrote. Everything, where
    /// there are no layers.
    fn written(&self) -> Result<Vec<Run>, MemError>;

    /// Called when a reader wants the machine as it is from now on.
    fn refresh(&self) -> Result<(), MemError> {
        Ok(())
    }
}

impl<S: PageSource + ?Sized> PageSource for Box<S> {
    fn size(&self) -> u64 {
        (**self).size()
    }
    fn fetch(&self, gpa: u64, into: &mut [u8]) -> Result<(), MemError> {
        (**self).fetch(gpa, into)
    }
    fn written(&self) -> Result<Vec<Run>, MemError> {
        (**self).written()
    }
    fn refresh(&self) -> Result<(), MemError> {
        (**self).refresh()
    }
}
