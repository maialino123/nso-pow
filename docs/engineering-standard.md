# nso-pow engineering standard

`nso-pow` adopts the Rust engineering standard of `nso-edge-proxy` **by reference**, and adds the `POW-n` items below for what is specific to a pure puzzle library. Reviewers cite `STD-x.y` and `POW-n` with `file:line` evidence, in a table `id | pass/fail/n.a. | file:line | note` ending `Verdict: APPROVE` or `Verdict: REQUEST_CHANGES`.

The standard is `docs/rust-engineering-standard.md` on the `main` branch of `maialino123/nso-edge-proxy` (read-only; this repository never copies or edits it). The byte layouts and validity rules are the hub contract `pow-v1`.

## Edge standard items: adopted or not applicable

| Item | Decision |
|---|---|
| STD-1.1 | adopted: `verify` and `Solver::step` are the hot path; they allocate nothing. `verify_alloc` proves it for `verify`; `Solver::step` owns a fixed-size struct and contains no allocating call (by construction and review, not by a second counting-allocator target, so the unsafe allow-list stays at one file). |
| STD-1.2 | adopted: everything is borrowed or `Copy`; no `Arc`/`Rc`. |
| STD-1.3 | n/a: no futures. |
| STD-1.4 | n/a: no timers. |
| STD-1.5 | adopted: `now` is a parameter; no clock read anywhere in `pow-core` or `pow-solver`. |
| STD-1.6 | n/a: no gauges or metrics in the library (the `Reject` label is exposed for callers). |
| STD-1.7 | n/a: no queued frames. |
| STD-2.1 | n/a: no runtime; the library spawns nothing. |
| STD-2.2 | n/a: no shared per-connection state. |
| STD-2.3 | adopted: no atomics, no locks, no threads in the libraries (the only `thread_local!` is in the counting-allocator test). |
| STD-2.4 | n/a: no channels. |
| STD-3.1 | n/a: no async code. |
| STD-3.2 | n/a: no `select!` loops. |
| STD-3.3 | n/a: no partial writes. |
| STD-3.4 | n/a: no async loops. |
| STD-3.5 | n/a: no event loop; the only blocking call is `pow-bench` running `ak host status` outside any hot path. |
| STD-4.1 | n/a: no reservations. |
| STD-4.2 | adopted: no `Drop` impls. |
| STD-4.3 | n/a: no tasks or threads (`Solver::split` returns solvers; the caller owns threads). |
| STD-4.4 | n/a: no locks; the library does not choose `panic`. |
| STD-5.1 | adopted: `thiserror` enums (`Reject`, `IssueError`, `KeyRingError`, `SolverError`, and `BenchError` in `pow-bench`); no `String` errors, no `anyhow`. |
| STD-5.2 | n/a: no connections. `Reject` maps to exactly one metric label (`Reject::label`). |
| STD-5.3 | adopted: no `let _ =` on a `Result`; `#[must_use]` on decisions. |
| STD-6.1 | adopted: newtypes `Difficulty`, `Nonce`, `KeyId`, `UnixSecs`, `TtlSecs`, `Salt`, `Bind`, `MemLimit`; a point in time is `UnixSecs`, never a bare integer in an API; `#[repr(u8)] enum Reject`. |
| STD-6.2 | adopted: `Step`, `Reject`, `Puzzle`, `Door` are closed enums. |
| STD-6.3 | adopted: `issue` takes an `IssueRequest` context struct (the spec's six positional arguments exceed 5). |
| STD-6.4 | n/a: no linear handoff. |
| STD-7.1 | adapted: the crate roles are `pow-core` (pure codec / MAC / verify, no I/O), `pow-solver`, `pow-bench` (never a library dependency). |
| STD-7.2 | adopted: `pub(crate)` by default; `unreachable_pub` on. |
| STD-7.3 | adopted: test hooks only under `#[cfg(test)]` or `tests/`. |
| STD-7.4 | adopted: `scripts/loc-cap.sh`, 400 production lines per file, from the first commit. |
| STD-8.1 | adopted: `[workspace.lints]` is the only source; `lints.workspace = true` in every crate; in-code lint attributes are `#![forbid(unsafe_code)]` in crate roots, and crate-level `#![allow(...)]` only in test targets (`tests/*.rs`, `benches/*.rs`), which STD-8.1 permits ("`#[allow]` on `#[cfg(test)]` code, test targets"), plus the same in the `examples/gen-vectors.rs` tooling target, which is an `nso-pow` choice named here (it is test tooling, never shipped; its `Gen::reject` helper keeps six parameters against STD-6.3, the one named exception). The counting-allocator test additionally has `#![allow(unsafe_code)]` (STD-8.3/9.4). |
| STD-8.2 | adopted: `rust-toolchain.toml`, `rust-version`, `--locked` everywhere, `cargo deny check`. |
| STD-8.3 | adopted with one written exception (section "STD-8.3 exception"). |
| STD-9.1 | adopted for the one state machine, `Solver` (property tests: split ranges disjoint and covering; random `step` / `split` sequences keep `tried` non-decreasing, `remaining` shrinking, `Solved` / `Exhausted` sticky; every solved nonce verifies); `verify` is a pure function covered by `verify_props`. |
| STD-9.2 | adopted with one waived part (approved by the post-PR kongming review): fuzz targets `decode_challenge`, `decode_solution`, `verify_any`, committed corpora; `check.sh` compiles the fuzz crate (`cargo check --manifest-path fuzz/Cargo.toml`) so it cannot rot, and `scripts/fuzz.sh` runs them by hand. No scheduled run: the repository has no always-on runner and hosted minutes follow the cost hygiene of ADR 0011 (an owner call; a scheduled workflow is a one-file addition). Conditions: (1) `sh scripts/fuzz.sh` (60 s per target) with its `fuzz: OK` output in the PR body is required for any PR that touches `challenge.rs`, solution decoding, `verify.rs`, `mac.rs` or `bind.rs`, and before every release tag; (2) the waiver covers `pow-core` and `pow-solver` only, and a decoder of untrusted bytes added at a binding boundary gets its own fuzz target under the same rule; (3) it is revisited, and a scheduled run added, the first time an always-on runner exists or if fuzzing ever finds a bug by hand. |
| STD-9.3 | n/a: new code, nothing moved. |
| STD-9.4 | adopted: `tests/verify_alloc.rs`. |
| STD-9.5 | adopted: `now` injected, no sleeps; the proptest is bounded by case count. |
| STD-10.1 | adapted: edge-VPS numbers are the edge's to take (open item in `pow-v1`); here the evidence rule POW-5 applies and every number names the Mac it was measured on. |
| STD-10.2 | n/a: no perf change with an A/B knob exists yet; the bench gate (10 %) is the standing guard. |
| STD-10.3 | n/a: no frame pipeline. |
| STD-11.1 | adopted for `verify` and `step`. |
| STD-11.2 | n/a: no writes. |
| STD-11.3 | adopted: no `Arc<Mutex<_>>`. |
| STD-11.4 | n/a: no async. |
| STD-11.5 | adopted: no channels at all. |
| STD-11.6 | adopted: no `Result<(), ()>`. |
| STD-11.7 | adopted: no `#[allow(clippy::too_many_arguments)]`. |
| STD-11.8 | n/a: no poisoned-lock branches (no locks). |
| STD-11.9 | n/a: no sockets. |
| STD-11.10 | n/a: no runtime. |
| STD-11.11 | n/a: no async loops. |
| STD-11.12 | n/a: no `Bytes`. |
| STD-12.1 | adopted: the code review is a table `id / pass / file:line / note` ending `Verdict: APPROVE`. |

## PoW appendix

Numbered items the review table also checks. They live in `docs/engineering-standard.md` in the repository.

- **POW-1** `verify` is allocation-free and its worst case is bounded and documented: one keyed BLAKE3 of 34 bytes (one
  block) plus one unkeyed BLAKE3 of 58 bytes (one block) plus fixed-size constant-time compares; nothing scales with the
  input beyond the fixed 50 + 8 bytes, and the length checks run before any hashing. A counting-allocator test proves zero
  allocations.
- **POW-2** `pow-core` and `pow-solver` read no clock, no RNG, no environment, no file or socket, and spawn no thread. The
  caller passes `now`, `salt` and keys. `pow-bench` is the only crate that touches the host.
- **POW-3** `std` is kept (decided; `no_std` is not pursued).
- **POW-4** `vectors/pow-v1-vectors.json` is pinned by `vectors/pow-v1-vectors.json.sha256` (64 lowercase hex + newline).
  Every protocol or vector change bumps the pin; `scripts/check.sh` and `tests/vectors.rs` fail on drift. Vectors carry
  test keys only.
- **POW-5** Perf evidence rule: a number is quoted only with a committed bench, the named host (CPU, OS, toolchain, build
  profile, command) and a host-load sample (`ak host status` before and after). Measured and projected numbers are labelled
  apart. The verify regression gate fails at 10 % or more on ns/op against a baseline of the same named host.
- **POW-6** No `unsafe-*` feature of any dependency is ever enabled; `blake3` and every other crate use only the features
  declared in `Cargo.toml`. Dependency features are re-read with `cargo tree -e features --locked` at review.
- **POW-7** `nso-pow` defines its own toolchain pin and lint set because the edge has none to copy; MSRV = pinned toolchain.
- **POW-8** The verify order is exactly `pow-v1` section 7. An unknown or reserved `ver`, `alg` or `param_set` is
  `UnsupportedVersion`, never `Malformed`, and the first failing check wins.
- **POW-9** `Reject` discriminants are 1 to 7 in `pow-v1` order and never change (they cross the native, WASM and
  GDExtension boundaries as a `u8`); 0 is not a reject. The evidence mapping (`Reject::counts_as_evidence`) is exactly
  `pow-v1` section 8: `UnsupportedVersion`, `UnknownKey`, `Expired` are never evidence; `BindMismatch` is never evidence
  on HTTPS and may be at the game door; `Malformed`, `BadMac`, `BelowTarget` may be.
- **POW-10** Key bytes are never logged, formatted or returned: `Key` and `KeyRing` have redacted `Debug` and no getter.
- **POW-11** Role split: `pow-core` has a `verifier` feature that is **off by default** (key ring, MAC, `issue`, `verify`,
  binding constructors); the default build is the codec and the puzzle check only, which is what `pow-solver` links, so a
  solver build carries no key ring and no verifier, and a client that forgets a feature flag gets a compile error instead of
  silently linking the verifier. The edge and the web depend on `pow-core` with `features = ["verifier"]` and never link
  `pow-solver`. `pow-core`'s own tests, benches and examples turn `verifier` on through a dev-dependency on itself, so
  `cargo test -p pow-core` exercises it. Both configurations are checked, not claimed (see "Role split checks").
- **POW-12** No memory-hard puzzle: no Equihash code, dependency, parameter-set entry, fuzz target or vector exists.
- **POW-13** No unreviewed public API change after the first tag: from the first release the public surface changes only
  through a PR whose body says so; `cargo semver-checks` is adopted once two consumers pin different versions (edge reply
  section 2a).

## Toolchain

- Pin: `rust-toolchain.toml` `channel = "1.100.1"` with `rustfmt` and `clippy`, and `rust-version = "1.100.1"` in
  `[workspace.package]` (edition 2024). Reason: the edge's bench boxes run Rust 1.100.1 (edge controller, 2026-12-22) and the
  edge's L2p build must link `nso-pow`; a pin equal to that version can never exceed it, and it is the one compiler this host
  has verified every gate against (stable 1.100.1, `aarch64-apple-darwin`, `rustc 1.100.1 (20ddd0171 2026-11-25)`). No lower
  MSRV is claimed because none was built.
- Edge's current state (read-only, `main` @ `f946128`): no pin, no lints, no `deny.toml`, edition 2021, single package.
- MSRV for consumers (the edge's build links this crate): **Rust 1.100.1** (`rust-version = "1.100.1"`), recorded in the first tag's notes.
- Lints (`[workspace.lints]`): rust `unsafe_code = "deny"`, `unreachable_pub`, `missing_docs`, `rust_2018_idioms`,
  `unused_must_use`-class defaults; clippy `pedantic` (priority -1) plus `unwrap_used`, `expect_used`, `panic`,
  `todo`, `unimplemented`, `dbg_macro`, `print_stdout`, `print_stderr`, `undocumented_unsafe_blocks`
  at deny or warn; test targets (`tests/*.rs`, `benches/*.rs`, `examples/*.rs`) carry a crate-level
  `#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout, ...)]` as STD-8.1 permits for test
  targets, and `clippy.toml` allows the same inside `#[test]` functions and `#[cfg(test)]` modules. Clippy runs with
  `-D warnings` on all targets. The library crates use `writeln!` on a locked handle, never `println!` (`print_stdout` is
  denied). `unsafe_code` is `deny` in `[workspace.lints]` and `#![forbid(unsafe_code)]` is in every crate root (STD-8.3,
  edge reply 2a): a `forbid` in a root cannot be overridden by the one counting-allocator test target, which is a separate
  crate and so can carry `#![allow(unsafe_code)]` under the workspace `deny`. `[profile.dev.package.blake3]` and
  `[profile.test.package.blake3]` use `opt-level = 3` so the 10,000-case property run and `cargo mutants` stay fast.

## STD-8.3 exception

STD-8.3 requires `#![forbid(unsafe_code)]` in every crate root. `nso-pow` follows it in `pow-core`, `pow-solver` and
`pow-bench`, and no crate has an exception except the counting-allocator test target
(`crates/pow-core/tests/verify_alloc.rs`, `#![allow(unsafe_code)]`, STD-9.4). The binding crates `pow-wasm` and `pow-godot` come later.
The rule, enforced by `scripts/check.sh` from the first commit: the **only** unsafe code allowed in the repository outside the counting-allocator
test is (a) the single line `unsafe impl ExtensionLibrary for ...` in the root file `crates/pow-godot/src/lib.rs`, which
gdext requires, and (b) glue generated by wasm-bindgen in `pow-wasm`. `scripts/check.sh` runs a grep that fails on any `unsafe` item (`unsafe fn`, `unsafe impl`, `unsafe trait`, `unsafe {`,
`unsafe extern`) anywhere in `crates` or `fuzz/fuzz_targets` (sources, tests, benches, examples) outside the counting-allocator test and
`crates/pow-godot/src/lib.rs` (one `unsafe impl ExtensionLibrary` line); a second grep that allows the `unsafe_code` lint name only in
crate roots, the counting-allocator test and the binding crates; and a third that fails when a crate root lacks
`#![forbid(unsafe_code)]` (the `pow-godot` and `pow-wasm` roots excepted). Code that wasm-bindgen generates is macro output and
appears in no source file, so the item grep needs no `pow-wasm` exemption.
The grep itself is in `scripts/check.sh`.

## Role split checks

`cargo test --workspace` unifies features (the solver's tests and the vector generator enable `verifier`), so the
no-verifier configuration would never compile in the gate by accident. `scripts/check.sh` therefore also runs:
`cargo clippy -p pow-core --no-default-features --locked -- -D warnings`; `cargo build -p pow-solver --locked`; and
`cargo tree -p pow-solver -e normal,features --locked`, failing when its output contains `verifier` or `subtle`. The edge
side is `cargo tree -p pow-core -e normal,features --features verifier --locked` containing neither `pow-solver`.
