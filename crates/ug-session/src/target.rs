use std::path::PathBuf;

/// What a command reads: a running machine or a file of one's memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A memory name, machine id, region name or hostname.
    Machine(String),
    Dump(PathBuf),
}

impl Target {
    /// A file that exists is a dump; anything else names a machine.
    pub fn parse(text: &str) -> Self {
        let path = PathBuf::from(text);
        if path.is_file() {
            Self::Dump(path)
        } else {
            Self::Machine(text.to_owned())
        }
    }
}
