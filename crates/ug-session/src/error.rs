use ug_kernel::KernelError;
use ug_mem::MemError;
use ug_profile::ProfileError;

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error(transparent)]
    Memory(#[from] MemError),
    #[error(transparent)]
    Kernel(#[from] KernelError),
    #[error(transparent)]
    Profile(#[from] ProfileError),
    #[error(transparent)]
    Device(#[from] ug_abi::AbiError),
    #[error("{path}: {source}")]
    File {
        path: String,
        source: std::io::Error,
    },
    #[error(
        "there is no kernel profile: give one with --profile, or make one with `underglass profile make`"
    )]
    NoProfile,
    #[error(
        "{0} is not a file, and reading a running machine needs Linux with the virtax host module"
    )]
    NeedsWorker(String),
}
