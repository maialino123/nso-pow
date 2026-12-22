//! The two binding constructors of `pow-v1` section 6 (BLAKE3 derive-key mode,
//! first 16 bytes of the output). The caller supplies the material; this crate
//! holds no key.

use crate::Bind;

const GAME_DOOR_CONTEXT: &str = "nso-pow v1 bind game-door";
const HTTPS_CONTEXT: &str = "nso-pow v1 bind https";

/// The evidence key of a game-door binding: the client's network prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvidenceKey {
    /// An IPv4 /32: 4 bytes, family byte 4.
    V4([u8; 4]),
    /// An IPv6 /64: 8 bytes, family byte 6.
    V6Prefix([u8; 8]),
}

fn finish(hasher: &blake3::Hasher) -> Bind {
    let mut out = [0u8; 16];
    hasher.finalize_xof().fill(&mut out);
    Bind::new(out)
}

impl Bind {
    /// Game-door binding: `conn_nonce` (16 random bytes held by the issuer for
    /// the connection), the family byte, then the evidence key bytes.
    #[must_use]
    pub fn game_door(conn_nonce: &[u8; 16], key: EvidenceKey) -> Self {
        let mut hasher = blake3::Hasher::new_derive_key(GAME_DOOR_CONTEXT);
        hasher.update(conn_nonce);
        match key {
            EvidenceKey::V4(ip) => hasher.update(&[4]).update(&ip),
            EvidenceKey::V6Prefix(prefix) => hasher.update(&[6]).update(&prefix),
        };
        finish(&hasher)
    }

    /// HTTPS binding: the opaque `endpoint` id byte, then the 32-byte
    /// `identifier_hash` (32 zero bytes for an endpoint with no identifier).
    /// It carries no client IP.
    #[must_use]
    pub fn https(endpoint: u8, identifier_hash: &[u8; 32]) -> Self {
        let mut hasher = blake3::Hasher::new_derive_key(HTTPS_CONTEXT);
        hasher.update(&[endpoint]).update(identifier_hash);
        finish(&hasher)
    }
}
