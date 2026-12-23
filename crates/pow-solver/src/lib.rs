//! Resumable BLAKE3 solver for the `pow-v1` puzzle.
//!
//! A [`Solver`] owns a 58-byte puzzle input and a nonce range, takes all its
//! memory in [`Solver::new`], and does bounded work per [`Solver::step`]. It
//! starts no thread and reads no clock, so the caller decides where and when to
//! run it (a Web Worker, a Godot background thread) and can stop between steps.
//! [`Solver::split`] hands out disjoint nonce ranges for that.
//!
//! This crate links `pow-core` without its `verifier` feature: a solver build
//! carries no key ring and no MAC code.

#![forbid(unsafe_code)]

mod solver;

pub use solver::{MemLimit, Solver, SolverError, Step};
