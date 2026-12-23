use core::num::NonZeroUsize;
use core::ops::RangeInclusive;

use nso_pow::{
    CHALLENGE_LEN, Challenge, Difficulty, Nonce, PUZZLE_INPUT_LEN, Solution, hash_input,
    meets_target,
};
use thiserror::Error;

/// Memory the caller allows the solver to take, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MemLimit(usize);

impl MemLimit {
    /// A limit of `bytes`.
    #[must_use]
    pub const fn new(bytes: usize) -> Self {
        Self(bytes)
    }

    /// The limit in bytes.
    #[must_use]
    pub const fn get(self) -> usize {
        self.0
    }
}

/// Why a solver could not be created.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum SolverError {
    /// The solver needs more memory than the limit allows.
    #[error("solver needs {required} bytes but the limit is {limit}")]
    MemLimit {
        /// Bytes the solver needs.
        required: usize,
        /// Bytes the caller allowed.
        limit: usize,
    },
}

/// The result of one [`Solver::step`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Step {
    /// Budget used up, range not finished. `permille` is progress against the
    /// expected work `2^bits`, 0 to 999; it stays at 999 when the search runs
    /// past the expected work without a hit.
    Pending {
        /// Progress in thousandths.
        permille: u16,
    },
    /// A nonce meets the target.
    Solved(Solution),
    /// The whole range was tried without a hit.
    Exhausted,
}

#[derive(Clone, Copy, Debug)]
enum State {
    Searching,
    Solved(Solution),
    Exhausted,
}

/// A resumable search over a nonce range. `Solved` and `Exhausted` are sticky.
#[derive(Clone, Debug)]
pub struct Solver {
    input: [u8; PUZZLE_INPUT_LEN],
    bits: Difficulty,
    next: u64,
    last: u64,
    tried: u64,
    state: State,
}

impl Solver {
    /// The memory a solver takes, in bytes (the struct itself; the search
    /// allocates nothing). A memory-hard algorithm would report its table here.
    #[must_use]
    pub const fn required_memory() -> usize {
        size_of::<Self>()
    }

    /// A solver over the whole nonce space, starting at 0.
    ///
    /// # Errors
    ///
    /// [`SolverError::MemLimit`] when `limit` is below [`required_memory`](Self::required_memory).
    pub fn new(challenge: &Challenge, limit: MemLimit) -> Result<Self, SolverError> {
        Self::with_range(challenge, limit, 0..=u64::MAX)
    }

    /// A solver over `range`; useful to start at a caller-chosen offset or to
    /// resume.
    ///
    /// # Errors
    ///
    /// [`SolverError::MemLimit`] as for [`new`](Self::new).
    pub fn with_range(
        challenge: &Challenge,
        limit: MemLimit,
        range: RangeInclusive<u64>,
    ) -> Result<Self, SolverError> {
        let required = Self::required_memory();
        if limit.get() < required {
            return Err(SolverError::MemLimit {
                required,
                limit: limit.get(),
            });
        }
        let mut input = [0u8; PUZZLE_INPUT_LEN];
        input[..CHALLENGE_LEN].copy_from_slice(challenge.as_bytes());
        let (first, last) = (*range.start(), *range.end());
        Ok(Self {
            input,
            bits: challenge.bits(),
            next: first,
            last,
            tried: 0,
            state: if first > last {
                State::Exhausted
            } else {
                State::Searching
            },
        })
    }

    /// Tries at most `budget` nonces; `step(0)` does no work. Once solved or
    /// exhausted the answer is sticky.
    pub fn step(&mut self, budget: u64) -> Step {
        match self.state {
            State::Solved(solution) => return Step::Solved(solution),
            State::Exhausted => return Step::Exhausted,
            State::Searching => {}
        }
        let mut budget_used = 0u64;
        while budget_used < budget {
            self.input[CHALLENGE_LEN..].copy_from_slice(&self.next.to_be_bytes());
            self.tried = self.tried.saturating_add(1);
            if meets_target(&hash_input(&self.input), self.bits) {
                let solution = Solution::new(Nonce::new(self.next));
                self.state = State::Solved(solution);
                return Step::Solved(solution);
            }
            if self.next == self.last {
                self.state = State::Exhausted;
                return Step::Exhausted;
            }
            self.next += 1;
            budget_used += 1;
        }
        Step::Pending {
            permille: self.permille(),
        }
    }

    /// How many nonces this solver has tried (parts of a split start at 0).
    #[must_use]
    pub const fn tried(&self) -> u64 {
        self.tried
    }

    /// The nonces still to try, or `None` once the solver is solved or exhausted.
    #[must_use]
    pub fn remaining(&self) -> Option<RangeInclusive<u64>> {
        match self.state {
            State::Searching => Some(self.next..=self.last),
            State::Solved(_) | State::Exhausted => None,
        }
    }

    /// Splits the remaining range into `parts` solvers over disjoint,
    /// consecutive sub-ranges that together cover it exactly. Parts beyond the
    /// number of remaining nonces start exhausted. A solved solver yields one
    /// solved part and `parts - 1` exhausted ones; an exhausted solver yields
    /// exhausted parts. Every part starts with `tried() == 0`.
    ///
    /// Each part holds the memory [`required_memory`](Self::required_memory)
    /// reports; the caller's limit applies per part.
    #[must_use]
    pub fn split(self, parts: NonZeroUsize) -> Vec<Self> {
        let mut base_part = self.clone();
        base_part.tried = 0;
        match self.state {
            State::Searching => {}
            State::Solved(_) => {
                let mut out = vec![base_part.clone(); parts.get()];
                for part in out.iter_mut().skip(1) {
                    part.state = State::Exhausted;
                }
                return out;
            }
            State::Exhausted => return vec![base_part; parts.get()],
        }
        let total = u128::from(self.last - self.next) + 1;
        let count = parts.get() as u128;
        let (base, extra) = (total / count, total % count);
        let mut cursor = self.next;
        let mut out = Vec::with_capacity(parts.get());
        for index in 0..count {
            let len = base + u128::from(index < extra);
            let mut part = base_part.clone();
            if len == 0 {
                part.state = State::Exhausted;
            } else {
                // `len` <= total <= 2^64, so `len - 1` fits u64.
                let end = cursor + u64::try_from(len - 1).unwrap_or(u64::MAX);
                part.next = cursor;
                part.last = end;
                cursor = end.wrapping_add(1);
            }
            out.push(part);
        }
        out
    }

    /// Progress as a fraction of the expected work `2^bits`, capped at 999.
    fn permille(&self) -> u16 {
        let expected = 1u128
            .checked_shl(u32::from(self.bits.get()))
            .unwrap_or(u128::MAX);
        let permille = u128::from(self.tried).saturating_mul(1000) / expected;
        u16::try_from(permille.min(999)).unwrap_or(999)
    }
}
