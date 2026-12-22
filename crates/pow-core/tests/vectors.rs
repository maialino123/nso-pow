//! Runs the shared `pow-v1` vector file through the implementation and checks
//! its pin.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::fs;
use std::path::PathBuf;

use nso_pow::{
    Bind, Difficulty, EvidenceKey, IssueRequest, Key, KeyId, KeyRing, Puzzle, Reject, Salt,
    TtlSecs, UnixSecs, issue, verify,
};
use serde_json::Value;
use sha2::{Digest, Sha256};

fn vectors_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vectors")
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, b| {
        write!(out, "{b:02x}").unwrap();
        out
    })
}

fn unhex(s: &str) -> Vec<u8> {
    assert!(s.len().is_multiple_of(2), "odd hex length");
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn array<const N: usize>(v: &Value) -> [u8; N] {
    unhex(v.as_str().unwrap()).try_into().unwrap()
}

fn num(v: &Value) -> u64 {
    v.as_u64().unwrap()
}

fn byte(v: &Value) -> u8 {
    u8::try_from(num(v)).unwrap()
}

fn ring(case: &Value) -> KeyRing {
    let mut ring = KeyRing::new();
    for k in case["keys"].as_array().unwrap() {
        ring.insert(KeyId::new(byte(&k["key_id"])), Key::new(array(&k["key"])))
            .unwrap();
    }
    ring
}

#[test]
fn pin_is_exactly_the_sha256_of_the_vector_file() {
    let file = fs::read(vectors_dir().join("pow-v1-vectors.json")).unwrap();
    let pin = fs::read(vectors_dir().join("pow-v1-vectors.json.sha256")).unwrap();
    assert_eq!(pin.len(), 65, "pin must be 64 hex characters and a newline");
    assert_eq!(pin[64], b'\n');
    assert!(
        pin[..64]
            .iter()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        "pin must be lowercase hex"
    );
    assert_eq!(
        std::str::from_utf8(&pin[..64]).unwrap(),
        hex(&Sha256::digest(&file)),
        "vector file changed without bumping the pin"
    );
}

#[test]
fn every_vector_case_gives_its_expected_outcome() {
    let doc: Value =
        serde_json::from_slice(&fs::read(vectors_dir().join("pow-v1-vectors.json")).unwrap())
            .unwrap();
    assert_eq!(doc["format"], 1);
    assert_eq!(doc["spec"], "pow-v1");
    let cases = doc["cases"].as_array().unwrap();
    let (mut binds, mut issues, mut verifies) = (0, 0, 0);
    let mut seen_rejects = std::collections::BTreeSet::new();
    for case in cases {
        let id = case["id"].as_str().unwrap();
        match case["op"].as_str().unwrap() {
            "bind" => {
                binds += 1;
                let got = match case["kind"].as_str().unwrap() {
                    "game-door" => {
                        let key = unhex(case["key"].as_str().unwrap());
                        let ek = match byte(&case["family"]) {
                            4 => EvidenceKey::V4(key.try_into().unwrap()),
                            6 => EvidenceKey::V6Prefix(key.try_into().unwrap()),
                            f => panic!("{id}: family {f}"),
                        };
                        Bind::game_door(&array(&case["conn_nonce"]), ek)
                    }
                    "https" => {
                        Bind::https(byte(&case["endpoint"]), &array(&case["identifier_hash"]))
                    }
                    k => panic!("{id}: kind {k}"),
                };
                assert_eq!(hex(got.as_bytes()), case["expect"]["bind"], "{id}");
            }
            "issue" => {
                issues += 1;
                let request = IssueRequest {
                    key_id: KeyId::new(byte(&case["key_id"])),
                    puzzle: {
                        assert_eq!((num(&case["alg"]), num(&case["param_set"])), (1, 0));
                        Puzzle::Blake3 {
                            bits: Difficulty::new(byte(&case["bits"])),
                        }
                    },
                    bind: Bind::new(array(&case["bind"])),
                    ttl: TtlSecs::new(byte(&case["ttl_s"])),
                    salt: Salt::new(array(&case["salt"])),
                };
                let got = issue(&ring(case), &request, UnixSecs::new(num(&case["now"]))).unwrap();
                assert_eq!(hex(got.as_bytes()), case["expect"]["issued"], "{id}");
            }
            "verify" => {
                verifies += 1;
                let got = verify(
                    &ring(case),
                    &unhex(case["challenge"].as_str().unwrap()),
                    &unhex(case["solution"].as_str().unwrap()),
                    &Bind::new(array(&case["bind"])),
                    UnixSecs::new(num(&case["now"])),
                );
                let expect = &case["expect"];
                if let Some(ok) = expect.get("ok") {
                    let v = got.unwrap_or_else(|e| panic!("{id}: rejected {e:?}"));
                    assert_eq!(hex(&v.challenge_id), ok["challenge_id"], "{id}");
                    assert_eq!(v.expires_at.get(), num(&ok["expires_at"]), "{id}");
                } else {
                    let e = got.expect_err(id);
                    assert_eq!(format!("{e:?}"), expect["reject"].as_str().unwrap(), "{id}");
                    assert_eq!(u64::from(e.code()), num(&expect["code"]), "{id}");
                    seen_rejects.insert(e.code());
                }
            }
            op => panic!("{id}: unknown op {op}"),
        }
    }
    assert!(
        binds >= 5 && issues >= 3 && verifies >= 40,
        "{binds} {issues} {verifies}"
    );
    let all: std::collections::BTreeSet<u8> = Reject::ALL.iter().map(|r| r.code()).collect();
    assert_eq!(
        seen_rejects, all,
        "every Reject variant needs a vector case"
    );
}
