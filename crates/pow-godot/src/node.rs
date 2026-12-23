//! The gdext class: argument checks, type conversion and signals. All solving
//! logic is in `worker`; no Godot object is ever touched off the main thread.
// gdext `#[func]` rejects reference parameters while pedantic clippy rejects
// by-value parameters that are not consumed; this module is where that clashes.
#![allow(clippy::needless_pass_by_value)]

use godot::classes::node::ProcessMode;
use godot::classes::{INode, Node};
use godot::prelude::*;
use nso_pow::{Challenge, TIER_TABLE};

use crate::worker::{Poll, Worker};

/// Where a solve is. `Delivering` lasts from the moment the worker ended until
/// the deferred release runs, so a handler of the terminal signal sees the node
/// idle and no stale signal can follow a new solve.
#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Running(Worker),
    Delivering,
}

/// The class holds at most one worker: a live solve refuses a second `solve`.
///
/// Signals are queued for the engine to emit after the Rust call returns. A
/// handler may call `solve`, `cancel` and `queue_free` on the node (Godot itself
/// refuses `free()` while an object emits a signal, for every class). Freeing a
/// node that is mid-solve joins its worker, up to one batch (about 1 ms) each;
/// a scene holding many solvers should `cancel()` them before freeing them.
#[derive(GodotClass)]
#[class(init, base = Node)]
struct PowSolver {
    base: Base<Node>,
    phase: Phase,
    last_permille: Option<u16>,
}

#[godot_api]
impl PowSolver {
    /// `solve` refused: a solve is already live.
    #[constant]
    const FAIL_BUSY: i64 = 101;
    /// `solve` refused: the challenge does not decode; `reject_code` says why.
    #[constant]
    const FAIL_BAD_CHALLENGE: i64 = 102;
    /// Terminal: the whole nonce space was tried without a hit.
    #[constant]
    const FAIL_EXHAUSTED: i64 = 103;
    /// The worker thread could not start, or ended without a result.
    #[constant]
    const FAIL_THREAD: i64 = 104;
    /// `solve` refused: the node is not inside the scene tree, so `_process`
    /// would never deliver a result.
    #[constant]
    const FAIL_NOT_IN_TREE: i64 = 105;

    /// Emitted at most once per frame while a solve runs and its progress changed.
    #[signal]
    fn progress(permille: i64);

    /// Terminal: the 8-byte solution.
    #[signal]
    fn solved(solution: PackedByteArray);

    /// Terminal: the solve was cancelled.
    #[signal]
    fn cancelled();

    /// A refusal or a failed solve; `reject_code` is the `Reject` discriminant
    /// (1 `Malformed`, 2 `UnsupportedVersion`) when `reason` is
    /// `FAIL_BAD_CHALLENGE`, else 0.
    #[signal]
    fn failed(reason: i64, reject_code: i64);

    /// Starts a solve of a 50-byte challenge on a worker thread.
    #[func]
    fn solve(&mut self, challenge: PackedByteArray) {
        if !matches!(self.phase, Phase::Idle) {
            self.refuse(Self::FAIL_BUSY, 0);
        } else if !self.base().is_inside_tree() {
            self.refuse(Self::FAIL_NOT_IN_TREE, 0);
        } else {
            match Challenge::decode(challenge.as_slice()) {
                Err(reject) => self.refuse(Self::FAIL_BAD_CHALLENGE, i64::from(reject.code())),
                Ok(challenge) => match Worker::start(&challenge) {
                    Ok(worker) => {
                        self.phase = Phase::Running(worker);
                        self.last_permille = None;
                    }
                    Err(_) => self.refuse(Self::FAIL_THREAD, 0),
                },
            }
        }
    }

    /// Asks the worker to stop; `cancelled` follows. Does nothing when idle.
    #[func]
    fn cancel(&mut self) {
        if let Phase::Running(worker) = &self.phase {
            worker.cancel();
        }
    }

    /// True from a successful `solve` until the terminal signal is delivered.
    #[func]
    fn is_solving(&self) -> bool {
        !matches!(self.phase, Phase::Idle)
    }

    /// Ends the delivery of a terminal signal; queued behind it, never called
    /// from a script.
    #[func]
    fn _release(&mut self) {
        if matches!(self.phase, Phase::Delivering) {
            self.phase = Phase::Idle;
        }
    }

    /// The tier table: `tier1_base_bits`, `tier1_max_bits`, `tier2_bits`,
    /// `ladder_span` and `origin`.
    #[func]
    fn tier_table() -> VarDictionary {
        let mut table = VarDictionary::new();
        table.set("tier1_base_bits", i64::from(TIER_TABLE.tier1_base.get()));
        table.set("tier1_max_bits", i64::from(TIER_TABLE.tier1_max.get()));
        table.set("tier2_bits", i64::from(TIER_TABLE.tier2.get()));
        table.set("ladder_span", i64::from(TIER_TABLE.ladder_span));
        table.set("origin", TIER_TABLE.origin);
        table
    }

    fn refuse(&mut self, reason: i64, reject_code: i64) {
        self.emit("failed", &[reason.to_variant(), reject_code.to_variant()]);
    }

    /// Queues the signal for the engine to emit after this call returns: a
    /// handler may then `free()` the node without freeing it under a running
    /// Rust method (which gdext cannot survive).
    fn emit(&mut self, signal: &str, args: &[Variant]) {
        let mut all = vec![StringName::from(signal).to_variant()];
        all.extend_from_slice(args);
        self.base_mut().call_deferred("emit_signal", &all);
    }

    /// Ends the solve: the worker is already joined; the node stays busy until
    /// the queued release, which runs right before the queued signal.
    fn deliver(&mut self, signal: &str, args: &[Variant]) {
        self.phase = Phase::Delivering;
        self.last_permille = None;
        self.base_mut().call_deferred("_release", &[]);
        self.emit(signal, args);
    }
}

#[godot_api]
impl INode for PowSolver {
    fn ready(&mut self) {
        // A paused tree must still deliver the result of a solve.
        self.base_mut().set_process_mode(ProcessMode::ALWAYS);
        self.base_mut().set_process(true);
    }

    fn exit_tree(&mut self) {
        self.cancel();
    }

    fn process(&mut self, _delta: f64) {
        let Phase::Running(worker) = &mut self.phase else {
            return;
        };
        match worker.poll() {
            Poll::Running { permille } => {
                if self.last_permille != Some(permille) {
                    self.last_permille = Some(permille);
                    self.emit("progress", &[i64::from(permille).to_variant()]);
                }
            }
            Poll::Solved(solution) => {
                let bytes = PackedByteArray::from(solution.to_bytes().as_slice());
                self.deliver("solved", &[bytes.to_variant()]);
            }
            Poll::Exhausted => self.deliver(
                "failed",
                &[Self::FAIL_EXHAUSTED.to_variant(), 0i64.to_variant()],
            ),
            Poll::Cancelled => self.deliver("cancelled", &[]),
            Poll::Died => self.deliver(
                "failed",
                &[Self::FAIL_THREAD.to_variant(), 0i64.to_variant()],
            ),
        }
    }
}
