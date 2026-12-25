use crate::layout::Failure;

/// Why a call on the control device gave no answer.
#[derive(Debug, thiserror::Error)]
pub enum AbiError {
    #[error(
        "cannot open {path}: {source}. Underglass runs as root on a virtax worker, where the host module is loaded"
    )]
    Open {
        path: String,
        source: std::io::Error,
    },
    #[error("the {call} ioctl failed: {source}")]
    Call {
        call: &'static str,
        source: std::io::Error,
    },
    #[error("the {call} ioctl refused: {failure}")]
    Refused {
        call: &'static str,
        failure: Failure,
    },
    #[error("\"{0}\" is not a name the module takes: 1 to 63 bytes, none of them zero")]
    BadName(String),
    #[error("a read must start and end on a page: start {start:#x}, {len} bytes")]
    Unaligned { start: u64, len: u64 },
    #[error("the module answered with something impossible: {0}")]
    Nonsense(String),
}
