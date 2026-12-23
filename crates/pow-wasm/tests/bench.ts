// Verify latency per outcome class and BLAKE3 solve rate through the WASM
// artifact, under Bun (JavaScriptCore). Same batch-mean method as `pow-bench`:
// a single call is shorter than a timer tick, so each sample times a batch of
// calls over rotating pre-built inputs and divides by the batch size.
// Prints one JSON object. Run: bun crates/pow-wasm/tests/bench.ts
import { readFileSync } from "node:fs";
import { join } from "node:path";

const root = join(import.meta.dir, "..", "..", "..");
const dist = join(root, "dist", "pow-wasm");
const wasm = await import(join(dist, "pow_wasm.js"));
wasm.initSync({ module: readFileSync(join(dist, "pow_wasm_bg.wasm")) });

const unhex = (t: string) => new Uint8Array(Buffer.from(t, "hex"));
const doc = JSON.parse(readFileSync(join(root, "vectors", "pow-v1-vectors.json"), "utf8"));
const BATCH = 1000;
const BATCHES = 300;
const WARMUP = 50;

function ring(keys: { key_id: number; key: string }[]): Uint8Array {
  const out = new Uint8Array(keys.length * 33);
  keys.forEach((k, i) => {
    out[i * 33] = k.key_id;
    out.set(unhex(k.key), i * 33 + 1);
  });
  return out;
}

const labels = ["ok", "malformed", "unsupported_version", "unknown_key", "bad_mac", "expired", "bind_mismatch", "below_target"];
const classes: Record<string, any[]> = Object.fromEntries(labels.map((l) => [l, []]));
for (const c of doc.cases.filter((x: any) => x.op === "verify")) {
  const label = c.expect.ok ? "ok" : labels[c.expect.code];
  classes[label].push({
    verifier: new wasm.Verifier(ring(c.keys)),
    challenge: unhex(c.challenge),
    solution: unhex(c.solution),
    bind: unhex(c.bind),
    now: BigInt(c.now),
  });
}

function percentile(sorted: number[], pct: number): number {
  return sorted[Math.min(sorted.length - 1, Math.floor((sorted.length * pct) / 100))];
}

const verify: Record<string, unknown> = {};
let sink = 0;
for (const label of labels) {
  const inputs = classes[label];
  const samples: number[] = [];
  for (let b = 0; b < WARMUP + BATCHES; b++) {
    const start = process.hrtime.bigint();
    for (let i = 0; i < BATCH; i++) {
      const c = inputs[i % inputs.length];
      sink += c.verifier.verify(c.challenge, c.solution, c.bind, c.now)[0];
    }
    const ns = Number(process.hrtime.bigint() - start);
    if (b >= WARMUP) samples.push(ns / BATCH / 1000);
  }
  samples.sort((a, b) => a - b);
  verify[label] = {
    inputs: inputs.length,
    p50_us: percentile(samples, 50),
    p99_us: percentile(samples, 99),
    max_us: samples[samples.length - 1],
  };
}

// Solve rate: a solver at 255 bits never hits, so every step does its full budget.
const hard = unhex(doc.cases.find((c: any) => c.op === "verify" && c.expect.ok).challenge);
hard[3] = 255;
const rates: number[] = [];
for (let rep = 0; rep < 5; rep++) {
  const s = new wasm.Solver(hard);
  const steps = 128;
  const budget = 1 << 16;
  const start = process.hrtime.bigint();
  for (let i = 0; i < steps; i++) s.step(budget);
  const secs = Number(process.hrtime.bigint() - start) / 1e9;
  rates.push((steps * budget) / secs / 1e6);
  s.free();
}
rates.sort((a, b) => a - b);

console.log(
  JSON.stringify({
    runtime: `bun ${Bun.version} (JavaScriptCore)`,
    method: "batch-mean",
    batch: BATCH,
    batches: BATCHES,
    warmup_batches: WARMUP,
    verify,
    solve_rate: {
      unit: "million hashes per second, one thread, 58-byte input, step(2^16) batches",
      repetitions: rates.length,
      min: rates[0],
      median: rates[2],
      max: rates[4],
    },
    sink,
  }),
);
