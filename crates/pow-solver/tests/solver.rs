//! Solver behaviour: every solution verifies, `split` is exact, progress is the
//! documented fraction, memory is bounded.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::num::NonZeroUsize;

use nso_pow::{
    Bind, Challenge, Difficulty, IssueRequest, Key, KeyId, KeyRing, Puzzle, Salt, TtlSecs,
    UnixSecs, issue, verify,
};
use pow_solver::{MemLimit, Solver, SolverError, Step};
use proptest::prelude::*;

const NOW: u64 = 1_700_000_000;

fn ring() -> KeyRing {
    let mut ring = KeyRing::new();
    ring.insert(KeyId::new(1), Key::new([9; 32])).unwrap();
    ring
}

fn challenge(bits: u8, salt: u8) -> Challenge {
    issue(
        &ring(),
        &IssueRequest {
            key_id: KeyId::new(1),
            puzzle: Puzzle::Blake3 {
                bits: Difficulty::new(bits),
            },
            bind: Bind::new([4; 16]),
            ttl: TtlSecs::new(60),
            salt: Salt::new([salt; 8]),
        },
        UnixSecs::new(NOW),
    )
    .unwrap()
}

fn limit() -> MemLimit {
    MemLimit::new(Solver::required_memory())
}

fn nz(n: usize) -> NonZeroUsize {
    NonZeroUsize::new(n).unwrap()
}

fn solve(mut solver: Solver) -> Option<nso_pow::Solution> {
    loop {
        match solver.step(10_000) {
            Step::Pending { .. } => {}
            Step::Solved(s) => return Some(s),
            Step::Exhausted => return None,
        }
    }
}

#[test]
fn every_solution_passes_verify() {
    let keys = ring();
    for bits in 0..=14u8 {
        for salt in 0..4u8 {
            let ch = challenge(bits, salt);
            let solution = solve(Solver::new(&ch, limit()).unwrap()).unwrap();
            let verified = verify(
                &keys,
                ch.as_bytes(),
                &solution.to_bytes(),
                &Bind::new([4; 16]),
                UnixSecs::new(NOW + 1),
            );
            assert!(verified.is_ok(), "bits {bits} salt {salt}: {verified:?}");
        }
    }
}

#[test]
fn solved_and_exhausted_are_sticky_and_step_zero_does_no_work() {
    let ch = challenge(6, 1);
    let mut s = Solver::new(&ch, limit()).unwrap();
    assert_eq!(s.step(0), Step::Pending { permille: 0 });
    assert_eq!(s.tried(), 0);
    let Step::Solved(first) = s.step(1_000_000) else {
        panic!("no solution")
    };
    assert_eq!(s.step(5), Step::Solved(first));
    assert_eq!(s.step(0), Step::Solved(first));
    assert_eq!(s.remaining(), None);

    let mut none = Solver::with_range(&challenge(255, 0), limit(), 10..=12).unwrap();
    assert_eq!(none.step(2), Step::Pending { permille: 0 });
    assert_eq!(none.step(100), Step::Exhausted);
    assert_eq!(none.step(1), Step::Exhausted);
    assert_eq!(none.tried(), 3);
}

#[test]
fn empty_range_starts_exhausted() {
    let (first, last) = (5u64, 4u64);
    let mut s = Solver::with_range(&challenge(0, 0), limit(), first..=last).unwrap();
    assert_eq!(s.remaining(), None);
    assert_eq!(s.step(10), Step::Exhausted);
}

#[test]
fn memory_limit_is_enforced() {
    let ch = challenge(4, 0);
    let required = Solver::required_memory();
    assert!(required > 0);
    assert_eq!(
        Solver::new(&ch, MemLimit::new(required - 1)).unwrap_err(),
        SolverError::MemLimit {
            required,
            limit: required - 1
        }
    );
    assert!(Solver::new(&ch, MemLimit::new(required)).is_ok());
}

#[test]
fn permille_is_progress_against_expected_work() {
    // Find a challenge whose first 512 nonces hold no hit at 10 bits, so the
    // solver is still pending after exactly half of the expected work (2^10).
    let ch = (0..=255u8)
        .map(|salt| challenge(10, salt))
        .find(|ch| (0..512).all(|n| !ch.is_solved_by(nso_pow::Nonce::new(n))))
        .unwrap();
    let mut s = Solver::new(&ch, limit()).unwrap();
    assert_eq!(s.step(512), Step::Pending { permille: 500 });
    assert_eq!(s.tried(), 512);
}

fn assert_exact_cover(parts: &[Solver], whole: std::ops::RangeInclusive<u64>) {
    let mut cursor = u128::from(*whole.start());
    for part in parts {
        if let Some(range) = part.remaining() {
            assert_eq!(u128::from(*range.start()), cursor, "gap or overlap");
            cursor = u128::from(*range.end()) + 1;
        }
    }
    assert_eq!(
        cursor,
        u128::from(*whole.end()) + 1,
        "does not cover the range"
    );
}

