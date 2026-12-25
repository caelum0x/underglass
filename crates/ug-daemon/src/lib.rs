//! The daemon of Underglass. It lists the machines of a worker, follows those
//! that come and go, scans each when it has written enough or when its last
//! look is too old, and says every finding once: when it first appears, and
//! again when it is gone. It reads with three ioctls and writes nothing but its
//! own state.

pub mod book;
pub mod client;
pub mod config;
pub mod engine;
pub mod family;
pub mod ledger;
pub mod metrics;
pub mod notice;
pub mod proto;
pub mod quarantine;
pub mod report;
pub mod sandbox;
pub mod scan;
pub mod schedule;
pub mod server;
pub mod source;
pub mod state;

use std::time::{SystemTime, UNIX_EPOCH};

/// The host's clock, in milliseconds. No time a guest says is used for order.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}
