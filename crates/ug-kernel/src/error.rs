use ug_mem::MemError;

/// Why something could not be read out of a kernel.
#[derive(Debug, thiserror::Error)]
pub enum KernelError {
    #[error(transparent)]
    Memory(#[from] MemError),
    #[error(
        "the kernel of profile {profile} is not in this memory: its banner stands at none of the {probes} places a kernel can start"
    )]
    NotFound { profile: String, probes: u64 },
    #[error("profile {profile} does not fit this kernel: {why}")]
    Mismatch { profile: String, why: String },
    #[error("{address:#x} is not mapped")]
    NotMapped { address: u64 },
    #[error("the profile has no symbol {0}")]
    NoSymbol(String),
    #[error("the profile has no {0}")]
    NoField(String),
    #[error("{what} at {address:#x} is not what a kernel writes: {why}")]
    Corrupt {
        what: &'static str,
        address: u64,
        why: String,
    },
}
