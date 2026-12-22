//! Property test: `verify` accepts exactly when the MAC is valid, the challenge
//! is unexpired, the binding matches and the target is met, and otherwise names
//! the first failing check of `pow-v1` section 7.
//!
//! The reference predicate below is written from the contract with raw `blake3`
//! calls and calls no `nso_pow` function, so a bug in the crate cannot hide
//! behind the same bug in the oracle.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use nso_pow::{
    Bind, Difficulty, IssueRequest, Key, KeyId, KeyRing, Puzzle, Reject, Salt, TtlSecs, UnixSecs,
    issue, verify,
};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

#[derive(Clone, Debug)]
struct Scenario {
    keys: [[u8; 32]; 2],
    signer: usize,
    bits: u8,
    issued_at: u32,
    ttl: u8,
    salt: [u8; 8],
    bind: [u8; 16],
    other_bind: [u8; 16],
    use_solving_nonce: bool,
    random_nonce: u64,
    mac_fault: u8,
    key_fault: u8,
    time_fault: u8,
    time_delta: u64,
    bind_fault: bool,
    shape_fault: u8,
    fault_index: usize,
}

fn scenario() -> impl Strategy<Value = Scenario> {
    // Each fault selector is 0 about three times in four, so every combination of
    // faults occurs many times within 10,000 cases.
    let selector =
        |max: u8| (0u8..4 * max).prop_map(move |v| if v < 3 * max { 0 } else { v - 3 * max + 1 });
    (
        (any::<[u8; 32]>(), any::<[u8; 32]>(), 0usize..2, 0u8..=10),
        (
            prop_oneof![3 => 1_000_000_000u32..1_100_000_000, 1 => any::<u32>()],
            any::<u8>(),
        ),
        (any::<[u8; 8]>(), any::<[u8; 16]>(), any::<[u8; 16]>()),
        (
            any::<bool>(),
            0u64..4096,
            selector(2),
            selector(2),
            selector(5),
            any::<u64>(),
            0u8..4,
            selector(4),
            0usize..80,
        ),
    )
        .prop_map(
            |(
                (k0, k1, signer, bits),
                (issued_at, ttl),
                (salt, bind, other_bind),
                (
                    use_solving_nonce,
                    random_nonce,
                    mac_fault,
                    key_fault,
                    time_fault,
                    time_delta,
                    bind_sel,
                    shape_fault,
                    fault_index,
                ),
            )| Scenario {
                keys: [k0, k1],
                signer,
                bits,
                issued_at,
                ttl,
                salt,
                bind,
                other_bind,
                use_solving_nonce,
                random_nonce,
                mac_fault,
                key_fault,
                time_fault,
                time_delta,
                bind_fault: bind_sel == 0,
                shape_fault,
                fault_index,
            },
        )
}

fn leading_zero_bits(d: &[u8; 32]) -> u32 {
    let mut n = 0;
    for &b in d {
        if b == 0 {
            n += 8;
        } else {
            return n + b.leading_zeros();
        }
    }
    n
}

/// `pow-v1` sections 5 and 7, nothing else.
fn reference(
    ring: &[(u8, [u8; 32])],
    ch: &[u8],
    sol: &[u8],
    bind: &[u8; 16],
    now: u64,
) -> Result<([u8; 16], u64), Reject> {
    if ch.len() < 3 {
        return Err(Reject::Malformed);
    }
    if ch[0] != 1 {
        return Err(Reject::UnsupportedVersion);
    }
    if ch[1] != 1 || ch[2] != 0 {
        return Err(Reject::UnsupportedVersion);
    }
    if ch.len() != 50 || sol.len() != 8 {
        return Err(Reject::Malformed);
    }
    let Some((_, key)) = ring.iter().find(|(id, _)| *id == ch[9]) else {
        return Err(Reject::UnknownKey);
    };
    let mac = blake3::keyed_hash(key, &ch[..34]);
    if mac.as_bytes()[..16] != ch[34..50] {
        return Err(Reject::BadMac);
    }
    let issued_at = u64::from(u32::from_be_bytes(ch[4..8].try_into().unwrap()));
    let expires_at = issued_at + u64::from(ch[8]);
    if now < issued_at || now > expires_at {
        return Err(Reject::Expired);
    }
    if ch[18..34] != bind[..] {
        return Err(Reject::BindMismatch);
    }
    let mut input = ch.to_vec();
    input.extend_from_slice(sol);
    let digest = *blake3::hash(&input).as_bytes();
    if leading_zero_bits(&digest) < u32::from(ch[3]) {
        return Err(Reject::BelowTarget);
    }
    Ok((ch[34..50].try_into().unwrap(), expires_at))
}

fn solving_nonce(ch: &[u8], bits: u8) -> u64 {
    (0u64..60_000)
        .find(|n| {
            let mut input = ch.to_vec();
            input.extend_from_slice(&n.to_be_bytes());
            leading_zero_bits(blake3::hash(&input).as_bytes()) >= u32::from(bits)
        })
        .unwrap_or(0)
}

