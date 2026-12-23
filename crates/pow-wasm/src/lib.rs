//! WebAssembly binding of `nso-pow` (`pow-v1`): one artifact that exports
//! verify, issue, the binding constructors and a bounded-batch solver.
//!
//! This crate is glue. Every function forwards to `nso_pow` or `pow_solver`;
//! the only code of its own checks arguments and converts types. The `Reject`
//! discriminant (1 to 7, 0 is not a reject) crosses the boundary as a byte.
//!
//! `pow-v1` section 9 fixes one artifact for both roles, so the browser build
//! carries the verifier code (never a key) and the API build carries the
//! solver. The reviewed JavaScript glue and the `.wasm` are pinned together.

#![forbid(unsafe_code)]

use nso_pow::{
    Bind, Challenge, Difficulty, EvidenceKey, IssueRequest, Key, KeyId, KeyRing, Puzzle, Salt,
    TIER_TABLE, TtlSecs, UnixSecs, issue, verify,
};
use pow_solver::{MemLimit, Solver as PowSolver, Step};
use wasm_bindgen::prelude::*;

/// Bytes of one key-ring entry: the key id, then the 32-byte key.
const RING_ENTRY_LEN: usize = 33;

/// The largest integer a JS number holds exactly (2^53 - 1).
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// A JS number that must be an integer in `0..=max`, converted exactly: it goes
/// through its shortest decimal form, so NaN, infinities, fractions, negatives
/// and anything above `max` are refused and nothing wraps.
fn int_arg(name: &str, value: f64, max: u64) -> Result<u64, JsError> {
    value
        .to_string()
        .parse::<u64>()
        .ok()
        .filter(|number| *number <= max)
        .ok_or_else(|| JsError::new(&format!("{name} must be an integer from 0 to {max}")))
}

/// A JS number that must be an integer in `0..=255`.
fn byte_arg(name: &str, value: f64) -> Result<u8, JsError> {
    u8::try_from(int_arg(name, value, u64::from(u8::MAX))?)
        .map_err(|_| JsError::new(&format!("{name} must be an integer from 0 to 255")))
}

/// Unix seconds: an integer in `0..=2^53 - 1`.
fn now_arg(value: f64) -> Result<UnixSecs, JsError> {
    int_arg("now", value, MAX_SAFE_INTEGER).map(UnixSecs::new)
}

/// A byte slice that must have exactly `N` bytes.
fn array_arg<const N: usize>(name: &str, value: &[u8]) -> Result<[u8; N], JsError> {
    <[u8; N]>::try_from(value)
        .map_err(|_| JsError::new(&format!("{name} must be exactly {N} bytes")))
}

/// Verifies and issues challenges for a key ring.
#[wasm_bindgen]
pub struct Verifier {
    ring: KeyRing,
}

#[wasm_bindgen]
impl Verifier {
    /// Builds a verifier from `N * 33` bytes: for each key its id (1 byte)
    /// then the 32-byte key, `1 <= N <= 8`.
    ///
    /// # Errors
    ///
    /// Throws on an empty or mis-sized ring, a duplicate id or more than 8 keys.
    #[wasm_bindgen(constructor)]
    pub fn new(ring: &[u8]) -> Result<Verifier, JsError> {
        if ring.is_empty() || !ring.len().is_multiple_of(RING_ENTRY_LEN) {
            return Err(JsError::new("ring must be 33 bytes per key and not empty"));
        }
        let mut keys = KeyRing::new();
        let (entries, _) = ring.as_chunks::<RING_ENTRY_LEN>();
        for &[id, ref key @ ..] in entries {
            keys.insert(KeyId::new(id), Key::new(*key))?;
        }
        Ok(Self { ring: keys })
    }

    /// Verifies a solution (`pow-v1` section 7).
    ///
    /// Returns `[0, challenge_id (16), expires_at (8, big-endian)]` on success
    /// or `[code]` with the `Reject` discriminant (1 to 7).
    ///
    /// # Errors
    ///
    /// Throws when `bind` is not 16 bytes.
    pub fn verify(
        &self,
        challenge: &[u8],
        solution: &[u8],
        bind: &[u8],
        now: f64,
    ) -> Result<Vec<u8>, JsError> {
        let bind = Bind::new(array_arg("bind", bind)?);
        Ok(
            match verify(&self.ring, challenge, solution, &bind, now_arg(now)?) {
                Ok(verified) => {
                    let mut out = vec![0];
                    out.extend_from_slice(&verified.challenge_id);
                    out.extend_from_slice(&verified.expires_at.get().to_be_bytes());
                    out
                }
                Err(reject) => vec![reject.code()],
            },
        )
    }

