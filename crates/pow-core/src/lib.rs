//! `nso-pow` core: the `pow-v1` challenge codec, keyed-BLAKE3 MAC, `issue`
//! and `verify`.
//!
//! The crate is pure. It reads no clock, draws no random bytes, spawns no
//! thread and does no I/O: the caller passes in `now`, the `salt` and every key.
//! `verify` allocates nothing and its worst case is two single-block BLAKE3
//! hashes plus fixed-size constant-time compares.
//!
//! The byte layouts and validity rules are the hub contract `pow-v1`; where this
//! documentation and that page differ, the page wins.
//!
//! # Features
//!
//! * `verifier` (off by default): `KeyRing`, `issue`, `verify` and the `Bind`
//!   constructors. Without it the crate holds the codec and the puzzle check
//!   only, which is what a solver links; the edge and the web enable it.

#![forbid(unsafe_code)]
// The crate parses untrusted bytes: an index or slice that can panic is a
// remote abort. Bytes are read through `bytes::get` and `bytes::put`.
#![deny(clippy::indexing_slicing)]

mod bytes;
mod challenge;
mod puzzle;
mod reject;
mod solution;
mod tiers;
mod types;

#[cfg(feature = "verifier")]
mod bind;
#[cfg(feature = "verifier")]
mod issue;
#[cfg(feature = "verifier")]
mod keys;
#[cfg(feature = "verifier")]
mod mac;
#[cfg(feature = "verifier")]
mod verify;

pub use challenge::{
    ALG_BLAKE3, CHALLENGE_LEN, Challenge, MAC_COVERED_LEN, MAC_LEN, PARAM_SET_BLAKE3, Puzzle,
    VERSION,
};
pub use puzzle::{PUZZLE_INPUT_LEN, digest, hash_input, meets_target};
pub use reject::{Door, Reject};
pub use solution::{SOLUTION_LEN, Solution};
pub use tiers::{TIER_TABLE, TierTable};
pub use types::{Bind, Difficulty, KeyId, Nonce, Salt, TtlSecs, UnixSecs};

#[cfg(feature = "verifier")]
pub use bind::EvidenceKey;
#[cfg(feature = "verifier")]
pub use issue::{IssueError, IssueRequest, issue};
#[cfg(feature = "verifier")]
pub use keys::{Key, KeyRing, KeyRingError, MAX_KEYS};
#[cfg(feature = "verifier")]
pub use verify::{Verified, verify};
