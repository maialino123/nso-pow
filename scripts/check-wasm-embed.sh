#!/bin/sh
# Proves the WASM artifact can be embedded in the compiled API binary
# (`bun build --compile --minify --target=bun-linux-arm64-musl`): the `.wasm`
# bytes are inside the executable, and the executable, run with no `dist/`
# anywhere, hashes its embedded copy against the build's SHA256SUMS and calls
# the module.
#
# The run needs an arm64 Linux container (a host-target compiled Bun binary is
# not runnable on every Mac). Without Docker the run is skipped, and the script
# says so; REQUIRE_EMBED_RUN=1 turns a skip into a failure (CI sets it).
#
# usage: sh scripts/check-wasm-embed.sh      (after sh scripts/build-wasm.sh)
set -eu
cd "$(dirname "$0")/.."

# alpine, pinned by digest; the container only supplies the musl C++ runtime Bun needs.
IMAGE=${EMBED_IMAGE:-alpine@sha256:deacde40308b959536d03736c06b3d40e090189155a25fe244ec5c606cf9dc2e}
dist=dist/pow-wasm
[ -f "$dist/pow_wasm_bg.wasm" ] || { echo "check-wasm-embed: run scripts/build-wasm.sh first" >&2; exit 1; }
want=$(grep ' pow_wasm_bg.wasm$' "$dist/SHA256SUMS" | cut -d' ' -f1)

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT INT TERM
cp "$dist/pow_wasm.js" "$dist/pow_wasm_bg.wasm" "$work/"
cat >"$work/main.ts" <<TS
import { createHash } from "node:crypto";
import { initSync, tierTable, challengeReject } from "./pow_wasm.js";
import wasmFile from "./pow_wasm_bg.wasm" with { type: "file" };
const bytes = new Uint8Array(await Bun.file(wasmFile).arrayBuffer());
const got = createHash("sha256").update(bytes).digest("hex");
if (got !== "$want") throw new Error("embedded wasm hash " + got);
initSync({ module: bytes });
console.log("embedded", wasmFile, got, Array.from(tierTable()).join(","), challengeReject(new Uint8Array(2)));
TS
(cd "$work" && bun build --compile --minify --target=bun-linux-arm64-musl main.ts --outfile app >/dev/null)

# The wasm bytes occur verbatim in the executable.
WASM="$dist/pow_wasm_bg.wasm" APP="$work/app" bun -e '
const wasm = Buffer.from(await Bun.file(process.env.WASM).bytes());
const app = Buffer.from(await Bun.file(process.env.APP).bytes());
if (app.indexOf(wasm) < 0) { console.error("check-wasm-embed: wasm bytes are not in the executable"); process.exit(1); }
console.log("check-wasm-embed: wasm bytes found in the executable");
'

if command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1; then
    out=$(docker run --rm --platform linux/arm64 -v "$work/app:/app:ro" "$IMAGE" \
        sh -c 'apk add -q --no-cache libstdc++ libgcc >/dev/null && /app')
    printf '%s\n' "$out"
    printf '%s\n' "$out" | grep -q '^embedded /\$bunfs/root/' || {
        echo "check-wasm-embed: the module was not read from the embedded file system" >&2
        exit 1
    }
    echo "check-wasm-embed: OK"
elif [ "${REQUIRE_EMBED_RUN:-0}" = 1 ]; then
    echo "check-wasm-embed: FAILED: no container runtime and REQUIRE_EMBED_RUN=1" >&2
    exit 1
else
    echo "check-wasm-embed: embed-run SKIPPED (no container runtime); bytes-in-executable check passed"
fi
