//! Criterion benches for `verify` (accept and each reject class), the decoder
//! and the binding constructors. `scripts/bench-gate.sh` compares the
//! `verify/*` medians with the committed baseline of the same named host.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use nso_pow::{
    Bind, Challenge, Difficulty, EvidenceKey, IssueRequest, Key, KeyId, KeyRing, Nonce, Puzzle,
    Salt, Solution, TtlSecs, UnixSecs, issue, verify,
};

const NOW: u64 = 1_700_000_000;

struct Inputs {
    ring: KeyRing,
    bind: Bind,
    other_bind: Bind,
    good: Vec<u8>,
    solution: [u8; 8],
    bad_solution: [u8; 8],
}

fn inputs() -> Inputs {
    let mut ring = KeyRing::new();
    ring.insert(KeyId::new(1), Key::new([1; 32])).unwrap();
    let bind = Bind::new([7; 16]);
    let ch = issue(
        &ring,
        &IssueRequest {
            key_id: KeyId::new(1),
            puzzle: Puzzle::Blake3 {
                bits: Difficulty::new(8),
            },
            bind,
            ttl: TtlSecs::new(60),
            salt: Salt::new([3; 8]),
        },
        UnixSecs::new(NOW),
    )
    .unwrap();
    let nonce = (0u64..1_000_000)
        .map(Nonce::new)
        .find(|n| ch.is_solved_by(*n))
        .unwrap();
    let bad = (0u64..1_000_000)
        .map(Nonce::new)
        .find(|n| !ch.is_solved_by(*n))
        .unwrap();
    Inputs {
        ring,
        bind,
        other_bind: Bind::new([8; 16]),
        good: ch.as_bytes().to_vec(),
        solution: Solution::new(nonce).to_bytes(),
        bad_solution: Solution::new(bad).to_bytes(),
    }
}

fn bench_verify(c: &mut Criterion) {
    let i = inputs();
    let now = UnixSecs::new(NOW + 5);
    let mut bad_mac = i.good.clone();
    bad_mac[40] ^= 1;
    let mut unknown_key = i.good.clone();
    unknown_key[9] = 200;
    let mut ver2 = i.good.clone();
    ver2[0] = 2;

    let mut g = c.benchmark_group("verify");
    let mut run = |name: &str, ch: &[u8], sol: &[u8], bind: &Bind, now: UnixSecs| {
        g.bench_function(name, |b| {
            b.iter(|| {
                verify(
                    black_box(&i.ring),
                    black_box(ch),
                    black_box(sol),
                    black_box(bind),
                    black_box(now),
                )
            });
        });
    };
    run("accept", &i.good, &i.solution, &i.bind, now);
    run("malformed", &i.good[..2], &i.solution, &i.bind, now);
    run("unsupported_version", &ver2, &i.solution, &i.bind, now);
    run("unknown_key", &unknown_key, &i.solution, &i.bind, now);
    run("bad_mac", &bad_mac, &i.solution, &i.bind, now);
    run(
        "expired",
        &i.good,
        &i.solution,
        &i.bind,
        UnixSecs::new(NOW + 61),
    );
    run("bind_mismatch", &i.good, &i.solution, &i.other_bind, now);
    run("below_target", &i.good, &i.bad_solution, &i.bind, now);
    g.finish();
}

fn bench_codec_and_bind(c: &mut Criterion) {
    let i = inputs();
    c.bench_function("decode/challenge", |b| {
        b.iter(|| Challenge::decode(black_box(&i.good)));
    });
    c.bench_function("bind/https", |b| {
        b.iter(|| Bind::https(black_box(1), black_box(&[5; 32])));
    });
    c.bench_function("bind/game_door_v4", |b| {
        b.iter(|| {
            Bind::game_door(
                black_box(&[6; 16]),
                EvidenceKey::V4(black_box([192, 0, 2, 7])),
            )
        });
    });
}

criterion_group!(benches, bench_verify, bench_codec_and_bind);
criterion_main!(benches);
