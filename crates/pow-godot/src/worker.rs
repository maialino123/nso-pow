//! The worker: one thread that runs a solver in time-sized batches, checks a
//! cancel flag before every batch and reports through atomics only. Plain Rust:
//! no Godot type appears here, so it is tested without an engine.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use nso_pow::{Challenge, Nonce, Solution};
use pow_solver::{MemLimit, Solver, Step};
use thiserror::Error;

const RUNNING: u8 = 0;
const SOLVED: u8 = 1;
const EXHAUSTED: u8 = 2;
const CANCELLED: u8 = 3;

/// Nonces in the first batch.
const FIRST_BUDGET: u64 = 1 << 12;
/// Smallest and largest batch.
const MIN_BUDGET: u64 = 1 << 8;
const MAX_BUDGET: u64 = 1 << 18;
/// The batch length the worker aims for, so a cancel (or a join on drop) waits
/// about this long, not a frame.
const TARGET_BATCH: Duration = Duration::from_millis(1);

/// The next batch size: doubled when the last batch was well under the target,
/// halved when it was well over, clamped.
pub(crate) fn next_budget(budget: u64, elapsed: Duration) -> u64 {
    if elapsed < TARGET_BATCH / 2 {
        budget.saturating_mul(2).min(MAX_BUDGET)
    } else if elapsed > TARGET_BATCH * 2 {
        (budget / 2).max(MIN_BUDGET)
    } else {
        budget
    }
}

/// What a worker does per batch; the real one is a `Solver`.
pub(crate) trait Stepper: Send + 'static {
    fn step(&mut self, budget: u64) -> Step;
}

impl Stepper for Solver {
    fn step(&mut self, budget: u64) -> Step {
        Solver::step(self, budget)
    }
}

/// State shared with the worker thread: atomics only.
pub(crate) struct Shared {
    cancel: AtomicBool,
    permille: AtomicU16,
    state: AtomicU8,
    /// Written before `state` (`Release`), read after an `Acquire` load of it.
    nonce: AtomicU64,
}

impl Shared {
    fn new() -> Self {
        Self {
            cancel: AtomicBool::new(false),
            permille: AtomicU16::new(0),
            state: AtomicU8::new(RUNNING),
            nonce: AtomicU64::new(0),
        }
    }

    pub(crate) fn request_cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }
}

/// The worker loop: before every batch it checks the cancel flag; it ends in
/// exactly one terminal state.
pub(crate) fn drive<S: Stepper>(stepper: &mut S, shared: &Shared) {
    let mut budget = FIRST_BUDGET;
    loop {
        if shared.cancel.load(Ordering::Acquire) {
            shared.state.store(CANCELLED, Ordering::Release);
            return;
        }
        let started = Instant::now();
        let step = stepper.step(budget);
        budget = next_budget(budget, started.elapsed());
        match step {
            Step::Pending { permille } => shared.permille.store(permille, Ordering::Relaxed),
            Step::Solved(solution) => {
                shared
                    .nonce
                    .store(solution.nonce().get(), Ordering::Relaxed);
                shared.state.store(SOLVED, Ordering::Release);
                return;
            }
            Step::Exhausted => {
                shared.state.store(EXHAUSTED, Ordering::Release);
                return;
            }
        }
    }
}

/// What a worker is doing, as seen by the main thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Poll {
    /// Still searching; progress in thousandths of the expected work.
    Running { permille: u16 },
    /// A nonce meets the target.
    Solved(Solution),
    /// The whole nonce space was tried without a hit.
    Exhausted,
    /// The cancel flag was observed.
    Cancelled,
    /// The thread ended without storing a terminal state (it panicked).
    Died,
}

