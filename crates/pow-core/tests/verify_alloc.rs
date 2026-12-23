//! `verify` allocates nothing: a counting allocator sees zero allocations
//! across many calls covering the accept path and every reject.

#![allow(
    unsafe_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    missing_docs
)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;

use nso_pow::{
    Bind, Challenge, Difficulty, IssueRequest, Key, KeyId, KeyRing, Nonce, Puzzle, Reject, Salt,
    Solution, TtlSecs, UnixSecs, issue, verify,
};

thread_local! {
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

fn bump() {
    // `try_with` so a thread tearing down its locals never allocates or panics.
    let _ = ALLOCS.try_with(|c| c.set(c.get() + 1));
}

// SAFETY: every method forwards to `System` unchanged; only a thread-local
// counter is touched, and it never allocates.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        bump();
        // SAFETY: same layout contract as the caller's, forwarded unchanged.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` and `layout` come from a matching `alloc` call.
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        bump();
        // SAFETY: same layout contract as the caller's, forwarded unchanged.
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        bump();
        // SAFETY: `ptr`, `layout` and `new_size` are the caller's, forwarded unchanged.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn count() -> usize {
    ALLOCS.with(Cell::get)
}

const NOW: u64 = 1_700_000_000;

/// Challenge bytes, solution bytes, binding, time and the expected outcome.
type Case<'a> = (&'a [u8], &'a [u8], &'a Bind, UnixSecs, Result<(), Reject>);

fn solve(ch: &Challenge) -> Nonce {
    (0u64..1_000_000)
        .map(Nonce::new)
        .find(|n| ch.is_solved_by(*n))
        .unwrap()
}

#[test]
fn verify_makes_zero_allocations_on_every_path() {
    let mut keys = KeyRing::new();
    keys.insert(KeyId::new(1), Key::new([1; 32])).unwrap();
    let bind = Bind::new([7; 16]);
    let request = IssueRequest {
        key_id: KeyId::new(1),
        puzzle: Puzzle::Blake3 {
            bits: Difficulty::new(8),
        },
        bind,
        ttl: TtlSecs::new(60),
        salt: Salt::new([3; 8]),
    };
    let ch = issue(&keys, &request, UnixSecs::new(NOW)).unwrap();
    let good = ch.as_bytes().to_vec();
    let solution = Solution::new(solve(&ch)).to_bytes().to_vec();
    let bad_nonce = Solution::new(
        (0u64..1_000_000)
            .map(Nonce::new)
            .find(|n| !ch.is_solved_by(*n))
            .unwrap(),
    )
    .to_bytes()
    .to_vec();
    let mut bad_mac = good.clone();
    bad_mac[40] ^= 1;
    let mut unknown_key = good.clone();
    unknown_key[9] = 200;
    let mut ver2 = good.clone();
    ver2[0] = 2;
    let other_bind = Bind::new([8; 16]);
    let empty = KeyRing::new();

    // (challenge, solution, bind, now, expected)
    let now = UnixSecs::new(NOW + 5);
    let cases: Vec<Case<'_>> = vec![
        (&good, &solution, &bind, now, Ok(())),
        (&good[..2], &solution, &bind, now, Err(Reject::Malformed)),
        (&good[..49], &solution, &bind, now, Err(Reject::Malformed)),
        (&good, &solution[..7], &bind, now, Err(Reject::Malformed)),
        (
            &ver2,
            &solution,
            &bind,
            now,
            Err(Reject::UnsupportedVersion),
        ),
        (&unknown_key, &solution, &bind, now, Err(Reject::UnknownKey)),
        (&bad_mac, &solution, &bind, now, Err(Reject::BadMac)),
        (
            &good,
            &solution,
            &bind,
            UnixSecs::new(NOW + 61),
            Err(Reject::Expired),
        ),
        (
            &good,
            &solution,
            &other_bind,
            now,
            Err(Reject::BindMismatch),
        ),
        (&good, &bad_nonce, &bind, now, Err(Reject::BelowTarget)),
    ];

    let before = count();
    for _ in 0..2_000 {
        for (c, s, b, t, want) in &cases {
            let got = verify(
                black_box(&keys),
                black_box(c),
                black_box(s),
                black_box(b),
                *t,
            );
            assert_eq!(black_box(got).map(|_| ()), *want);
        }
        let got = verify(
            black_box(&empty),
            black_box(&good),
            black_box(&solution),
            &bind,
            now,
        );
        assert_eq!(black_box(got).map(|_| ()), Err(Reject::UnknownKey));
    }
    let allocations = count() - before;
    assert_eq!(allocations, 0, "verify allocated {allocations} times");
}
