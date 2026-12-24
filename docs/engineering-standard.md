# nso-pow engineering standard

`nso-pow` adopts the Rust engineering standard of `nso-edge-proxy` **by reference**, and adds the `POW-n` items below for what is specific to a pure puzzle library. Reviewers cite `STD-x.y` and `POW-n` with `file:line` evidence, in a table `id | pass/fail/n.a. | file:line | note` ending `Verdict: APPROVE` or `Verdict: REQUEST_CHANGES`.

The standard is `docs/rust-engineering-standard.md` on the `main` branch of `maialino123/nso-edge-proxy` (read-only; this repository never copies or edits it). The byte layouts and validity rules are the hub contract `pow-v1`.

## Edge standard items: adopted or not applicable

| Item | Decision |
|---|---|
| STD-1.1 | adopted: `verify` and `Solver::step` are the hot path; they allocate nothing. `verify_alloc` proves it for `verify`; `Solver::step` owns a fixed-size struct and contains no allocating call (by construction and review, not by a second counting-allocator target, so the unsafe allow-list stays at one file). |
| STD-1.2 | adopted: everything is borrowed or `Copy`; no `Arc`/`Rc` in `pow-core`, `pow-solver` or `pow-wasm`. The one `Arc<Shared>` is `pow-godot`'s handle shared with its worker thread. |
| STD-1.3 | n/a: no futures. |
| STD-1.4 | n/a: no timers. |
| STD-1.5 | adopted: `now` is a parameter; no clock read anywhere in `pow-core` or `pow-solver`. |
| STD-1.6 | n/a: no gauges or metrics in the library (the `Reject` label is exposed for callers). |
| STD-1.7 | n/a: no queued frames. |
| STD-2.1 | n/a: no runtime; `pow-core`, `pow-solver` and `pow-wasm` spawn nothing (`pow-godot`'s one worker thread: STD-4.3). |
| STD-2.2 | n/a: no shared per-connection state. |
| STD-2.3 | adopted: no atomics, no locks, no threads in `pow-core`, `pow-solver` and `pow-wasm` (the only `thread_local!` is in the counting-allocator test). `pow-godot` is the one exception: its worker (`worker.rs`) uses atomics only, no lock (`check.sh` greps the other crates). |
| STD-2.4 | n/a: no channels. |
| STD-3.1 | n/a: no async code. |
| STD-3.2 | n/a: no `select!` loops. |
| STD-3.3 | n/a: no partial writes. |
| STD-3.4 | n/a: no async loops. |
| STD-3.5 | n/a: no event loop; the only blocking call is `pow-bench` running `ak host status` outside any hot path. |
| STD-4.1 | n/a: no reservations. |
| STD-4.2 | adopted: no `Drop` impls, except `Worker` in `pow-godot`, whose `Drop` cancels and joins its thread (unit-tested), and `Wiped` in `pow-core` (`keys.rs`), whose `Drop` zeroizes key bytes (unit-tested, POW-10). |
| STD-4.3 | adopted for the one thread: `pow-godot`'s worker is owned by the node, joined on terminal state and on `Drop`, at most one per node. The other crates spawn nothing (`Solver::split` returns solvers; the caller owns threads). |
| STD-4.4 | n/a: no locks; the library does not choose `panic`. |
| STD-5.1 | adopted: `thiserror` enums (`Reject`, `IssueError`, `KeyRingError`, `SolverError`, `StartError` in `pow-godot`, and `BenchError` in `pow-bench`); no `String` errors, no `anyhow`. |
| STD-5.2 | n/a: no connections. `Reject` maps to exactly one metric label (`Reject::label`). |
| STD-5.3 | adopted: no `let _ =` on a `Result`; `#[must_use]` on decisions. |
| STD-6.1 | adopted: newtypes `Difficulty`, `Nonce`, `KeyId`, `UnixSecs`, `TtlSecs`, `Salt`, `Bind`, `MemLimit`; a point in time is `UnixSecs`, never a bare integer in an API; `#[repr(u8)] enum Reject`. |
| STD-6.2 | adopted: `Step`, `Reject`, `Puzzle`, `Door` are closed enums. |
| STD-6.3 | adopted: `issue` takes an `IssueRequest` context struct (the spec's six positional arguments exceed 5). |
| STD-6.4 | n/a: no linear handoff. |
| STD-7.1 | adapted: the crate roles are `pow-core` (pure codec / MAC / verify, no I/O), `pow-solver`, `pow-wasm` (WebAssembly glue, both roles by contract), `pow-godot` (Godot extension: glue plus one worker module, solver only), `pow-bench` (never a library dependency). |
| STD-7.2 | adopted: `pub(crate)` by default; `unreachable_pub` on. |
| STD-7.3 | adopted: test hooks only under `#[cfg(test)]` or `tests/`. |
| STD-7.4 | adopted: `scripts/loc-cap.sh`, 400 production lines per file, from the first commit. |
| STD-8.1 | adopted: `[workspace.lints]` is the only source; `lints.workspace = true` in every crate; in-code lint attributes are `#![forbid(unsafe_code)]` in crate roots, `#![deny(clippy::indexing_slicing)]` in the `pow-core` crate root (it parses untrusted bytes; `clippy.toml` exempts `#[cfg(test)]` code; a `[lints]` override would copy the whole workspace table), and crate-level `#![allow(...)]` only in test targets (`tests/*.rs`, `benches/*.rs`), which STD-8.1 permits ("`#[allow]` on `#[cfg(test)]` code, test targets"), plus the same in the `examples/gen-vectors.rs` tooling target, which is an `nso-pow` choice named here (it is test tooling, never shipped; its `Gen::reject` helper keeps six parameters against STD-6.3, the one named exception). The counting-allocator test additionally has `#![allow(unsafe_code)]` (STD-8.3/9.4). |
| STD-8.2 | adopted: `rust-toolchain.toml`, `rust-version`, `--locked` everywhere, `cargo deny check`. |
| STD-8.3 | adopted with written exceptions (section "STD-8.3 exception"). |
| STD-9.1 | adopted for the one state machine, `Solver` (property tests: split ranges disjoint and covering; random `step` / `split` sequences keep `tried` non-decreasing, `remaining` shrinking, `Solved` / `Exhausted` sticky; every solved nonce verifies); `verify` is a pure function covered by `verify_props`. |
| STD-9.2 | adopted with one waived part (approved by the post-PR kongming review): fuzz targets `decode_challenge`, `decode_solution`, `verify_any`, committed corpora; `check.sh` compiles the fuzz crate (`cargo check --manifest-path fuzz/Cargo.toml`) so it cannot rot, and `scripts/fuzz.sh` runs them by hand. No scheduled run: the repository has no always-on runner and hosted minutes follow the cost hygiene of ADR 0011 (an owner call; a scheduled workflow is a one-file addition). Conditions: (1) `sh scripts/fuzz.sh` (60 s per target) with its `fuzz: OK` output in the PR body is required for any PR that touches `challenge.rs`, solution decoding, `verify.rs`, `mac.rs` or `bind.rs`, and before every release tag; (2) the waiver covers `pow-core` and `pow-solver` only, and a decoder of untrusted bytes added at a binding boundary gets its own fuzz target under the same rule; (3) it is revisited, and a scheduled run added, the first time an always-on runner exists or if fuzzing ever finds a bug by hand. |
| STD-9.3 | n/a: new code, nothing moved. |
| STD-9.4 | adopted: `tests/verify_alloc.rs`. |
| STD-9.5 | adopted: `now` injected, no sleeps; the proptest is bounded by case count. The one exception is `pow-godot`'s drop test, whose fake batch sleeps 200 ms so that a `Drop` that does not join is caught (the margin is stated in the test). |
| STD-10.1 | adapted: edge-VPS numbers are the edge's to take (open item in `pow-v1`); here the evidence rule POW-5 applies and every number names the Mac it was measured on. |
| STD-10.2 | n/a: no perf change with an A/B knob exists yet; the bench gate (10 %) is the standing guard. |
| STD-10.3 | n/a: no frame pipeline. |
| STD-11.1 | adopted for `verify` and `step`. |
| STD-11.2 | n/a: no writes. |
| STD-11.3 | adopted: no `Arc<Mutex<_>>`. |
| STD-11.4 | n/a: no async. |
| STD-11.5 | adopted: no channels in production code (the drop test uses an `mpsc` channel as a start barrier). |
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
- **POW-2** `pow-core`, `pow-solver` and `pow-wasm` read no clock, no RNG, no environment, no file or socket, and spawn no
  thread. The caller passes `now`, `salt` and keys. `pow-bench` is the only crate that touches the host, and `pow-godot` is the
  only crate with a thread (one worker per solve) and a monotonic clock (to size batches); `scripts/check.sh` greps the others.
- **POW-3** `std` is kept (decided; `no_std` is not pursued).
- **POW-4** `vectors/pow-v1-vectors.json` is pinned by `vectors/pow-v1-vectors.json.sha256` (64 lowercase hex + newline).
  Every protocol or vector change bumps the pin; `scripts/check.sh` and `tests/vectors.rs` fail on drift. Vectors carry
  test keys only. `crates/pow-core/tests/stability.rs` holds a second, literal copy of the 0.2.0 hash as a release-line
  tripwire: an intentional vector change updates it in the same PR, and says so.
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
- **POW-10** Key bytes are never logged, formatted or returned: `Key` and `KeyRing` have redacted `Debug` and no getter. A `Key`
  is zeroized on drop (`zeroize`, enabled by the `verifier` feature only), and so is every clone and every key a `KeyRing`
  holds, drops or removes. `remove` assigns `None`, which drops the key in the ring's own slot; `Option::take` would wipe a
  temporary and leave the bytes in the slot. No safe test can see a slot, so `scripts/check.sh` refuses the common ways to
  move a key out (`.take(`, `.take_if(`, `.replace(`, `.swap(`, and `mem::` / `ptr::` helpers by path or import) in `keys.rs`
  production code. That is a backstop, not a proof; the change to `keys.rs` is still read. `pow-core` stays
  `forbid(unsafe_code)`. The wipe covers storage this crate owns, not a copy the caller keeps of the array passed to
  `Key::new`, residue left by moving a `Key` or a `KeyRing`, or the key words BLAKE3 copies into its own state while hashing.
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

- **POW-14** Glue holds no logic. `pow-wasm` and `pow-godot/src/node.rs` check arguments, convert types and forward; the Godot
  worker (`worker.rs`: thread, cancel flag, time-sized batches) is runtime code in its own plain-Rust module with unit tests, and
  holds no puzzle logic.
- **POW-15** One WASM artifact, one pin: the pair (`pow_wasm_bg.wasm` sha256, `pow_wasm.js` sha256). The glue hash is committed in
  `wasm/pow_wasm.js.sha256` (the one place) and `scripts/build-wasm.sh` fails when the generated glue differs, so a glue change is a
  reviewed commit; the `.wasm` hash is taken from the attested release `SHA256SUMS`. The artifact carries both roles by contract
  (`pow-v1` section 9), which relaxes POW-11 for `pow-wasm` only. Consumers verify with
  `gh attestation verify <asset> -R maialino123/nso-pow --signer-workflow maialino123/nso-pow/.github/workflows/release.yml --source-ref refs/tags/<tag>`,
  then `sha256sum -c SHA256SUMS`, and hash the embedded `.wasm` bytes before `initSync`.
- **POW-16** The library the headless Godot test loads is the library that is released: no test-only feature exists.
- **POW-17** Tier values come from `crates/pow-core/src/tiers.rs` alone. The exported form is `tiers/pow-v1-tiers.json`
  (generated; `check.sh` regenerates and compares); the Bun and Godot tests compare their accessors with it.
- **POW-18** Release assets are built by Actions from the tag with the pinned toolchain and published with `SHA256SUMS` and build
  provenance (`.github/workflows/release.yml`); nothing is released from a developer machine. The publish job refuses a tag whose
  commit is not an ancestor of `main`. A repository tag ruleset for `v*` and required status checks are owner settings.
- **POW-19** `pow-core` has no unchecked index or slice: `#![deny(clippy::indexing_slicing)]` in its crate root, and fixed-offset
  reads and writes go through `bytes::get` / `bytes::put` (const-generic offsets, no panic path).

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

STD-8.3 requires `#![forbid(unsafe_code)]` in every crate root. `pow-core`, `pow-solver`, `pow-bench` and `pow-wasm` follow it
(wasm-bindgen 0.2.130 output passes under `forbid`). Exceptions, all enforced by `scripts/check.sh`:

- the counting-allocator test (`crates/pow-core/tests/verify_alloc.rs`, `#![allow(unsafe_code)]`, STD-9.4);
- `pow-godot`: its crate root carries `#![allow(unsafe_code)]` instead of `forbid`, because gdext requires the single
  `unsafe impl ExtensionLibrary for ...` line in `crates/pow-godot/src/lib.rs` and its macros expand to code that needs the lint
  allowed (an item-level allow does not work: the macro regenerates the impl). The root may contain `mod` declarations, the marker
  struct and that one impl, nothing else unsafe. `node.rs` additionally carries `#![allow(clippy::needless_pass_by_value)]`: gdext
  `#[func]` rejects reference parameters while pedantic clippy rejects by-value parameters it does not consume.

`scripts/check.sh` fails on any `unsafe` item (`unsafe fn`, `unsafe impl`, `unsafe trait`, `unsafe {`, `unsafe extern`) anywhere in
`crates` or `fuzz/fuzz_targets` outside the counting-allocator test and that one line; on the `unsafe_code` lint name in any file that
is not a crate root or the counting-allocator test; on a crate root (other than `pow-godot`) that lacks `#![forbid(unsafe_code)]`; on
`pow-godot` having other than exactly one `unsafe impl ExtensionLibrary` line; and on any in-code `allow(` in `pow-godot/src` other than
the two above. Macro output (wasm-bindgen, gdext) appears in no source file.

## Role split checks

`cargo test --workspace` unifies features (the solver's tests and the vector generator enable `verifier`), so the
no-verifier configuration would never compile in the gate by accident. `scripts/check.sh` therefore also runs:
`cargo clippy -p pow-core --no-default-features --locked -- -D warnings`; `cargo build -p pow-solver --locked`; and
`cargo tree -p pow-solver -e normal,features --locked`, failing when its output contains `verifier`, `subtle` or `zeroize`. The edge
side is `cargo tree -p pow-core -e normal,features --features verifier --locked` containing neither `pow-solver`.

The binding crates add to that: `cargo tree -p pow-godot -e normal,features --locked` must contain none of `verifier`, `subtle` and `zeroize`
(the client links the solver, never the verifier); `cargo tree -p pow-wasm ...` must contain both the solver and the verifier (one
artifact, two roles, by contract).

## Binding crates and release

- `crates/pow-wasm`: glue for `wasm32-unknown-unknown`; `sh scripts/build-wasm.sh` builds it with the pinned `wasm-bindgen-cli`
  (`--target web`, so a compiled binary can embed the `.wasm` and no path is resolved at run time) and `bun test
  crates/pow-wasm/tests/vectors.test.ts` runs the pinned vectors through it; `sh scripts/check-wasm-embed.sh` proves the embedding in a
  `bun build --compile --target=bun-linux-arm64-musl` binary.
- `crates/pow-godot`: a gdext `Node` class `PowSolver` with a worker thread; `sh scripts/run-godot-test.sh` builds the release library
  and runs the headless project in `crates/pow-godot/godot-test` (`GODOT_BIN` picks the binary). Known engine limit: the first
  `--import` of a project with no `.godot/` directory exits 134 when an extension registers a class (godotengine/godot#111048, #111645;
  fix PR #123658 not merged); the script seeds `.godot/extension_list.cfg` first, which avoids it, and never retries a failing import.
- Reviewed WASM glue hash: `wasm/pow_wasm.js.sha256`. Release: push a `vX.Y.Z` tag on a commit that is on `main`;
  `.github/workflows/release.yml` builds, attests and publishes. Toolchain pin 1.100.1 (the MSRV), wasm-bindgen 0.2.130, godot-rust
  0.5.6 with `api-4-7`, Godot 4.7.2 for the test, Android NDK 27.0.12077973 (16 KB page alignment). 32-bit ARM Android is not built
  (godot-rust 0.5.6 fails a size/alignment assertion there).
