//! Minecraft ownership checks shared by UGN's launcher and native client.
//! Session-file fields are transport, never an ownership assertion. Online answers come
//! from the fixed official services; offline ownership comes from UGN's private cache.
#![forbid(unsafe_code)]

pub mod cache;
mod online;

pub use online::{Denial, OnlineOutcome, Unavailability, transient_transport, verify_online};

/// A Minecraft profile whose UUID is written as 32 lowercase hexadecimal digits.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Identity {
    pub uuid: String,
    pub name: String,
}

/// Accept only a complete Minecraft UUID, optionally in its standard dashed form.
pub fn normalize_uuid(text: &str) -> Option<String> {
    if text.len() != 32
        && (text.len() != 36
            || ![8, 13, 18, 23]
                .into_iter()
                .all(|i| text.as_bytes()[i] == b'-'))
    {
        return None;
    }
    let compact: String = text.chars().filter(|c| *c != '-').collect();
    (compact.len() == 32 && compact.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| compact.to_ascii_lowercase())
}

/// Display metadata is bounded even after a private owner record established the UUID.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 16
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
