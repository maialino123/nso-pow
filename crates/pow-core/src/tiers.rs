//! Starting difficulty values of the two BLAKE3 tiers (`pow-v1` section 10).
//!
//! This is the one place a tier `bits` value exists. Tier 1 and the cap are
//! computed in `const` code from the measured single-thread solve rate, so the
//! numbers cannot drift from the measurement they were derived from; every
//! other form (the JSON file, the WASM accessor, the Godot accessor) is
//! generated from or compared with [`TIER_TABLE`].
//!
//! **Phone calibration pending.** The rate is the one measured on the
//! development Mac. The 150 ms and 8 s targets are for the low-end reference
//! phone, which does not exist yet, so every value here is a starting point.

use crate::Difficulty;

/// Measured BLAKE3 solve rate per thread, hashes per second: the lowest of
/// three `pow-bench run` medians (12.18, 12.23, 12.49 million) rounded down to
/// a whole million. 58-byte input, Apple M1 Max, release profile, loaded host.
const RATE_HASHES_PER_SEC: u64 = 12_000_000;
/// Tier-1 entry target, milliseconds of median solve time.
const ENTRY_TARGET_MS: u64 = 150;
/// Cap target, milliseconds of median solve time.
const CAP_TARGET_MS: u64 = 8_000;
/// Width of the tier-1 ladder: `d0 + 10` (`pow-v1` section 10).
const LADDER_SPAN: u8 = 10;
/// `ln 2` in millionths, rounded down.
const LN2_MICROS: u128 = 693_147;

/// The largest `bits` whose median solve time, `ln 2 * 2^bits / rate`, is at
/// most `target_ms`.
const fn largest_bits_within(rate: u64, target_ms: u64) -> u8 {
    let budget = target_ms as u128 * rate as u128 * 1_000_000;
    let mut bits = 0u8;
    while bits < 63 && LN2_MICROS * (1u128 << (bits + 1)) * 1_000 <= budget {
        bits += 1;
    }
    bits
}

const CAP_BITS: u8 = largest_bits_within(RATE_HASHES_PER_SEC, CAP_TARGET_MS);
const TIER1_BASE_BITS: u8 = largest_bits_within(RATE_HASHES_PER_SEC, ENTRY_TARGET_MS);
const TIER2_BITS: u8 = CAP_BITS;
const TIER1_MAX_BITS: u8 = if TIER1_BASE_BITS + LADDER_SPAN < TIER2_BITS - 1 {
    TIER1_BASE_BITS + LADDER_SPAN
} else {
    TIER2_BITS - 1
};

const _: () = assert!(TIER1_BASE_BITS < TIER1_MAX_BITS && TIER1_MAX_BITS < TIER2_BITS);

/// Starting `bits` for the BLAKE3 tiers. The admission layer decides who
/// solves what; this only says how hard each tier is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TierTable {
    /// Tier-1 base `d0`: the entry difficulty, `bits = d0 + ceil(log2(score / 8))`.
    pub tier1_base: Difficulty,
    /// Highest tier-1 difficulty: `min(d0 + ladder_span, tier2 - 1)`, always
    /// below tier 2.
    pub tier1_max: Difficulty,
    /// Tier 2: a higher BLAKE3 difficulty than any tier-1 value. It is also the
    /// cap: no tier is harder.
    pub tier2: Difficulty,
    /// The tier-1 ladder width before the cap is applied.
    pub ladder_span: u8,
    /// How the values were derived and what is still pending.
    pub origin: &'static str,
}

/// The starting values, derived from the measured rate.
pub const TIER_TABLE: TierTable = TierTable {
    tier1_base: Difficulty::new(TIER1_BASE_BITS),
    tier1_max: Difficulty::new(TIER1_MAX_BITS),
    tier2: Difficulty::new(TIER2_BITS),
    ladder_span: LADDER_SPAN,
    origin: "derived from 12.0 M hashes/s per thread (pow-bench solve rate, 58-byte input, Apple M1 Max, loaded host), median solve <= 150 ms for tier-1 entry and <= 8 s for the cap; phone calibration pending",
};
