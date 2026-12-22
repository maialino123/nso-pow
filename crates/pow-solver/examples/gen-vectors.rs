//! Generates `vectors/pow-v1-vectors.json` and, with `--corpus <dir>`, the fuzz
//! seed corpora. Deterministic: test keys, salts and binds come from fixed ASCII
//! labels through BLAKE3 derive-key; no RNG, no clock.
//!
//! Every case is written with its *intended* outcome. The expected values are
//! computed here from `pow-v1` with raw `blake3` calls (never through the
//! implementation under test); the implementation is then run over every case
//! and the generator aborts when it disagrees.
//!
//! Usage: `gen-vectors <out.json> [--corpus <dir>]`

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::infinite_iter,
    clippy::maybe_infinite_iter,
    clippy::type_complexity,
    clippy::needless_pass_by_value,
    clippy::needless_pass_by_ref_mut,
    missing_docs
)]

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use nso_pow::{
    Bind, Difficulty, EvidenceKey, IssueRequest, Key, KeyId, KeyRing, Puzzle, Reject, Salt,
    TtlSecs, UnixSecs, issue, verify,
};
use serde_json::{Value, json};

const BASE: u64 = 1_700_000_000;
const KEY_CONTEXT: &str = "nso-pow test vectors v1 key";
const DATA_CONTEXT: &str = "nso-pow test vectors v1 data";

fn derive(context: &str, label: &str) -> [u8; 32] {
    blake3::derive_key(context, label.as_bytes())
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        write!(s, "{b:02x}").unwrap();
        s
    })
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn salt_for(label: &str) -> [u8; 8] {
    derive(DATA_CONTEXT, label)[..8].try_into().unwrap()
}

fn key_bytes(id: u8) -> [u8; 32] {
    derive(KEY_CONTEXT, &format!("key-{id}"))
}

/// Raw challenge builder written from `pow-v1` section 2.
#[derive(Clone)]
struct Raw {
    ver: u8,
    alg: u8,
    param_set: u8,
    bits: u8,
    issued_at: u32,
    ttl: u8,
    key_id: u8,
    salt: [u8; 8],
    bind: [u8; 16],
}

impl Raw {
    fn covered(&self) -> Vec<u8> {
        let mut v = vec![self.ver, self.alg, self.param_set, self.bits];
        v.extend_from_slice(&self.issued_at.to_be_bytes());
        v.push(self.ttl);
        v.push(self.key_id);
        v.extend_from_slice(&self.salt);
        v.extend_from_slice(&self.bind);
        assert_eq!(v.len(), 34);
        v
    }

    fn signed_with(&self, key: &[u8; 32]) -> Vec<u8> {
        let mut v = self.covered();
        let mac = blake3::keyed_hash(key, &v);
        v.extend_from_slice(&mac.as_bytes()[..16]);
        assert_eq!(v.len(), 50);
        v
    }

    fn signed(&self) -> Vec<u8> {
        self.signed_with(&key_bytes(self.key_id))
    }
}

fn lz(digest: &[u8; 32]) -> u32 {
    let mut n = 0;
    for &b in digest {
        if b == 0 {
            n += 8;
        } else {
            return n + b.leading_zeros();
        }
    }
    n
}

fn puzzle_digest(ch: &[u8], nonce: u64) -> [u8; 32] {
    let mut input = ch.to_vec();
    input.extend_from_slice(&nonce.to_be_bytes());
    *blake3::hash(&input).as_bytes()
}

/// First nonce whose digest has at least (`exact` = false) or exactly (`exact` = true) `zeros` zero bits.
fn find_nonce(ch: &[u8], zeros: u32, exact: bool) -> u64 {
    (0u64..)
        .find(|&n| {
            let l = lz(&puzzle_digest(ch, n));
            if exact { l == zeros } else { l >= zeros }
        })
        .unwrap()
}

/// First nonce whose digest has fewer than `bits` zero bits.
fn find_failing_nonce(ch: &[u8], bits: u32) -> u64 {
    (0u64..)
        .find(|&n| lz(&puzzle_digest(ch, n)) < bits)
        .unwrap()
}

struct Gen {
    cases: Vec<Value>,
    verify_inputs: Vec<(Vec<u8>, Vec<u8>, [u8; 16], u64, bool)>,
    challenges: BTreeSet<Vec<u8>>,
    solutions: BTreeSet<Vec<u8>>,
}

