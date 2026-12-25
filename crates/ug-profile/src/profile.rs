use std::collections::BTreeMap;
use std::io::{BufReader, Read, Write};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde::{Deserialize, Serialize};

use crate::error::ProfileError;
use crate::symbols::Symbols;
use crate::types::TypeTable;

/// The layout of a profile file: gzip over JSON.
pub const FORMAT: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub format: u32,
    pub release: String,
    /// The bytes of `linux_banner`, which a running kernel holds unchanged.
    pub banner: String,
    /// The hash of the kernel image the symbols came from.
    pub image_sha256: String,
    /// The few configuration values a reader needs, `HZ` among them.
    pub config: BTreeMap<String, String>,
    pub symbols: Symbols,
    pub types: TypeTable,
}

impl Profile {
    /// Short and unique: the release and the start of the image's hash.
    pub fn id(&self) -> String {
        let hash = self.image_sha256.get(..8).unwrap_or(&self.image_sha256);
        format!("{}-{hash}", self.release)
    }

    /// The same bytes for the same profile: nothing of the time goes in.
    pub fn save(&self, to: impl Write) -> Result<(), ProfileError> {
        let mut packed = GzEncoder::new(to, Compression::best());
        serde_json::to_writer(&mut packed, self)?;
        packed.finish()?;
        Ok(())
    }

    pub fn load(from: impl Read) -> Result<Self, ProfileError> {
        let mut text = Vec::new();
        GzDecoder::new(BufReader::new(from)).read_to_end(&mut text)?;
        #[derive(Deserialize)]
        struct Version {
            format: u32,
        }
        let found = serde_json::from_slice::<Version>(&text)?.format;
        if found != FORMAT {
            return Err(ProfileError::Format {
                found,
                known: FORMAT,
            });
        }
        Ok(serde_json::from_slice(&text)?)
    }
}
