//! `verify`: the nine checks of `pow-v1` section 7, cheapest first.
//!
//! Worst case (every check up to the target passes): one keyed BLAKE3 over 34
//! bytes, one BLAKE3 over 58 bytes (each a single block), two 16-byte
//! constant-time compares and a scan of at most [`crate::MAX_KEYS`] ring slots.
//! Nothing depends on the input length beyond the fixed 50 + 8 bytes, and
//! nothing is allocated.

use subtle::ConstantTimeEq;

use crate::{Bind, Challenge, KeyRing, Reject, Solution, UnixSecs, mac};

/// A proof that passed every check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub struct Verified {
    /// The 16-byte `mac` field: unique per issued challenge and unforgeable
    /// without the key. The web uses it as the replay key.
    pub challenge_id: [u8; 16],
    /// `issued_at + ttl_s`, the last second at which the challenge is valid.
    pub expires_at: UnixSecs,
}

/// Verifies `solution` for `challenge` against the key ring, the binding the
/// verifier presents and the current time `now`.
///
/// Checks in order, the first failure wins: layout (`Malformed`,
/// `UnsupportedVersion`), key (`UnknownKey`), MAC (`BadMac`), time (`Expired`;
/// `now == issued_at + ttl_s` is still valid), binding (`BindMismatch`), target
/// (`BelowTarget`).
///
/// # Errors
///
/// A [`Reject`] naming the first failed check.
pub fn verify(
    keys: &KeyRing,
    challenge: &[u8],
    solution: &[u8],
    bind: &Bind,
    now: UnixSecs,
) -> Result<Verified, Reject> {
    let ch = Challenge::decode(challenge)?;
    let sol = Solution::decode(solution)?;
    let key = keys.get(ch.key_id()).ok_or(Reject::UnknownKey)?;
    let expected = mac::compute(key, &ch.mac_input());
    if !bool::from(expected.ct_eq(&ch.mac())) {
        return Err(Reject::BadMac);
    }
    let expires_at = ch.expires_at();
    if now < ch.issued_at() || now > expires_at {
        return Err(Reject::Expired);
    }
    if !bool::from(bind.as_bytes().ct_eq(ch.bind().as_bytes())) {
        return Err(Reject::BindMismatch);
    }
    if !ch.is_solved_by(sol.nonce()) {
        return Err(Reject::BelowTarget);
    }
    Ok(Verified {
        challenge_id: ch.mac(),
        expires_at,
    })
}
