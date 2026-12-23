//! The tier table: derived from its measured input by an independent formula,
//! ordered as the contract requires, and equal to its exported JSON form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::fs;
use std::path::PathBuf;

use nso_pow::TIER_TABLE;
use serde_json::Value;

const RATE: f64 = 12_000_000.0;

fn median_ms(bits: u32) -> f64 {
    std::f64::consts::LN_2 * 2f64.powi(i32::try_from(bits).unwrap()) / RATE * 1_000.0
}

fn largest_bits_within(target_ms: f64) -> u8 {
    (0..=63u32)
        .rev()
        .find(|b| median_ms(*b) <= target_ms)
        .map(|b| u8::try_from(b).unwrap())
        .unwrap()
}

#[test]
fn values_are_the_independent_derivation_of_the_measured_rate() {
    let d0 = largest_bits_within(150.0);
    let cap = largest_bits_within(8_000.0);
    assert_eq!(TIER_TABLE.tier1_base.get(), d0);
    assert_eq!(TIER_TABLE.tier2.get(), cap);
    assert_eq!(
        TIER_TABLE.tier1_max.get(),
        (d0 + TIER_TABLE.ladder_span).min(cap - 1)
    );
    assert_eq!(TIER_TABLE.ladder_span, 10);
    assert!(
        median_ms(u32::from(d0) + 1) > 150.0 && median_ms(u32::from(cap) + 1) > 8_000.0,
        "the next harder value must break the target"
    );
}

#[test]
fn tier_two_is_harder_than_every_tier_one_value() {
    let t = TIER_TABLE;
    assert!(t.tier1_base < t.tier1_max, "ladder has no room");
    assert!(
        t.tier1_max < t.tier2,
        "tier 2 must exceed every tier-1 value"
    );
}

#[test]
fn origin_names_the_pending_calibration() {
    assert!(TIER_TABLE.origin.contains("phone calibration pending"));
}

#[test]
fn exported_json_equals_the_rust_table() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tiers/pow-v1-tiers.json");
    let doc: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(doc["format"], 1);
    assert_eq!(doc["spec"], "pow-v1");
    assert_eq!(doc["tier1_base_bits"], TIER_TABLE.tier1_base.get());
    assert_eq!(doc["tier1_max_bits"], TIER_TABLE.tier1_max.get());
    assert_eq!(doc["tier2_bits"], TIER_TABLE.tier2.get());
    assert_eq!(doc["ladder_span"], TIER_TABLE.ladder_span);
    assert_eq!(doc["origin"], TIER_TABLE.origin);
}
