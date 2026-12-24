//! The 50-byte challenge record of `pow-v1` section 2.

use crate::bytes::get;
#[cfg(feature = "verifier")]
use crate::bytes::put;
use crate::{Bind, Difficulty, KeyId, Nonce, Reject, Salt, TtlSecs, UnixSecs, puzzle};

/// Layout version this crate speaks.
pub const VERSION: u8 = 1;
/// Algorithm id of the BLAKE3 puzzle; every other value is reserved.
pub const ALG_BLAKE3: u8 = 1;
/// Parameter-set id for [`ALG_BLAKE3`]; every other value is reserved.
pub const PARAM_SET_BLAKE3: u8 = 0;
/// Total challenge length in bytes.
pub const CHALLENGE_LEN: usize = 50;
/// MAC length in bytes (BLAKE3 output truncated).
pub const MAC_LEN: usize = 16;
/// Bytes covered by the MAC: every byte before it.
pub const MAC_COVERED_LEN: usize = CHALLENGE_LEN - MAC_LEN;

const OFF_BITS: usize = 3;
const OFF_ISSUED_AT: usize = 4;
const OFF_TTL: usize = 8;
const OFF_KEY_ID: usize = 9;
const OFF_SALT: usize = 10;
const OFF_BIND: usize = 18;
const OFF_MAC: usize = MAC_COVERED_LEN;

/// The puzzle a challenge poses. Only the BLAKE3 puzzle exists; the challenge
/// carries an algorithm id and a parameter-set id so another can be added later
/// without a format change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Puzzle {
    /// Unkeyed BLAKE3 over the challenge and the nonce; the first `bits` bits
    /// of the output must be zero.
    Blake3 {
        /// Required leading zero bits.
        bits: Difficulty,
    },
}

impl Puzzle {
    /// The wire `alg` byte.
    #[must_use]
    pub const fn alg_id(self) -> u8 {
        match self {
            Self::Blake3 { .. } => ALG_BLAKE3,
        }
    }

    /// The wire `param_set` byte.
    #[must_use]
    pub const fn param_set_id(self) -> u8 {
        match self {
            Self::Blake3 { .. } => PARAM_SET_BLAKE3,
        }
    }

    /// The wire `bits` byte.
    #[must_use]
    pub const fn bits(self) -> Difficulty {
        match self {
            Self::Blake3 { bits } => bits,
        }
    }
}

/// A decoded challenge. Holds the exact 50 wire bytes; every accessor reads them.
///
/// Decoding checks the layout (length, `ver`, `alg`, `param_set`) but not the
/// MAC: only the issuer's key ring can do that, in `verify`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Challenge {
    bytes: [u8; CHALLENGE_LEN],
}

impl Challenge {
    /// Decodes a challenge, applying the layout checks of `pow-v1` section 7
    /// steps 1 to 4 in order: fewer than 3 bytes is `Malformed`; an unknown
    /// `ver`, `alg` or `param_set` is `UnsupportedVersion`; a length other
    /// than 50 is `Malformed`.
    ///
    /// # Errors
    ///
    /// [`Reject::Malformed`] or [`Reject::UnsupportedVersion`] as above.
    pub fn decode(input: &[u8]) -> Result<Self, Reject> {
        let &[ver, alg, param_set] = input.first_chunk::<3>().ok_or(Reject::Malformed)?;
        if ver != VERSION || alg != ALG_BLAKE3 || param_set != PARAM_SET_BLAKE3 {
            return Err(Reject::UnsupportedVersion);
        }
        let bytes = <[u8; CHALLENGE_LEN]>::try_from(input).map_err(|_| Reject::Malformed)?;
        Ok(Self { bytes })
    }

    /// Builds a challenge from its fields and a finished MAC.
    #[cfg(feature = "verifier")]
    pub(crate) fn from_parts(fields: &Fields, mac: [u8; MAC_LEN]) -> Self {
        let mut bytes = [0u8; CHALLENGE_LEN];
        put::<0, MAC_COVERED_LEN, CHALLENGE_LEN>(&mut bytes, &fields.covered());
        put::<OFF_MAC, MAC_LEN, CHALLENGE_LEN>(&mut bytes, &mac);
        Self { bytes }
    }