fn ring_json() -> Value {
    json!([
        {"key_id": 1, "key": hex(&key_bytes(1))},
        {"key_id": 2, "key": hex(&key_bytes(2))},
    ])
}

fn reject_expect(r: Reject) -> Value {
    json!({"reject": format!("{r:?}"), "code": r.code()})
}

impl Gen {
    fn verify_case(
        &mut self,
        id: &str,
        keys: Value,
        now: u64,
        bind: [u8; 16],
        challenge: &[u8],
        solution: &[u8],
        expect: Value,
        bind_matches: bool,
    ) {
        self.challenges.insert(challenge.to_vec());
        self.solutions.insert(solution.to_vec());
        self.verify_inputs.push((
            challenge.to_vec(),
            solution.to_vec(),
            bind,
            now,
            bind_matches,
        ));
        self.cases.push(json!({
            "id": id, "op": "verify", "keys": keys, "now": now, "bind": hex(&bind),
            "challenge": hex(challenge), "solution": hex(solution), "expect": expect,
        }));
    }

    fn ok(&mut self, id: &str, raw: &Raw, now: u64, zeros_exact: Option<u32>) {
        let ch = raw.signed();
        let nonce = find_nonce(&ch, u32::from(raw.bits), false);
        let _ = zeros_exact;
        let expires = u64::from(raw.issued_at) + u64::from(raw.ttl);
        self.verify_case(
            id,
            ring_json(),
            now,
            raw.bind,
            &ch,
            &nonce.to_be_bytes(),
            json!({"ok": {"challenge_id": hex(&ch[34..]), "expires_at": expires}}),
            true,
        );
    }

    fn reject(
        &mut self,
        id: &str,
        raw_bytes: &[u8],
        sol: &[u8],
        now: u64,
        bind: [u8; 16],
        r: Reject,
        bind_matches: bool,
    ) {
        self.verify_case(
            id,
            ring_json(),
            now,
            bind,
            raw_bytes,
            sol,
            reject_expect(r),
            bind_matches,
        );
    }
}

