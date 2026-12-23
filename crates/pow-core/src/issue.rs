//! `issue`: build and MAC a challenge. Pure and deterministic.

use thiserror::Error;

use crate::challenge::Fields;
use crate::{Bind, Challenge, KeyId, KeyRing, Puzzle, Salt, TtlSecs, UnixSecs, mac};

/// What to issue.
#[derive(Clone, Copy, Debug)]
pub struct IssueRequest {
    /// The key that signs; it must be in the ring.
    pub key_id: KeyId,
    /// The puzzle and its difficulty.
    pub puzzle: Puzzle,
    /// The binding of the context the solution will be presented in.
    pub bind: Bind,
    /// Lifetime in seconds.
    pub ttl: TtlSecs,
    /// Random bytes from the caller; this crate draws none.
    pub salt: Salt,
}

/// Why a challenge could not be issued.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum IssueError {
    /// `key_id` is not in the key ring.
    #[error("signing key is not in the key ring")]
    UnknownKey,
    /// `now` does not fit the 32-bit `issued_at` field.
    #[error("time does not fit the 32-bit issued_at field")]
    TimeOutOfRange,
}

/// Issues a challenge valid from `now` for `request.ttl` seconds.
///
/// # Errors
///
/// [`IssueError::UnknownKey`] when the signing key is not in `keys`;
/// [`IssueError::TimeOutOfRange`] when `now` exceeds `u32::MAX` seconds.
pub fn issue(
    keys: &KeyRing,
    request: &IssueRequest,
    now: UnixSecs,
) -> Result<Challenge, IssueError> {
    let key = keys.get(request.key_id).ok_or(IssueError::UnknownKey)?;
    let issued_at = u32::try_from(now.get()).map_err(|_| IssueError::TimeOutOfRange)?;
    let fields = Fields {
        puzzle: request.puzzle,
        issued_at,
        ttl: request.ttl,
        key_id: request.key_id,
        salt: request.salt,
        bind: request.bind,
    };
    let tag = mac::compute(key, &fields.covered());
    Ok(Challenge::from_parts(&fields, tag))
}