fn check(sc: &Scenario) -> Result<(), TestCaseError> {
    let key_ids = [1u8, 2u8];
    let ring_pairs: Vec<(u8, [u8; 32])> = key_ids.iter().copied().zip(sc.keys).collect();
    let mut ring = KeyRing::new();
    for (id, key) in &ring_pairs {
        ring.insert(KeyId::new(*id), Key::new(*key)).unwrap();
    }
    let signer = key_ids[sc.signer];
    let request = IssueRequest {
        key_id: KeyId::new(signer),
        puzzle: Puzzle::Blake3 {
            bits: Difficulty::new(sc.bits),
        },
        bind: Bind::new(sc.bind),
        ttl: TtlSecs::new(sc.ttl),
        salt: Salt::new(sc.salt),
    };
    let issued = issue(&ring, &request, UnixSecs::new(u64::from(sc.issued_at))).unwrap();
    let mut ch = issued.as_bytes().to_vec();

    // issue is checked against an independent builder.
    let mut expected = vec![1, 1, 0, sc.bits];
    expected.extend_from_slice(&sc.issued_at.to_be_bytes());
    expected.extend_from_slice(&[sc.ttl, signer]);
    expected.extend_from_slice(&sc.salt);
    expected.extend_from_slice(&sc.bind);
    let tag = blake3::keyed_hash(&sc.keys[sc.signer], &expected);
    expected.extend_from_slice(&tag.as_bytes()[..16]);
    prop_assert_eq!(&ch, &expected);

    let nonce = if sc.use_solving_nonce {
        solving_nonce(&ch, sc.bits)
    } else {
        sc.random_nonce
    };
    let mut sol = nonce.to_be_bytes().to_vec();

    // Faults, each independent.
    let idx = sc.fault_index;
    match sc.mac_fault {
        1 => ch[34 + idx % 16] ^= 1,
        2 => ch[idx % 34] ^= 1 << (idx % 8),
        _ => {}
    }
    match sc.key_fault {
        1 => ch[9] = key_ids[1 - sc.signer],
        2 => ch[9] = 200,
        _ => {}
    }
    let issued = u64::from(sc.issued_at);
    let expires = issued + u64::from(sc.ttl);
    let now = match sc.time_fault {
        0 => issued + sc.time_delta % (u64::from(sc.ttl) + 1),
        1 => issued.wrapping_sub(1),
        2 => expires,
        3 => expires + 1,
        4 => issued.saturating_sub(1 + sc.time_delta % 1_000_000),
        _ => expires + 1 + sc.time_delta % 1_000_000,
    };
    let bind = if sc.bind_fault {
        sc.other_bind
    } else {
        sc.bind
    };
    match sc.shape_fault {
        1 => ch.truncate(idx % 50),
        2 => ch.extend_from_slice(&[0; 3]),
        3 => sol.truncate(idx % 8),
        4 => ch[idx % 3] = ch[idx % 3].wrapping_add(1),
        _ => {}
    }

    let want = reference(&ring_pairs, &ch, &sol, &bind, now);
    let got = verify(&ring, &ch, &sol, &Bind::new(bind), UnixSecs::new(now))
        .map(|v| (v.challenge_id, v.expires_at.get()));
    prop_assert_eq!(got, want);
    Ok(())
}

#[test]
fn verify_agrees_with_the_reference_predicate() {
    let config = Config {
        cases: 10_000,
        failure_persistence: None,
        ..Config::default()
    };
    let mut runner =
        TestRunner::new_with_rng(config, TestRng::deterministic_rng(RngAlgorithm::ChaCha));
    runner.run(&scenario(), |sc| check(&sc)).unwrap();
}

#[test]
fn every_outcome_class_is_actually_generated() {
    // Guards the generator: the property is only worth something if accepts and
    // every reject class occur in numbers.
    let mut runner = TestRunner::new_with_rng(
        Config {
            cases: 2_000,
            failure_persistence: None,
            ..Config::default()
        },
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    );
    let counts = std::cell::RefCell::new(std::collections::BTreeMap::<String, u32>::new());
    runner
        .run(&scenario(), |sc| {
            let ring_pairs = [(1u8, sc.keys[0]), (2u8, sc.keys[1])];
            let mut ring = KeyRing::new();
            for (id, key) in ring_pairs {
                ring.insert(KeyId::new(id), Key::new(key)).unwrap();
            }
            let request = IssueRequest {
                key_id: KeyId::new(ring_pairs[sc.signer].0),
                puzzle: Puzzle::Blake3 {
                    bits: Difficulty::new(sc.bits),
                },
                bind: Bind::new(sc.bind),
                ttl: TtlSecs::new(sc.ttl),
                salt: Salt::new(sc.salt),
            };
            let ch = issue(&ring, &request, UnixSecs::new(u64::from(sc.issued_at))).unwrap();
            let nonce = if sc.use_solving_nonce {
                solving_nonce(ch.as_bytes(), sc.bits)
            } else {
                sc.random_nonce
            };
            let mut ch = ch.as_bytes().to_vec();
            if sc.mac_fault == 1 {
                ch[40] ^= 1;
            }
            let outcome = match reference(
                &ring_pairs,
                &ch,
                &nonce.to_be_bytes(),
                &sc.bind,
                u64::from(sc.issued_at),
            ) {
                Ok(_) => "ok".to_string(),
                Err(e) => format!("{e:?}"),
            };
            *counts.borrow_mut().entry(outcome).or_default() += 1;
            Ok(())
        })
        .unwrap();
    let counts = counts.into_inner();
    for name in ["ok", "BadMac", "BelowTarget"] {
        assert!(
            counts.get(name).copied().unwrap_or(0) > 50,
            "{name}: {counts:?}"
        );
    }
}