#[test]
fn split_covers_the_full_space_exactly() {
    let ch = challenge(20, 0);
    for n in [1usize, 2, 3, 7, 10, 64] {
        let parts = Solver::new(&ch, limit()).unwrap().split(nz(n));
        assert_eq!(parts.len(), n);
        assert_exact_cover(&parts, 0..=u64::MAX);
        let sizes: Vec<u128> = parts
            .iter()
            .map(|p| {
                let r = p.remaining().unwrap();
                u128::from(*r.end() - *r.start()) + 1
            })
            .collect();
        assert!(sizes.iter().max().unwrap() - sizes.iter().min().unwrap() <= 1);
        assert!(parts.iter().all(|p| p.tried() == 0));
    }
}

#[test]
fn split_with_more_parts_than_nonces_leaves_surplus_exhausted() {
    let ch = challenge(30, 0);
    let parts = Solver::with_range(&ch, limit(), 5..=7)
        .unwrap()
        .split(nz(10));
    assert_eq!(parts.len(), 10);
    assert_eq!(parts.iter().filter(|p| p.remaining().is_some()).count(), 3);
    assert_exact_cover(&parts, 5..=7);
}

#[test]
fn split_of_an_advanced_solver_covers_what_is_left() {
    let ch = challenge(40, 0);
    let mut s = Solver::new(&ch, limit()).unwrap();
    let _ = s.step(1_000);
    assert_eq!(*s.remaining().unwrap().start(), 1_000);
    let parts = s.split(nz(5));
    assert_exact_cover(&parts, 1_000..=u64::MAX);
}

#[test]
fn split_of_a_solved_solver_does_not_duplicate_the_solution() {
    let ch = challenge(4, 3);
    let mut s = Solver::new(&ch, limit()).unwrap();
    let Step::Solved(sol) = s.step(1_000_000) else {
        panic!("no solution")
    };
    let mut parts = s.split(nz(4));
    assert_eq!(parts.len(), 4);
    assert_eq!(parts[0].step(1), Step::Solved(sol));
    for part in &mut parts[1..] {
        assert_eq!(part.step(1), Step::Exhausted);
    }
}

#[test]
fn parts_together_find_what_one_sequential_search_finds() {
    for salt in 0..8u8 {
        let ch = challenge(8, salt);
        let range = 0..=4095u64;
        let sequential = solve(Solver::with_range(&ch, limit(), range.clone()).unwrap());
        for n in [2usize, 3, 5] {
            let parts = Solver::with_range(&ch, limit(), range.clone())
                .unwrap()
                .split(nz(n));
            // Parts are consecutive, so the first part with a hit holds the global first hit.
            let first_hit = parts.into_iter().find_map(solve);
            assert_eq!(first_hit, sequential, "salt {salt} n {n}");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 500, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn split_is_always_an_exact_cover(
        first in prop_oneof![Just(0u64), any::<u64>(), Just(u64::MAX - 5)],
        len in prop_oneof![0u64..20, any::<u64>()],
        n in 1usize..40,
    ) {
        let last = first.saturating_add(len);
        let ch = challenge(30, 0);
        let parts = Solver::with_range(&ch, limit(), first..=last).unwrap().split(nz(n));
        prop_assert_eq!(parts.len(), n);
        assert_exact_cover(&parts, first..=last);
    }
}

#[derive(Clone, Debug)]
enum Op {
    Step(u64),
    Split(usize),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (0u64..600).prop_map(Op::Step),
        (1usize..5).prop_map(Op::Split),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, failure_persistence: None, ..ProptestConfig::default() })]

    /// Random sequences of `step` and `split`: `tried` never decreases and the
    /// remaining range only shrinks, `Solved` and `Exhausted` stay put, and
    /// every solution found verifies.
    #[test]
    fn step_and_split_sequences_keep_their_invariants(
        bits in 0u8..=9,
        salt in any::<u8>(),
        ops in proptest::collection::vec(op(), 1..12),
    ) {
        let keys = ring();
        let ch = challenge(bits, salt);
        let mut solvers = vec![Solver::with_range(&ch, limit(), 0..=3_000).unwrap()];
        for op in ops {
            match op {
                Op::Step(budget) => {
                    for s in &mut solvers {
                        let tried_before = s.tried();
                        let remaining_before = s.remaining();
                        let result = s.step(budget);
                        prop_assert!(s.tried() >= tried_before);
                        prop_assert!(s.tried() - tried_before <= budget);
                        if let (Some(before), Some(after)) = (remaining_before, s.remaining()) {
                            prop_assert!(after.start() >= before.start() && after.end() == before.end());
                        }
                        match result {
                            Step::Solved(sol) => {
                                prop_assert!(s.remaining().is_none());
                                prop_assert_eq!(s.step(7), Step::Solved(sol));
                                prop_assert!(verify(
                                    &keys,
                                    ch.as_bytes(),
                                    &sol.to_bytes(),
                                    &Bind::new([4; 16]),
                                    UnixSecs::new(NOW + 1)
                                )
                                .is_ok());
                            }
                            Step::Exhausted => {
                                prop_assert!(s.remaining().is_none());
                                prop_assert_eq!(s.step(7), Step::Exhausted);
                            }
                            Step::Pending { permille } => prop_assert!(permille <= 999),
                        }
                    }
                }
                Op::Split(parts) => {
                    if solvers.len() < 12 {
                        let first = solvers.remove(0);
                        let mut split = first.split(nz(parts));
                        split.append(&mut solvers);
                        solvers = split;
                    }
                }
            }
        }
    }
}
