//! Which machines are one point and its forks, and which of them was first.
//!
//! A kernel picks its places at random when it boots. A machine started from a
//! point goes on with the same kernel, so machines whose kernels stand at the
//! same places are one boot. The module does not say which of them the others
//! came from: that is told only where it was seen or can be shown, and left
//! unsaid otherwise.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ug_kernel::Bases;

/// Seconds between a region being made and its kernel's clock starting, at most.
const BOOT_SLACK_S: u64 = 3;

/// Eight hex digits of where a kernel stands.
pub fn fingerprint(bases: &Bases) -> String {
    let mut hash = Sha256::new();
    for word in [
        bases.text_physical,
        bases.slide,
        bases.page_offset,
        bases.vmalloc,
        bases.vmemmap,
    ] {
        hash.update(word.to_le_bytes());
    }
    hash.finalize()
        .iter()
        .take(4)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum How {
    /// The daemon saw it captured: its layer changed while it ran.
    Captured,
    /// Its kernel started when its memory was made: it came from no point.
    BootedHere,
}

/// One machine of a family, as far as parentage goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member<'a> {
    pub key: &'a str,
    /// When the first layer seen of it was made, by the host's clock.
    pub born_ns: Option<u64>,
    /// When its kernel says it started, as seconds of the host's clock.
    pub booted_s: Option<u64>,
    pub captured: bool,
}

impl Member<'_> {
    fn how(&self) -> Option<How> {
        if self.captured {
            return Some(How::Captured);
        }
        let born = self.born_ns? / 1_000_000_000;
        (born.abs_diff(self.booted_s?) <= BOOT_SLACK_S).then_some(How::BootedHere)
    }
}

/// The oldest of the family that can be shown to be a source, if there is one.
pub fn parent<'a>(family: &[Member<'a>]) -> Option<(&'a str, How)> {
    family
        .iter()
        .filter_map(|member| Some((member.born_ns?, member.key, member.how()?)))
        .min_by_key(|(born, key, _)| (*born, *key))
        .map(|(_, key, how)| (key, how))
}

/// Whether `parent` can be the source of `child`: it must be the older one.
pub fn may_be_of(child: &Member<'_>, parent: &Member<'_>) -> bool {
    child.key != parent.key && parent.born_ns <= child.born_ns
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(key: &str, born_s: u64, booted_s: u64) -> Member<'_> {
        Member {
            key,
            born_ns: Some(born_s * 1_000_000_000),
            booted_s: Some(booted_s),
            captured: false,
        }
    }

    #[test]
    fn forks_alone_have_no_parent_and_are_not_given_one() {
        // Two forks of a point taken 500 s after boot; the source has stopped.
        let family = [member("a", 2000, 1500), member("b", 2001, 1501)];
        assert_eq!(parent(&family), None);
        let with_source = [member("m", 1000, 1001), family[0].clone()];
        assert_eq!(parent(&with_source), Some(("m", How::BootedHere)));
        assert!(may_be_of(&family[0], &with_source[0]));
        assert!(!may_be_of(&with_source[0], &family[0]));
    }
}