    /// The exact wire bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; CHALLENGE_LEN] {
        &self.bytes
    }

    /// The puzzle this challenge poses.
    #[must_use]
    pub const fn puzzle(&self) -> Puzzle {
        Puzzle::Blake3 {
            bits: Difficulty::new(self.bytes[OFF_BITS]),
        }
    }

    /// Required leading zero bits.
    #[must_use]
    pub const fn bits(&self) -> Difficulty {
        Difficulty::new(self.bytes[OFF_BITS])
    }

    /// When the issuer made it, in Unix seconds.
    #[must_use]
    pub fn issued_at(&self) -> UnixSecs {
        UnixSecs::new(u64::from(u32::from_be_bytes(get::<
            OFF_ISSUED_AT,
            4,
            CHALLENGE_LEN,
        >(&self.bytes))))
    }

    /// Lifetime in seconds.
    #[must_use]
    pub const fn ttl(&self) -> TtlSecs {
        TtlSecs::new(self.bytes[OFF_TTL])
    }

    /// The last second at which the challenge is valid, `issued_at + ttl_s`
    /// in 64-bit arithmetic so it cannot wrap.
    #[must_use]
    pub fn expires_at(&self) -> UnixSecs {
        UnixSecs::new(self.issued_at().get() + u64::from(self.ttl().get()))
    }

    /// Which key signed it.
    #[must_use]
    pub const fn key_id(&self) -> KeyId {
        KeyId::new(self.bytes[OFF_KEY_ID])
    }

    /// The issuer's random bytes.
    #[must_use]
    pub fn salt(&self) -> Salt {
        Salt::new(get::<OFF_SALT, 8, CHALLENGE_LEN>(&self.bytes))
    }

    /// The binding digest.
    #[must_use]
    pub fn bind(&self) -> Bind {
        Bind::new(get::<OFF_BIND, 16, CHALLENGE_LEN>(&self.bytes))
    }

    /// The truncated MAC. It doubles as the unique challenge id.
    #[must_use]
    pub fn mac(&self) -> [u8; MAC_LEN] {
        get::<OFF_MAC, MAC_LEN, CHALLENGE_LEN>(&self.bytes)
    }

    /// The bytes the MAC covers: every byte before it.
    #[cfg(feature = "verifier")]
    pub(crate) fn mac_input(&self) -> [u8; MAC_COVERED_LEN] {
        get::<0, MAC_COVERED_LEN, CHALLENGE_LEN>(&self.bytes)
    }

    /// Whether `nonce` solves this challenge.
    #[must_use]
    pub fn is_solved_by(&self, nonce: Nonce) -> bool {
        puzzle::meets_target(&puzzle::digest(self, nonce), self.bits())
    }
}

/// The fields of a challenge before the MAC is added.
#[cfg(feature = "verifier")]
pub(crate) struct Fields {
    pub(crate) puzzle: Puzzle,
    pub(crate) issued_at: u32,
    pub(crate) ttl: TtlSecs,
    pub(crate) key_id: KeyId,
    pub(crate) salt: Salt,
    pub(crate) bind: Bind,
}

#[cfg(feature = "verifier")]
impl Fields {
    pub(crate) fn covered(&self) -> [u8; MAC_COVERED_LEN] {
        let mut out = [0u8; MAC_COVERED_LEN];
        out[0] = VERSION;
        out[1] = self.puzzle.alg_id();
        out[2] = self.puzzle.param_set_id();
        out[OFF_BITS] = self.puzzle.bits().get();
        put::<OFF_ISSUED_AT, 4, MAC_COVERED_LEN>(&mut out, &self.issued_at.to_be_bytes());
        out[OFF_TTL] = self.ttl.get();
        out[OFF_KEY_ID] = self.key_id.get();
        put::<OFF_SALT, 8, MAC_COVERED_LEN>(&mut out, self.salt.as_bytes());
        put::<OFF_BIND, 16, MAC_COVERED_LEN>(&mut out, self.bind.as_bytes());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> [u8; CHALLENGE_LEN] {
        let mut b = [0u8; CHALLENGE_LEN];
        b[0] = 1;
        b[1] = 1;
        b[2] = 0;
        b[3] = 20;
        b[4..8].copy_from_slice(&1_700_000_000u32.to_be_bytes());
        b[8] = 60;
        b[9] = 7;
        b[10..18].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        b[18..34].copy_from_slice(&[9; 16]);
        b[34..50].copy_from_slice(&[0xAB; 16]);
        b
    }

    #[test]
    fn accessors_read_the_documented_offsets() {
        let c = Challenge::decode(&sample()).unwrap();
        assert_eq!(c.bits().get(), 20);
        assert_eq!(c.issued_at().get(), 1_700_000_000);
        assert_eq!(c.ttl().get(), 60);
        assert_eq!(c.expires_at().get(), 1_700_000_060);
        assert_eq!(c.key_id().get(), 7);
        assert_eq!(c.salt().as_bytes(), &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(c.bind().as_bytes(), &[9; 16]);
        assert_eq!(c.mac(), [0xAB; 16]);
        assert_eq!(c.as_bytes(), &sample());
    }

    #[test]
    fn expiry_cannot_wrap() {
        let mut b = sample();
        b[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
        b[8] = 255;
        let c = Challenge::decode(&b).unwrap();
        assert_eq!(c.expires_at().get(), u64::from(u32::MAX) + 255);
    }

    #[test]
    fn decode_applies_the_layout_checks_in_order() {
        assert_eq!(Challenge::decode(&[]), Err(Reject::Malformed));
        assert_eq!(Challenge::decode(&[1, 1]), Err(Reject::Malformed));
        assert_eq!(
            Challenge::decode(&[2, 1, 0]),
            Err(Reject::UnsupportedVersion)
        );
        assert_eq!(
            Challenge::decode(&[1, 2, 0]),
            Err(Reject::UnsupportedVersion)
        );
        assert_eq!(
            Challenge::decode(&[1, 1, 1]),
            Err(Reject::UnsupportedVersion)
        );
        assert_eq!(Challenge::decode(&[1, 1, 0]), Err(Reject::Malformed));
        let mut long = sample().to_vec();
        long.push(0);
        assert_eq!(Challenge::decode(&long), Err(Reject::Malformed));
        assert_eq!(Challenge::decode(&sample()[..49]), Err(Reject::Malformed));
        // A future layout of another length reports the version, not the length.
        let mut future = sample().to_vec();
        future[0] = 2;
        future.push(0);
        assert_eq!(Challenge::decode(&future), Err(Reject::UnsupportedVersion));
    }
}
