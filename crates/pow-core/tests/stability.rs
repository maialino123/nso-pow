//! The consumer-visible contract of `pow-core` 0.2.x. Each item here is read by
//! the edge or the web through a boundary (a `u8` across WASM or the Godot
//! extension, a struct literal, a function pointer, a pinned file), so a change
//! fails here before it reaches a consumer.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use nso_pow::{Bind, KeyRing, Reject, UnixSecs, Verified, verify};
use sha2::{Digest, Sha256};

/// The released `verify` shape.
type VerifyFn = fn(&KeyRing, &[u8], &[u8], &Bind, UnixSecs) -> Result<Verified, Reject>;

/// sha256 of `vectors/pow-v1-vectors.json` as released in 0.2.0.
const VECTORS_SHA256: &str = "5ff403fa30835965d978a8347c3f2f08903e159d6d6b8744e3566669e1468c5d";

#[test]
fn reject_codes_are_the_released_values() {
    let released = [
        (Reject::Malformed, 1u8),
        (Reject::UnsupportedVersion, 2),
        (Reject::UnknownKey, 3),
        (Reject::BadMac, 4),
        (Reject::Expired, 5),
        (Reject::BindMismatch, 6),
        (Reject::BelowTarget, 7),
    ];
    assert_eq!(Reject::ALL.len(), released.len());
    for (reject, code) in released {
        assert_eq!(reject.code(), code, "{reject:?}");
        assert_eq!(Reject::from_code(code), Some(reject), "{reject:?}");
    }
    assert_eq!(Reject::from_code(0), None);
    assert_eq!(Reject::from_code(8), None);
}

#[test]
fn verified_has_exactly_two_public_fields() {
    let proof = Verified {
        challenge_id: [7u8; 16],
        expires_at: UnixSecs::new(1_700_000_060),
    };
    // Exhaustive: a new field is a compile error here.
    let Verified {
        challenge_id,
        expires_at,
    } = proof;
    assert_eq!(challenge_id, [7u8; 16]);
    assert_eq!(expires_at.get(), 1_700_000_060);
}

#[test]
fn verify_keeps_its_signature() {
    let _: VerifyFn = verify;
}

#[test]
fn the_vector_file_is_byte_identical_to_0_2_0() {
    let file = fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vectors/pow-v1-vectors.json"),
    )
    .unwrap();
    let digest = Sha256::digest(&file);
    let hex = digest.iter().fold(String::new(), |mut out, b| {
        write!(out, "{b:02x}").unwrap();
        out
    });
    assert_eq!(hex, VECTORS_SHA256);
}
