//! Godot 4 extension of `nso-pow`: a BLAKE3 solver on a worker thread.
//!
//! The class [`PowSolver`](node) is a `Node`: `solve(challenge)` starts one
//! worker thread, `_process` reports progress and exactly one terminal signal
//! on the main thread, `cancel()` stops the worker within one batch. The
//! worker logic is plain Rust in `worker`; it touches no Godot object.
//!
//! This crate links `pow-core` without its verifier: a client build carries no
//! MAC code and no key ring.
//!
//! The crate root is the one place unsafe code appears: gdext declares the
//! `ExtensionLibrary` entry impl unsafe, and its macros generate code that
//! needs the `unsafe_code` lint allowed here.

#![allow(unsafe_code)]

mod node;
mod worker;

use godot::prelude::*;

struct PowExtension;

// SAFETY: gdext requires this entry-point impl to be declared unsafe; it only registers the classes below.
#[gdextension]
unsafe impl ExtensionLibrary for PowExtension {}
