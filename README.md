# nso-pow

Pure Rust proof-of-work puzzle library for NSO Classic (no I/O).

A challenge is a fixed 50-byte, MAC-protected record an issuer hands to a client; the client searches for an 8-byte nonce; the issuer's `verify` accepts or rejects the pair without any per-challenge state. The library owns the puzzle and whether a solution is valid. It holds no tracker, tier decision, clearance, clock, random source or key storage: the caller passes in `now`, the salt and the key ring.

The byte layouts, the verify order and the vector format are the hub contract `pow-v1` (`docs/api-contracts/pow-v1` in `maialino123/nsoclassic-workspace`).

| Crate | Purpose |
|---|---|
| `crates/pow-core` (`nso_pow`) | Challenge and solution codec, `Reject`, the puzzle check. Feature `verifier` (off by default): key ring, keyed-BLAKE3 MAC, `issue`, `verify`, binding constructors. |
| `crates/pow-solver` | Resumable BLAKE3 solver (`Solver::step`, `split`); links `pow-core` without the verifier. |
| `crates/pow-bench` | Bench program and bench-gate comparison; never a library dependency. |
| `crates/pow-wasm` | WebAssembly binding (wasm-bindgen glue): `Verifier` (verify, issue), `bindHttps`, `bindGameDoor`, `challengeReject`, a bounded-batch `Solver`, `tierTable`. One artifact for the web API and the website's Web Worker. |
| `crates/pow-godot` | Godot 4 extension: `PowSolver` node, a BLAKE3 solve on a worker thread with progress, solved, cancelled and failed signals. Links the solver, never the verifier. |

`vectors/pow-v1-vectors.json` is the shared test vector file, pinned by `vectors/pow-v1-vectors.json.sha256`. Every protocol or vector change bumps the pin. `tiers/pow-v1-tiers.json` is the generated form of the BLAKE3 tier table (`crates/pow-core/src/tiers.rs`); its values are starting points, "phone calibration pending".

Release assets (the WASM artifact and the Godot libraries) are built and attested by `.github/workflows/release.yml` from a `v*` tag; see `docs/engineering-standard.md` (POW-15, POW-18) for how to verify them.

```sh
sh scripts/check.sh        # the gate: fmt, clippy, tests, cargo deny, loc cap, vector pin
sh scripts/gen-vectors.sh  # regenerate the vectors and their pin
sh scripts/gen-tiers.sh    # regenerate tiers/pow-v1-tiers.json
sh scripts/build-wasm.sh && bun test crates/pow-wasm/tests/vectors.test.ts   # the WASM artifact through the vectors
sh scripts/run-godot-test.sh   # the Godot extension through the vectors, headless
```

Toolchain: Rust 1.100.1 (`rust-toolchain.toml`, `rust-version`). Engineering rules: [`docs/engineering-standard.md`](docs/engineering-standard.md) and [`AGENTS.md`](AGENTS.md).
