/// Why a profile could not be made or loaded.
#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    #[error("this is not a kernel image Underglass can open: {0}")]
    Image(String),
    #[error("no symbol tables found in the image; it must be built with CONFIG_KALLSYMS_ALL")]
    NoSymbols,
    #[error("the BTF is broken: {0}")]
    Btf(String),
    #[error("the kernel lacks what Underglass needs: {0}")]
    Missing(String),
    #[error("this profile has format {found}; this build reads format {known}")]
    Format { found: u32, known: u32 },
    #[error("this profile unpacks to more than {most} bytes: it is not one")]
    TooLarge { most: u64 },
    #[error("cannot read the profile: {0}")]
    Read(#[from] std::io::Error),
    #[error("cannot read the profile: {0}")]
    Json(#[from] serde_json::Error),
}
