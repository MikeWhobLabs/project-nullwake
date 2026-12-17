use sha2::{Digest, Sha256};

/// Stable hex SHA-256 of canonical JSON bytes.
pub fn hash_json<T: serde::Serialize>(value: &T) -> crate::error::Result<String> {
    let bytes = serde_json::to_vec(value)?;
    let digest = Sha256::digest(bytes);
    Ok(hex::encode(digest))
}

pub fn hash_bytes(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex::encode(digest)
}
