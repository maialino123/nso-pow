# nso-pow

Pure Rust proof-of-work puzzle library for NSO Classic (no I/O).

A challenge is a fixed 50-byte, MAC-protected record an issuer hands to a client; the client searches for an 8-byte nonce; the issuer's `verify` accepts or rejects the pair without any per-challenge state. The library owns the puzzle and whether a solution is valid. It holds no tracker, tier decision, clearance, clock, random source or key storage: the caller passes in `now`, the salt and the key ring.

The byte layouts, the verify order and the vector format are the hub contract `pow-v1` (`docs/api-contracts/pow-v1` in `maialino123/nsoclassic-workspace`).

| Crate | Purpose |
|---|---|
| `crates/pow-core` (`nso_pow`) | Challenge and solution codec, `Reject`, the puzzle check. Feature `verifier` (off by default): key ring, keyed-BLAKE3 MAC, `issue`, `verify`, binding constructors. |
| `crates/pow-solver` | Resumable BLAKE3 solver (`Solver::step`, `split`); links `pow-core` without the verifier. |
| `crates/pow-bench` | Bench program and bench-gate comparison; never a library dependency. |

`vectors/pow-v1-vectors.json` is the shared test vector file, pinned by `vectors/pow-v1-vectors.json.sha256`. Every protocol or vector change bumps the pin.

```sh
sh scripts/check.sh        # the gate: fmt, clippy, tests, cargo deny, loc cap, vector pin
sh scripts/gen-vectors.sh  # regenerate the vectors and their pin
```

Toolchain: Rust 1.100.1 (`rust-toolchain.toml`, `rust-version`). Engineering rules: [`docs/engineering-standard.md`](docs/engineering-standard.md) and [`AGENTS.md`](AGENTS.md).
