//! Writes the exported form of the tier table: `tiers/pow-v1-tiers.json`.
//! Deterministic; `scripts/check.sh` regenerates it and compares the bytes.
//!
//! Usage: `gen-tiers <out.json>`

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
    clippy::print_stderr,
    missing_docs
)]

use nso_pow::TIER_TABLE;
use serde_json::json;

fn main() {
    let out = std::env::args()
        .nth(1)
        .expect("usage: gen-tiers <out.json>");
    let doc = json!({
        "format": 1,
        "spec": "pow-v1",
        "tier1_base_bits": TIER_TABLE.tier1_base.get(),
        "tier1_max_bits": TIER_TABLE.tier1_max.get(),
        "tier2_bits": TIER_TABLE.tier2.get(),
        "ladder_span": TIER_TABLE.ladder_span,
        "origin": TIER_TABLE.origin,
    });
    let mut text = serde_json::to_string_pretty(&doc).unwrap();
    text.push('\n');
    std::fs::write(out, text).unwrap();
}
