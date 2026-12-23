# nso-pow agent rules

Pure Rust proof-of-work puzzle library for NSO Classic. It owns the puzzle and whether a solution is valid, nothing else: no tracker, tier decision, clearance, clock, RNG, key storage or I/O.

- Read [`docs/engineering-standard.md`](docs/engineering-standard.md) before any change. It adopts the `nso-edge-proxy` Rust standard by reference and adds the `POW-n` items.
- The byte layouts and validity rules are the hub contract `pow-v1` (`docs/api-contracts/pow-v1` in `maialino123/nsoclassic-workspace`). A layout change is a hub change first, then a pinned-vector change here.
- Run `sh scripts/check.sh` before every push. It must print `check: OK`.
- Never force-push (`--force`, `-f`, `--force-with-lease`). Pull requests only; the owner merges.
- A change to `vectors/pow-v1-vectors.json` regenerates it with `sh scripts/gen-vectors.sh` (which rewrites the pin) and says so in the PR.
- Performance claims need a committed bench, the named host (CPU, OS, toolchain, build profile, command) and a host-load sample. A PR that touches `crates/pow-core/src` shows the output of `sh scripts/bench-gate.sh` in its body.
- No `unsafe`, no clock, no RNG, no I/O, no thread in `pow-core` or `pow-solver`; `pow-wasm` is glue (no logic, `forbid(unsafe_code)`); the one thread and the one `unsafe impl ExtensionLibrary` live in `pow-godot`. No Equihash or other memory-hard puzzle.
- A change to `crates/pow-wasm/src` changes the reviewed glue: run `sh scripts/build-wasm.sh --update-glue-pin` and say so in the PR. A tier value changes only in `crates/pow-core/src/tiers.rs` (then `sh scripts/gen-tiers.sh`), with a new measurement named in the PR.
- Releases come only from `.github/workflows/release.yml` on a `v*` tag on `main`; never build or upload a release asset by hand.
- Never commit secrets, hostnames or personal data. Test keys in the vectors are test keys only.
- Commit messages are conventional commits.
