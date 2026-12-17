//! Canonical SHA-256 hashing utilities for research artifacts.
//!
//! Note: This module mirrors `nullwake_sim::hashutil` without introducing a
//! dependency on `nullwake-sim`. Extracting `hashutil` into a shared core crate
//! is deferred pending explicit approval after M7A.

use sha2::{Digest, Sha256};

use crate::error::Result;

/// Stable lowercase hex SHA-256 of canonical JSON bytes.
pub fn hash_json<T: serde::Serialize>(value: &T) -> Result<String> {
    let bytes = serde_json::to_vec(value)?;
    Ok(hash_bytes(&bytes))
}

/// Stable lowercase hex SHA-256 of raw byte slices.
pub fn hash_bytes(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex::encode(digest)
}

/// Verify that a string is a 64-character lowercase SHA-256 hex digest.
pub fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
