//! The configuration file: every field has a value without it, an unknown
//! field is an error, and every problem is told at once.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Where the file is looked for when none is named.
pub const DEFAULT_FILE: &str = "/etc/underglass/config.toml";
/// The longest path a unix socket takes on the systems Underglass is built for.
const MOST_SOCKET_PATH: usize = 103;

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{path}: {source}")]
    File {
        path: String,
        source: std::io::Error,
    },
    #[error("{path}: {why}")]
    Syntax { path: String, why: String },
    #[error("{}", .0.join("; "))]
    Invalid(Vec<String>),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Kernel profiles used before the built-in ones.
    pub profiles: Vec<PathBuf>,
    pub daemon: DaemonSection,
    pub source: SourceSection,
    pub scan: ScanSection,
    pub metrics: MetricsSection,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DaemonSection {
    pub socket: PathBuf,
    pub state: PathBuf,
    /// Take away every system call the daemon does not need.
    pub sandbox: bool,
}

impl Default for DaemonSection {
    fn default() -> Self {
        Self {
            socket: "/run/underglass/underglass.sock".into(),
            state: "/var/lib/underglass/state.json".into(),
            sandbox: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    /// The running machines of this worker.
    Virtax,
    /// A folder of memory dumps, each file `NAME.mem` a machine.
    Dumps,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SourceSection {
    pub kind: SourceKind,
    pub device: PathBuf,
    pub directory: Option<PathBuf>,
}

impl Default for SourceSection {
    fn default() -> Self {
        Self {
            kind: SourceKind::Virtax,
            device: "/dev/virtax-control".into(),
            directory: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ScanSection {
    /// How often the machines are listed.
    pub tick_ms: u64,
    /// No machine is scanned twice within this, however much it writes.
    pub min_interval_s: u64,
    /// Every machine is scanned at least this often: a page written a second
    /// time does not raise the count of pages written.
    pub max_interval_s: u64,
    /// Pages newly written that make a machine due.
    pub written_pages: u64,
    pub workers: usize,
    /// Scans in a row a finding must be missing before it is called gone.
    pub clear_after: u32,
    /// How long what is known of a machine that went is kept.
    pub keep_gone_s: u64,
}

impl Default for ScanSection {
    fn default() -> Self {
        Self {
            tick_ms: 1000,
            min_interval_s: 5,
            max_interval_s: 120,
            written_pages: 256,
            workers: 2,
            clear_after: 2,
            keep_gone_s: 86_400,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MetricsSection {
    /// A file kept in Prometheus text form, for a textfile collector: the
    /// daemon opens no network port.
    pub file: Option<PathBuf>,
}

impl Config {
    pub fn parse(text: &str, path: &str) -> Result<Self, ConfigError> {
        let config: Self = toml::from_str(text).map_err(|error| ConfigError::Syntax {
            path: path.to_owned(),
            why: error.to_string().trim_end().to_owned(),
        })?;
        config.validate()?;
        Ok(config)
    }

    /// The named file; or the default file where there is one; or the defaults.
    pub fn load(named: Option<&Path>) -> Result<Self, ConfigError> {
        let path = match named {
            Some(path) => path,
            None if Path::new(DEFAULT_FILE).is_file() => Path::new(DEFAULT_FILE),
            None => return Ok(Self::default()),
        };
        let shown = path.display().to_string();
        let text = std::fs::read_to_string(path).map_err(|source| ConfigError::File {
            path: shown.clone(),
            source,
        })?;
        Self::parse(&text, &shown)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_else(|error| format!("# {error}\n"))
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        let mut problems = Vec::new();
        let mut require = |holds: bool, what: &str| {
            if !holds {
                problems.push(what.to_owned());
            }
        };
        let absolute = |path: &PathBuf| path.is_absolute();
        require(
            absolute(&self.daemon.socket),
            "daemon.socket must be an absolute path",
        );
        require(
            self.daemon.socket.as_os_str().len() <= MOST_SOCKET_PATH,
            "daemon.socket is longer than a unix socket path may be (103 bytes)",
        );
        require(
            absolute(&self.daemon.state),
            "daemon.state must be an absolute path",
        );
        require(
            self.daemon.state.file_name().is_some(),
            "daemon.state must name a file",
        );
        require(
            absolute(&self.source.device),
            "source.device must be an absolute path",
        );
        match (self.source.kind, &self.source.directory) {
            (SourceKind::Dumps, None) => require(false, "source.directory is needed for dumps"),
            (SourceKind::Dumps, Some(folder)) => {
                require(
                    absolute(folder),
                    "source.directory must be an absolute path",
                );
            }
            (SourceKind::Virtax, Some(_)) => {
                require(false, "source.directory is only for kind = \"dumps\"");
            }
            (SourceKind::Virtax, None) => {}
        }
        let scan = &self.scan;
        require(
            (100..=60_000).contains(&scan.tick_ms),
            "scan.tick_ms must be 100 to 60000",
        );
        require(
            scan.max_interval_s >= 1,
            "scan.max_interval_s must be at least 1",
        );
        require(
            scan.min_interval_s <= scan.max_interval_s,
            "scan.min_interval_s must not be above scan.max_interval_s",
        );
        require(
            scan.written_pages >= 1,
            "scan.written_pages must be at least 1",
        );
        require(
            (1..=32).contains(&scan.workers),
            "scan.workers must be 1 to 32",
        );
        require(
            (1..=100).contains(&scan.clear_after),
            "scan.clear_after must be 1 to 100",
        );
        if let Some(file) = &self.metrics.file {
            require(absolute(file), "metrics.file must be an absolute path");
        }
        require(
            self.profiles.iter().all(absolute),
            "profiles must be absolute paths",
        );
        if problems.is_empty() {
            Ok(())
        } else {
            Err(ConfigError::Invalid(problems))
        }
    }
}
