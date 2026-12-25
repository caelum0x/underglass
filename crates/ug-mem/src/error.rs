/// Why guest memory could not be read.
#[derive(Debug, thiserror::Error)]
pub enum MemError {
    #[error("{gpa:#x}+{len} is outside the machine's memory")]
    OutOfRange { gpa: u64, len: u64 },
    #[error("{0} was captured or merged while it was being read; read it again")]
    OwnLayerChanged(String),
    #[error("no machine on this worker is called {0}; `underglass list` shows them")]
    NoSuchMachine(String),
    #[error("{wanted} names more than one machine: {found}")]
    Ambiguous { wanted: String, found: String },
    #[error("{path}: {source}")]
    File {
        path: String,
        source: std::io::Error,
    },
    #[error("{0} is not a memory dump: it holds less than one page")]
    NotADump(String),
    #[error(transparent)]
    Abi(#[from] ug_abi::AbiError),
}
