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

/// The most a profile unpacks to. The built-in one is a few megabytes; a small
/// file that unpacks without end is refused here instead of filling the host.
const MOST_UNPACKED: u64 = 64 << 20;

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
        GzDecoder::new(BufReader::new(from))
            .take(MOST_UNPACKED + 1)
            .read_to_end(&mut text)?;
        if text.len() as u64 > MOST_UNPACKED {
            return Err(ProfileError::TooLarge {
                most: MOST_UNPACKED,
            });
        }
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

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::Compression;
    use flate2::write::GzEncoder;

    use super::{MOST_UNPACKED, Profile};
    use crate::error::ProfileError;

    #[test]
    fn a_file_that_unpacks_without_end_is_refused_at_the_limit() {
        let mut packed = GzEncoder::new(Vec::new(), Compression::fast());
        let spaces = vec![b' '; 1 << 20];
        for _ in 0..(MOST_UNPACKED >> 20) + 8 {
            packed.write_all(&spaces).unwrap();
        }
        let file = packed.finish().unwrap();
        assert!(matches!(
            Profile::load(file.as_slice()),
            Err(ProfileError::TooLarge { .. })
        ));
    }
}