/// The worker thread could not be started.
#[derive(Debug, Error)]
pub(crate) enum StartError {
    #[error("could not allocate the solver: {0}")]
    Solver(#[from] pow_solver::SolverError),
    #[error("could not spawn the worker thread: {0}")]
    Spawn(#[from] std::io::Error),
}

/// One solve on one thread. Dropping it cancels and joins the thread.
pub(crate) struct Worker {
    shared: Arc<Shared>,
    handle: Option<JoinHandle<()>>,
}

impl Worker {
    /// Starts a solve of `challenge` over the whole nonce space.
    pub(crate) fn start(challenge: &Challenge) -> Result<Self, StartError> {
        let solver = Solver::new(challenge, MemLimit::new(Solver::required_memory()))?;
        Ok(Self::spawn(solver)?)
    }

    /// Spawns a worker thread that drives `stepper`.
    pub(crate) fn spawn<S: Stepper>(mut stepper: S) -> std::io::Result<Self> {
        let shared = Arc::new(Shared::new());
        let thread_shared = Arc::clone(&shared);
        let handle = std::thread::Builder::new()
            .name("pow-solver".to_string())
            .spawn(move || drive(&mut stepper, &thread_shared))?;
        Ok(Self {
            shared,
            handle: Some(handle),
        })
    }

    /// Asks the worker to stop; it does so before its next batch.
    pub(crate) fn cancel(&self) {
        self.shared.request_cancel();
    }

    /// Reads the worker's state. A finished thread is joined first, so the
    /// state is read after the join, never from a possibly stale view.
    pub(crate) fn poll(&mut self) -> Poll {
        if self.handle.as_ref().is_some_and(JoinHandle::is_finished) {
            self.join();
        }
        match self.shared.state.load(Ordering::Acquire) {
            SOLVED => {
                self.join();
                let nonce = self.shared.nonce.load(Ordering::Relaxed);
                Poll::Solved(Solution::new(Nonce::new(nonce)))
            }
            EXHAUSTED => {
                self.join();
                Poll::Exhausted
            }
            CANCELLED => {
                self.join();
                Poll::Cancelled
            }
            _ if self.handle.is_none() => Poll::Died,
            _ => Poll::Running {
                permille: self.shared.permille.load(Ordering::Relaxed),
            },
        }
    }

    fn join(&mut self) {
        if let Some(handle) = self.handle.take() {
            // A panic payload carries nothing the caller can act on; the state
            // the thread left behind (still `RUNNING`) reports it as `Died`.
            let _ended_normally = handle.join().is_ok();
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.shared.request_cancel();
        self.join();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc;

    use super::*;

    fn challenge(bits: u8) -> Challenge {
        let mut bytes = [0u8; 50];
        bytes[0] = 1;
        bytes[1] = 1;
        bytes[3] = bits;
        Challenge::decode(&bytes).unwrap()
    }

    fn wait_for_end(worker: &mut Worker) -> Poll {
        loop {
            match worker.poll() {
                Poll::Running { .. } => std::thread::yield_now(),
                other => return other,
            }
        }
    }

    /// Runs `drive` on the test thread; calls the hook after each batch.
    struct Fake {
        shared: Arc<Shared>,
        calls: usize,
        cancel_during: usize,
        end_after: usize,
    }

    impl Stepper for Fake {
        fn step(&mut self, _budget: u64) -> Step {
            self.calls += 1;
            if self.calls == self.cancel_during {
                self.shared.request_cancel();
            }
            if self.calls >= self.end_after {
                Step::Exhausted
            } else {
                Step::Pending { permille: 7 }
            }
        }
    }

    #[test]
    fn a_real_solve_ends_with_a_nonce_that_meets_the_target() {
        let ch = challenge(10);
        let mut worker = Worker::start(&ch).unwrap();
        let Poll::Solved(solution) = wait_for_end(&mut worker) else {
            panic!("expected a solution");
        };
        assert!(ch.is_solved_by(solution.nonce()));
    }

    #[test]
    fn cancel_set_during_a_batch_stops_before_the_next_batch() {
        let shared = Arc::new(Shared::new());
        let mut fake = Fake {
            shared: Arc::clone(&shared),
            calls: 0,
            cancel_during: 5,
            end_after: 10_000,
        };
        drive(&mut fake, &shared);
        assert_eq!(shared.state.load(Ordering::Acquire), CANCELLED);
        assert_eq!(fake.calls, 5, "the worker ran a batch after the cancel");
    }

    /// Reports a rising permille and checks, before each batch, that the value
    /// the worker stored for the previous batch is what it reported.
    struct Ramp {
        shared: Arc<Shared>,
        calls: u16,
    }

    impl Stepper for Ramp {
        fn step(&mut self, _budget: u64) -> Step {
            assert_eq!(
                self.shared.permille.load(Ordering::Relaxed),
                self.calls * 10,
                "progress was not stored after the previous batch"
            );
            self.calls += 1;
            if self.calls > 5 {
                Step::Exhausted
            } else {
                Step::Pending {
                    permille: self.calls * 10,
                }
            }
        }
    }

    #[test]
    fn progress_is_stored_after_every_batch_and_the_end_is_sticky() {
        let shared = Arc::new(Shared::new());
        let mut ramp = Ramp {
            shared: Arc::clone(&shared),
            calls: 0,
        };
        drive(&mut ramp, &shared);
        assert_eq!(shared.permille.load(Ordering::Relaxed), 50);
        assert_eq!(shared.state.load(Ordering::Acquire), EXHAUSTED);
        let mut worker = Worker::spawn(Fake {
            shared: Arc::new(Shared::new()),
            calls: 0,
            cancel_during: usize::MAX,
            end_after: 3,
        })
        .unwrap();
        assert_eq!(wait_for_end(&mut worker), Poll::Exhausted);
        assert_eq!(worker.poll(), Poll::Exhausted, "a terminal state is sticky");
    }

    #[test]
    fn a_range_that_ends_is_exhausted_and_progress_is_stored() {
        let shared = Arc::new(Shared::new());
        let mut fake = Fake {
            shared: Arc::clone(&shared),
            calls: 0,
            cancel_during: usize::MAX,
            end_after: 3,
        };
        drive(&mut fake, &shared);
        assert_eq!(shared.state.load(Ordering::Acquire), EXHAUSTED);
        assert_eq!(shared.permille.load(Ordering::Relaxed), 7);
    }

    struct Slow {
        entered: mpsc::Sender<()>,
        live: Arc<AtomicUsize>,
    }

    impl Stepper for Slow {
        fn step(&mut self, _budget: u64) -> Step {
            self.entered.send(()).unwrap();
            // A long batch: a `Drop` that does not join returns while the
            // thread is still inside it.
            std::thread::sleep(Duration::from_millis(200));
            Step::Pending { permille: 0 }
        }
    }

    impl Drop for Slow {
        fn drop(&mut self) {
            self.live.fetch_sub(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn dropping_a_worker_joins_its_thread() {
        let live = Arc::new(AtomicUsize::new(1));
        let (entered, started) = mpsc::channel();
        let worker = Worker::spawn(Slow {
            entered,
            live: Arc::clone(&live),
        })
        .unwrap();
        started.recv().unwrap();
        drop(worker);
        assert_eq!(
            live.load(Ordering::SeqCst),
            0,
            "a thread outlived its worker"
        );
    }

    #[test]
    fn a_thread_that_dies_is_reported_dead() {
        struct Dies;
        impl Stepper for Dies {
            fn step(&mut self, _budget: u64) -> Step {
                panic!("worker panic under test");
            }
        }
        let mut worker = Worker::spawn(Dies).unwrap();
        assert_eq!(wait_for_end(&mut worker), Poll::Died);
    }

    #[test]
    fn a_cancel_requested_before_the_first_batch_runs_no_batch() {
        let shared = Arc::new(Shared::new());
        shared.request_cancel();
        let mut fake = Fake {
            shared: Arc::clone(&shared),
            calls: 0,
            cancel_during: usize::MAX,
            end_after: 10_000,
        };
        drive(&mut fake, &shared);
        assert_eq!(shared.state.load(Ordering::Acquire), CANCELLED);
        assert_eq!(fake.calls, 0);
    }

    #[test]
    fn batch_size_follows_the_measured_time() {
        let fast = Duration::from_micros(10);
        let slow = Duration::from_millis(5);
        let on_target = Duration::from_millis(1);
        assert_eq!(next_budget(1 << 12, fast), 1 << 13);
        assert_eq!(next_budget(1 << 12, slow), 1 << 11);
        assert_eq!(next_budget(1 << 12, on_target), 1 << 12);
        assert_eq!(next_budget(MAX_BUDGET, fast), MAX_BUDGET);
        assert_eq!(next_budget(MIN_BUDGET, slow), MIN_BUDGET);
    }
}
