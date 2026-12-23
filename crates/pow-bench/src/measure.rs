//! Verify latency and solve-rate measurement.

use std::hint::black_box;
use std::time::Instant;

use nso_pow::{
    Bind, Difficulty, IssueRequest, Key, KeyId, KeyRing, Nonce, Puzzle, Salt, Solution, TtlSecs,
    UnixSecs, issue, verify,
};
use pow_solver::{MemLimit, Solver, Step};
use serde_json::{Value, json};

use crate::env;
use crate::error::BenchError;
use crate::print_line;

const NOW: u64 = 1_700_000_000;
const BATCH: usize = 1_000;
const BATCH_F64: f64 = 1_000.0;
const BATCHES: usize = 1_000;
const WARMUP_BATCHES: usize = 100;

struct Case {
    name: &'static str,
    challenge: Vec<u8>,
    solution: [u8; 8],
    bind: Bind,
    now: UnixSecs,
}

fn cases(ring: &KeyRing) -> Result<Vec<Case>, BenchError> {
    let bind = Bind::new([7; 16]);
    let ch = issue(
        ring,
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
    .map_err(|e| BenchError::Setup(e.to_string()))?;
    let good = ch.as_bytes().to_vec();
    let solved = (0u64..1_000_000)
        .map(Nonce::new)
        .find(|n| ch.is_solved_by(*n))
        .ok_or_else(|| BenchError::Setup("no nonce".to_string()))?;
    let unsolved = (0u64..1_000_000)
        .map(Nonce::new)
        .find(|n| !ch.is_solved_by(*n))
        .ok_or_else(|| BenchError::Setup("no nonce".to_string()))?;
    let (sol, bad_sol) = (
        Solution::new(solved).to_bytes(),
        Solution::new(unsolved).to_bytes(),
    );
    let now = UnixSecs::new(NOW + 5);
    let mut bad_mac = good.clone();
    bad_mac[40] ^= 1;
    let mut unknown = good.clone();
    unknown[9] = 200;
    let mut ver2 = good.clone();
    ver2[0] = 2;
    let mk = |name, challenge: Vec<u8>, solution, bind, now| Case {
        name,
        challenge,
        solution,
        bind,
        now,
    };
    Ok(vec![
        mk("accept", good.clone(), sol, bind, now),
        mk("malformed", good[..2].to_vec(), sol, bind, now),
        mk("unsupported_version", ver2, sol, bind, now),
        mk("unknown_key", unknown, sol, bind, now),
        mk("bad_mac", bad_mac, sol, bind, now),
        mk("expired", good.clone(), sol, bind, UnixSecs::new(NOW + 61)),
        mk("bind_mismatch", good.clone(), sol, Bind::new([8; 16]), now),
        mk("below_target", good, bad_sol, bind, now),
    ])
}

/// Nearest-rank percentile of a sorted slice, `pct` in 0 to 100.
fn percentile(sorted: &[f64], pct: usize) -> f64 {
    let idx = (sorted.len().saturating_sub(1) * pct + 50) / 100;
    sorted.get(idx).copied().unwrap_or(f64::NAN)
}

fn time_case(ring: &KeyRing, case: &Case) -> Value {
    let mut means = Vec::with_capacity(BATCHES);
    for batch in 0..WARMUP_BATCHES + BATCHES {
        let start = Instant::now();
        for _ in 0..BATCH {
            black_box(verify(
                black_box(ring),
                black_box(&case.challenge),
                black_box(&case.solution),
                black_box(&case.bind),
                black_box(case.now),
            ))
            // The outcome is the measured work; black_box keeps it live.
            .ok();
        }
        let ns = start.elapsed().as_secs_f64() * 1e9 / BATCH_F64;
        if batch >= WARMUP_BATCHES {
            means.push(ns);
        }
    }
    means.sort_by(f64::total_cmp);
    json!({
        "p50_ns": percentile(&means, 50),
        "p99_ns": percentile(&means, 99),
        "min_ns": means.first(),
        "max_ns": means.last(),
    })
}

/// Hashes per second on one thread: a solver at 255 bits never hits, so every
/// step is pure search. This is the honest single-hash client; an attacker
/// using multi-lane SIMD hashing is faster per thread.
fn solve_rate(ring: &KeyRing) -> Result<Value, BenchError> {
    let ch = issue(
        ring,
        &IssueRequest {
            key_id: KeyId::new(1),
            puzzle: Puzzle::Blake3 {
                bits: Difficulty::new(255),
            },
            bind: Bind::new([7; 16]),
            ttl: TtlSecs::new(60),
            salt: Salt::new([5; 8]),
        },
        UnixSecs::new(NOW),
    )
    .map_err(|e| BenchError::Setup(e.to_string()))?;
    let mut rates = Vec::new();
    for _ in 0..5 {
        let mut solver = Solver::new(&ch, MemLimit::new(Solver::required_memory()))
            .map_err(|e| BenchError::Setup(e.to_string()))?;
        let start = Instant::now();
        let step = solver.step(1 << 23);
        let secs = start.elapsed().as_secs_f64();
        if !matches!(step, Step::Pending { .. }) {
            return Err(BenchError::Setup(
                "solver finished unexpectedly".to_string(),
            ));
        }
        let tried = u32::try_from(solver.tried()).map_err(|e| BenchError::Setup(e.to_string()))?;
        rates.push(f64::from(tried) / secs / 1e6);
    }
    rates.sort_by(f64::total_cmp);
    Ok(json!({
        "unit": "million hashes per second, one thread, 58-byte input",
        "repetitions": rates.len(),
        "min": rates.first(), "median": rates.get(2), "max": rates.last(),
    }))
}

pub(crate) fn run() -> Result<(), BenchError> {
    let mut ring = KeyRing::new();
    ring.insert(KeyId::new(1), Key::new([1; 32]))
        .map_err(|e| BenchError::Setup(e.to_string()))?;
    let load_before = env::load_sample()?;
    let mut classes = serde_json::Map::new();
    for case in cases(&ring)? {
        classes.insert(case.name.to_string(), time_case(&ring, &case));
    }
    let rate = solve_rate(&ring)?;
    let doc = json!({
        "environment": env::environment("pow-bench run")?,
        "method": {
            "verify": "batch-mean",
            "batch": BATCH, "batches": BATCHES, "warmup_batches": WARMUP_BATCHES,
            "note": "p50/p99 are percentiles of per-batch mean ns per call (a timer tick is longer than one call); inputs and outputs pass through black_box",
        },
        "load_before": load_before,
        "verify": classes,
        "solve_rate": rate,
        "load_after": env::load_sample()?,
    });
    print_line(&serde_json::to_string_pretty(&doc)?)
}