fn bind_of(label: &str) -> [u8; 16] {
    derive(DATA_CONTEXT, &format!("bind-{label}"))[..16]
        .try_into()
        .unwrap()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = PathBuf::from(
        args.first()
            .expect("usage: gen-vectors <out.json> [--corpus <dir>]"),
    );
    let corpus = args
        .iter()
        .position(|a| a == "--corpus")
        .map(|i| PathBuf::from(&args[i + 1]));

    let mut g = Gen {
        cases: Vec::new(),
        verify_inputs: Vec::new(),
        challenges: BTreeSet::new(),
        solutions: BTreeSet::new(),
    };

    // bind
    let conn = derive(DATA_CONTEXT, "conn-nonce")[..16].to_vec();
    let id_hash = derive(DATA_CONTEXT, "identifier-hash");
    let bind_cases: Vec<(&str, Value, Vec<u8>, String)> = vec![
        (
            "bind-game-door-ipv4",
            json!({"kind": "game-door", "conn_nonce": hex(&conn), "family": 4, "key": hex(&[192, 0, 2, 7])}),
            [conn.clone(), vec![4], vec![192, 0, 2, 7]].concat(),
            "nso-pow v1 bind game-door".into(),
        ),
        (
            "bind-game-door-ipv6",
            json!({"kind": "game-door", "conn_nonce": hex(&conn), "family": 6, "key": hex(&[0x20, 0x01, 0x0d, 0xb8, 0, 1, 0, 2])}),
            [
                conn.clone(),
                vec![6],
                vec![0x20, 0x01, 0x0d, 0xb8, 0, 1, 0, 2],
            ]
            .concat(),
            "nso-pow v1 bind game-door".into(),
        ),
        (
            "bind-https-endpoint-1",
            json!({"kind": "https", "endpoint": 1, "identifier_hash": hex(&id_hash)}),
            [vec![1], id_hash.to_vec()].concat(),
            "nso-pow v1 bind https".into(),
        ),
        (
            "bind-https-endpoint-2-no-identifier",
            json!({"kind": "https", "endpoint": 2, "identifier_hash": hex(&[0u8; 32])}),
            [vec![2], vec![0u8; 32]].concat(),
            "nso-pow v1 bind https".into(),
        ),
        (
            "bind-https-endpoint-3",
            json!({"kind": "https", "endpoint": 3, "identifier_hash": hex(&id_hash)}),
            [vec![3], id_hash.to_vec()].concat(),
            "nso-pow v1 bind https".into(),
        ),
    ];
    for (id, mut inputs, material, context) in bind_cases {
        let mut h = blake3::Hasher::new_derive_key(&context);
        h.update(&material);
        let mut expected = [0u8; 16];
        h.finalize_xof().fill(&mut expected);
        // implementation under test
        let got = match inputs["kind"].as_str().unwrap() {
            "game-door" => {
                let key = unhex(inputs["key"].as_str().unwrap());
                let ek = if key.len() == 4 {
                    EvidenceKey::V4(key.try_into().unwrap())
                } else {
                    EvidenceKey::V6Prefix(key.try_into().unwrap())
                };
                Bind::game_door(&conn.clone().try_into().unwrap(), ek)
            }
            _ => Bind::https(
                u8::try_from(inputs["endpoint"].as_u64().unwrap()).unwrap(),
                &unhex(inputs["identifier_hash"].as_str().unwrap())
                    .try_into()
                    .unwrap(),
            ),
        };
        assert_eq!(
            got.as_bytes(),
            &expected,
            "{id}: implementation disagrees with spec"
        );
        inputs["id"] = json!(id);
        inputs["op"] = json!("bind");
        inputs["expect"] = json!({"bind": hex(&expected)});
        g.cases.push(inputs);
    }

    // issue
    let mut ring = KeyRing::new();
    ring.insert(KeyId::new(1), Key::new(key_bytes(1))).unwrap();
    ring.insert(KeyId::new(2), Key::new(key_bytes(2))).unwrap();
    let issue_cases = [
        ("issue-bits-0-ttl-60-key-1", 1u8, 0u8, 60u8),
        ("issue-bits-8-ttl-0-key-1", 1, 8, 0),
        ("issue-bits-12-ttl-255-key-2", 2, 12, 255),
    ];
    for (id, key_id, bits, ttl) in issue_cases {
        let bind = bind_of(id);
        let salt = salt_for(id);
        let raw = Raw {
            ver: 1,
            alg: 1,
            param_set: 0,
            bits,
            issued_at: u32::try_from(BASE).unwrap(),
            ttl,
            key_id,
            salt,
            bind,
        };
        let expected = raw.signed();
        let got = issue(
            &ring,
            &IssueRequest {
                key_id: KeyId::new(key_id),
                puzzle: Puzzle::Blake3 {
                    bits: Difficulty::new(bits),
                },
                bind: Bind::new(bind),
                ttl: TtlSecs::new(ttl),
                salt: Salt::new(salt),
            },
            UnixSecs::new(BASE),
        )
        .unwrap();
        assert_eq!(got.as_bytes().as_slice(), expected.as_slice(), "{id}");
        g.challenges.insert(expected.clone());
        g.cases.push(json!({
            "id": id, "op": "issue", "keys": ring_json(), "key_id": key_id, "alg": 1, "param_set": 0,
            "bits": bits, "ttl_s": ttl, "salt": hex(&salt), "bind": hex(&bind), "now": BASE,
            "expect": {"issued": hex(&expected)},
        }));
    }

    // verify: accepts
    let mk = |bits: u8, ttl: u8, key_id: u8, label: &str| Raw {
        ver: 1,
        alg: 1,
        param_set: 0,
        bits,
        issued_at: u32::try_from(BASE).unwrap(),
        ttl,
        key_id,
        salt: salt_for(label),
        bind: bind_of(label),
    };
    for bits in [0u8, 8, 12, 16] {
        let label = format!("ok-bits-{bits}");
        let raw = mk(bits, 60, 1, &label);
        g.ok(&format!("verify-ok-bits-{bits}"), &raw, BASE + 5, None);
    }
    let raw = mk(8, 60, 1, "ok-at-issued-at");
    g.ok("verify-ok-now-equals-issued-at", &raw, BASE, None);
    let raw = mk(8, 60, 1, "ok-at-expires-at");
    g.ok("verify-ok-now-equals-expires-at", &raw, BASE + 60, None);
    let raw = mk(8, 0, 1, "ok-ttl-0");
    g.ok("verify-ok-ttl-0-same-second", &raw, BASE, None);
    let raw = mk(8, 255, 1, "ok-ttl-255");
    g.ok("verify-ok-ttl-255-last-second", &raw, BASE + 255, None);
    let raw = mk(8, 60, 2, "ok-key-2");
    g.ok("verify-ok-second-key", &raw, BASE + 1, None);

    // exact bits boundary
    {
        let raw = mk(8, 60, 1, "boundary");
        let ch = raw.signed();
        let exact = find_nonce(&ch, 8, true);
        let one_short = find_nonce(&ch, 7, true);
        let expires = BASE + 60;
        g.verify_case(
            "verify-ok-exactly-bits-zero-bits",
            ring_json(),
            BASE + 1,
            raw.bind,
            &ch,
            &exact.to_be_bytes(),
            json!({"ok": {"challenge_id": hex(&ch[34..]), "expires_at": expires}}),
            true,
        );
        g.reject(
            "verify-below-target-one-zero-bit-short",
            &ch,
            &one_short.to_be_bytes(),
            BASE + 1,
            raw.bind,
            Reject::BelowTarget,
            true,
        );
    }

    // one per reject variant and per step
    let raw = mk(8, 60, 1, "base");
    let base_ch = raw.signed();
    let good_nonce = find_nonce(&base_ch, 8, false);
    let good_sol = good_nonce.to_be_bytes();
    let bad_nonce = find_failing_nonce(&base_ch, 8);
    let now = BASE + 10;

    g.reject(
        "verify-malformed-empty-challenge",
        &[],
        &good_sol,
        now,
        raw.bind,
        Reject::Malformed,
        true,
    );
    g.reject(
        "verify-malformed-2-byte-challenge",
        &base_ch[..2],
        &good_sol,
        now,
        raw.bind,
        Reject::Malformed,
        true,
    );
    g.reject(
        "verify-malformed-valid-header-49-bytes",
        &base_ch[..49],
        &good_sol,
        now,
        raw.bind,
        Reject::Malformed,
        true,
    );
    let mut c51 = base_ch.clone();
    c51.push(0);
    g.reject(
        "verify-malformed-51-byte-challenge",
        &c51,
        &good_sol,
        now,
        raw.bind,
        Reject::Malformed,
        true,
    );
    g.reject(
        "verify-malformed-3-byte-valid-header",
        &base_ch[..3],
        &good_sol,
        now,
        raw.bind,
        Reject::Malformed,
        true,
    );
    g.reject(
        "verify-malformed-solution-7-bytes",
        &base_ch,
        &good_sol[..7],
        now,
        raw.bind,
        Reject::Malformed,
        true,
    );
    let mut s9 = good_sol.to_vec();
    s9.push(0);
    g.reject(
        "verify-malformed-solution-9-bytes",
        &base_ch,
        &s9,
        now,
        raw.bind,
        Reject::Malformed,
        true,
    );
    g.reject(
        "verify-malformed-solution-empty",
        &base_ch,
        &[],
        now,
        raw.bind,
        Reject::Malformed,
        true,
    );

    g.reject(
        "verify-unsupported-ver-2-3-bytes",
        &[2, 1, 0],
        &good_sol,
        now,
        raw.bind,
        Reject::UnsupportedVersion,
        true,
    );
    g.reject(
        "verify-unsupported-ver-0-3-bytes",
        &[0, 1, 0],
        &good_sol,
        now,
        raw.bind,
        Reject::UnsupportedVersion,
        true,
    );
    g.reject(
        "verify-unsupported-alg-2-3-bytes",
        &[1, 2, 0],
        &good_sol,
        now,
        raw.bind,
        Reject::UnsupportedVersion,
        true,
    );
    g.reject(
        "verify-unsupported-alg-0-3-bytes",
        &[1, 0, 0],
        &good_sol,
        now,
        raw.bind,
        Reject::UnsupportedVersion,
        true,
    );
    g.reject(
        "verify-unsupported-param-set-1-3-bytes",
        &[1, 1, 1],
        &good_sol,
        now,
        raw.bind,
        Reject::UnsupportedVersion,
        true,
    );
    g.reject(
        "verify-unsupported-ver-2-with-7-byte-solution",
        &[2, 1, 0],
        &good_sol[..7],
        now,
        raw.bind,
        Reject::UnsupportedVersion,
        true,
    );
    let mut alg2 = Raw {
        alg: 2,
        ..raw.clone()
    }
    .signed();
    g.reject(
        "verify-unsupported-alg-2-with-9-byte-solution",
        &alg2,
        &s9,
        now,
        raw.bind,
        Reject::UnsupportedVersion,
        true,
    );
    g.reject(
        "verify-unsupported-alg-2-valid-mac",
        &alg2,
        &good_sol,
        now,
        raw.bind,
        Reject::UnsupportedVersion,
        true,
    );
    alg2 = Raw {
        param_set: 1,
        ..raw.clone()
    }
    .signed();
    g.reject(
        "verify-unsupported-param-set-1-valid-mac",
        &alg2,
        &good_sol,
        now,
        raw.bind,
        Reject::UnsupportedVersion,
        true,
    );
    let ver2 = Raw {
        ver: 2,
        ..raw.clone()
    }
    .signed();
    g.reject(
        "verify-unsupported-ver-2-valid-mac-50-bytes",
        &ver2,
        &good_sol,
        now,
        raw.bind,
        Reject::UnsupportedVersion,
        true,
    );
    let mut ver2_long = ver2.clone();
    ver2_long.extend_from_slice(&[0; 6]);
    g.reject(
        "verify-unsupported-ver-2-different-length",
        &ver2_long,
        &good_sol,
        now,
        raw.bind,
        Reject::UnsupportedVersion,
        true,
    );

    let unknown = Raw {
        key_id: 9,
        ..raw.clone()
    }
    .signed_with(&key_bytes(1));
    g.reject(
        "verify-unknown-key",
        &unknown,
        &good_sol,
        now,
        raw.bind,
        Reject::UnknownKey,
        true,
    );
    let mut unknown_bad_mac = unknown.clone();
    unknown_bad_mac[49] ^= 1;
    g.reject(
        "verify-unknown-key-and-bad-mac-is-unknown-key",
        &unknown_bad_mac,
        &good_sol,
        now,
        raw.bind,
        Reject::UnknownKey,
        true,
    );
    {
        // key 1 rotated out of the ring: challenge under key 1, ring holds only key 2.
        let keys = json!([{"key_id": 2, "key": hex(&key_bytes(2))}]);
        g.verify_case(
            "verify-unknown-key-rotated-out",
            keys,
            now,
            raw.bind,
            &base_ch,
            &good_sol,
            reject_expect(Reject::UnknownKey),
            true,
        );
    }

    let mut bad_mac = base_ch.clone();
    bad_mac[40] ^= 0x80;
    g.reject(
        "verify-bad-mac",
        &bad_mac,
        &good_sol,
        now,
        raw.bind,
        Reject::BadMac,
        true,
    );
    let mut lowered = base_ch.clone();
    lowered[3] = 1; // claim an easier target without re-signing
    g.reject(
        "verify-bad-mac-lowered-bits",
        &lowered,
        &good_sol,
        now,
        raw.bind,
        Reject::BadMac,
        true,
    );
    let wrong_key = raw.signed_with(&key_bytes(2));
    g.reject(
        "verify-bad-mac-signed-by-other-key",
        &wrong_key,
        &good_sol,
        now,
        raw.bind,
        Reject::BadMac,
        true,
    );
    g.reject(
        "verify-bad-mac-and-expired-is-bad-mac",
        &bad_mac,
        &good_sol,
        BASE + 61,
        raw.bind,
        Reject::BadMac,
        true,
    );

    g.reject(
        "verify-expired-one-second-after-expires-at",
        &base_ch,
        &good_sol,
        BASE + 61,
        raw.bind,
        Reject::Expired,
        true,
    );
    g.reject(
        "verify-expired-one-second-before-issued-at",
        &base_ch,
        &good_sol,
        BASE - 1,
        raw.bind,
        Reject::Expired,
        true,
    );
    g.reject(
        "verify-expired-long-after",
        &base_ch,
        &good_sol,
        BASE + 100_000,
        raw.bind,
        Reject::Expired,
        true,
    );
    let other_bind = bind_of("other");
    g.reject(
        "verify-expired-and-bad-bind-is-expired",
        &base_ch,
        &good_sol,
        BASE + 61,
        other_bind,
        Reject::Expired,
        false,
    );
    let fail_sol = bad_nonce.to_be_bytes();
    g.reject(
        "verify-expired-and-below-target-is-expired",
        &base_ch,
        &fail_sol,
        BASE + 61,
        raw.bind,
        Reject::Expired,
        true,
    );

    g.reject(
        "verify-bind-mismatch",
        &base_ch,
        &good_sol,
        now,
        other_bind,
        Reject::BindMismatch,
        false,
    );
    g.reject(
        "verify-bind-mismatch-and-below-target-is-bind-mismatch",
        &base_ch,
        &fail_sol,
        now,
        other_bind,
        Reject::BindMismatch,
        false,
    );

    g.reject(
        "verify-below-target",
        &base_ch,
        &fail_sol,
        now,
        raw.bind,
        Reject::BelowTarget,
        true,
    );
    let hard = Raw {
        bits: 255,
        ..raw.clone()
    }
    .signed();
    g.reject(
        "verify-below-target-bits-255",
        &hard,
        &good_sol,
        now,
        raw.bind,
        Reject::BelowTarget,
        true,
    );

    // run the implementation over every case; abort on disagreement
    let mut implementation_ring = KeyRing::new();
    for case in &g.cases {
        if case["op"] != "verify" {
            continue;
        }
        let mut ring = KeyRing::new();
        for k in case["keys"].as_array().unwrap() {
            let kid = u8::try_from(k["key_id"].as_u64().unwrap()).unwrap();
            let kb: [u8; 32] = unhex(k["key"].as_str().unwrap()).try_into().unwrap();
            ring.insert(KeyId::new(kid), Key::new(kb)).unwrap();
        }
        implementation_ring = ring.clone();
        let bind: [u8; 16] = unhex(case["bind"].as_str().unwrap()).try_into().unwrap();
        let got = verify(
            &ring,
            &unhex(case["challenge"].as_str().unwrap()),
            &unhex(case["solution"].as_str().unwrap()),
            &Bind::new(bind),
            UnixSecs::new(case["now"].as_u64().unwrap()),
        );
        let expect = &case["expect"];
        let want: Result<(Vec<u8>, u64), Reject> = if let Some(ok) = expect.get("ok") {
            Ok((
                unhex(ok["challenge_id"].as_str().unwrap()),
                ok["expires_at"].as_u64().unwrap(),
            ))
        } else {
            let code = u8::try_from(expect["code"].as_u64().unwrap()).unwrap();
            let r = Reject::from_code(code).unwrap();
            assert_eq!(format!("{r:?}"), expect["reject"].as_str().unwrap());
            Err(r)
        };
        let got = got.map(|v| (v.challenge_id.to_vec(), v.expires_at.get()));
        assert_eq!(
            got, want,
            "case {}: implementation disagrees with the intended outcome",
            case["id"]
        );
    }
    let _ = implementation_ring;

    let doc = json!({"format": 1, "spec": "pow-v1", "cases": g.cases});
    let mut text = serde_json::to_string_pretty(&doc).unwrap();
    text.push('\n');
    fs::write(&out, text).unwrap();

    if let Some(dir) = corpus {
        let write_set = |name: &str, items: Vec<Vec<u8>>| {
            let d = dir.join(name);
            fs::create_dir_all(&d).unwrap();
            for item in items {
                let file = hex(blake3::hash(&item).as_bytes());
                fs::write(d.join(&file[..40]), item).unwrap();
            }
        };
        write_set("decode_challenge", g.challenges.iter().cloned().collect());
        write_set("decode_solution", g.solutions.iter().cloned().collect());
        // verify_any: now (8) | flags (1) | challenge length (1) | challenge | solution.
        // flags bit 0: recompute the MAC with test key 1; bit 1: use the challenge's own bind.
        let mut seeds = Vec::new();
        for (ch, sol, bind, now, bind_matches) in &g.verify_inputs {
            let mut flags = 0u8;
            if *bind_matches && ch.len() >= 34 && ch[18..34] == bind[..] {
                flags |= 2;
            }
            let Ok(len) = u8::try_from(ch.len()) else {
                continue;
            };
            let mut seed = now.to_be_bytes().to_vec();
            seed.push(flags);
            seed.push(len);
            seed.extend_from_slice(ch);
            seed.extend_from_slice(sol);
            seeds.push(seed);
        }
        write_set("verify_any", seeds);
    }
}