    /// Issues a 50-byte BLAKE3 challenge signed by `key_id`.
    ///
    /// # Errors
    ///
    /// Throws on an out-of-range number, a wrong-sized `bind` or `salt`, an
    /// unknown signing key or a `now` that does not fit the 32-bit `issued_at`.
    #[wasm_bindgen(js_name = issue)]
    pub fn issue_challenge(
        &self,
        key_id: f64,
        bits: f64,
        ttl: f64,
        bind: &[u8],
        salt: &[u8],
        now: f64,
    ) -> Result<Vec<u8>, JsError> {
        let request = IssueRequest {
            key_id: KeyId::new(byte_arg("keyId", key_id)?),
            puzzle: Puzzle::Blake3 {
                bits: Difficulty::new(byte_arg("bits", bits)?),
            },
            bind: Bind::new(array_arg("bind", bind)?),
            ttl: TtlSecs::new(byte_arg("ttl", ttl)?),
            salt: Salt::new(array_arg("salt", salt)?),
        };
        Ok(issue(&self.ring, &request, now_arg(now)?)?
            .as_bytes()
            .to_vec())
    }
}

/// The HTTPS binding (`pow-v1` section 6): 16 bytes.
///
/// # Errors
///
/// Throws when `endpoint` is not an integer from 0 to 255 or `identifier_hash`
/// is not 32 bytes.
#[wasm_bindgen(js_name = bindHttps)]
pub fn bind_https(endpoint: f64, identifier_hash: &[u8]) -> Result<Vec<u8>, JsError> {
    let endpoint = byte_arg("endpoint", endpoint)?;
    let hash = array_arg::<32>("identifierHash", identifier_hash)?;
    Ok(Bind::https(endpoint, &hash).as_bytes().to_vec())
}

/// The game-door binding (`pow-v1` section 6): 16 bytes. `evidence_key` is 4
/// bytes (IPv4 /32) or 8 bytes (IPv6 /64).
///
/// # Errors
///
/// Throws when `conn_nonce` is not 16 bytes or `evidence_key` is neither 4 nor 8.
#[wasm_bindgen(js_name = bindGameDoor)]
pub fn bind_game_door(conn_nonce: &[u8], evidence_key: &[u8]) -> Result<Vec<u8>, JsError> {
    let nonce = array_arg::<16>("connNonce", conn_nonce)?;
    let key = match evidence_key.len() {
        4 => EvidenceKey::V4(array_arg("evidenceKey", evidence_key)?),
        8 => EvidenceKey::V6Prefix(array_arg("evidenceKey", evidence_key)?),
        _ => return Err(JsError::new("evidenceKey must be 4 or 8 bytes")),
    };
    Ok(Bind::game_door(&nonce, key).as_bytes().to_vec())
}

/// `0` when the bytes decode as a challenge, otherwise the `Reject` code
/// (1 `Malformed`, 2 `UnsupportedVersion`).
#[wasm_bindgen(js_name = challengeReject)]
#[must_use]
pub fn challenge_reject(challenge: &[u8]) -> u8 {
    Challenge::decode(challenge)
        .err()
        .map_or(0, nso_pow::Reject::code)
}

/// The tier table as `[tier1_base_bits, tier1_max_bits, tier2_bits, ladder_span]`.
#[wasm_bindgen(js_name = tierTable)]
#[must_use]
pub fn tier_table() -> Vec<u8> {
    vec![
        TIER_TABLE.tier1_base.get(),
        TIER_TABLE.tier1_max.get(),
        TIER_TABLE.tier2.get(),
        TIER_TABLE.ladder_span,
    ]
}

/// How the tier table was derived, including "phone calibration pending".
#[wasm_bindgen(js_name = tierOrigin)]
#[must_use]
pub fn tier_origin() -> String {
    TIER_TABLE.origin.to_string()
}

/// A BLAKE3 solver that works in caller-sized batches, so a Web Worker can
/// report progress and honour a cancel between batches. Cancelling is `free()`.
#[wasm_bindgen]
pub struct Solver {
    inner: PowSolver,
}

#[wasm_bindgen]
impl Solver {
    /// Starts a search over the whole nonce space.
    ///
    /// # Errors
    ///
    /// Throws `reject:<code>` (the `Reject` discriminant) when the bytes are not
    /// a supported challenge.
    #[wasm_bindgen(constructor)]
    pub fn new(challenge: &[u8]) -> Result<Solver, JsError> {
        let challenge = Challenge::decode(challenge)
            .map_err(|reject| JsError::new(&format!("reject:{}", reject.code())))?;
        let inner = PowSolver::new(&challenge, MemLimit::new(PowSolver::required_memory()))?;
        Ok(Self { inner })
    }

    /// Tries at most `budget` nonces. Returns `[0, permille_hi, permille_lo]`
    /// while pending, `[1, nonce (8, big-endian)]` when solved (the solution
    /// bytes) or `[2]` when the nonce space is exhausted.
    ///
    /// # Errors
    ///
    /// Throws when `budget` is not an integer from 0 to 4,294,967,295.
    pub fn step(&mut self, budget: f64) -> Result<Vec<u8>, JsError> {
        let budget = int_arg("budget", budget, u64::from(u32::MAX))?;
        Ok(match self.inner.step(budget) {
            Step::Pending { permille } => {
                let [hi, lo] = permille.to_be_bytes();
                vec![0, hi, lo]
            }
            Step::Solved(solution) => {
                let mut out = vec![1];
                out.extend_from_slice(&solution.to_bytes());
                out
            }
            Step::Exhausted => vec![2],
        })
    }
}
