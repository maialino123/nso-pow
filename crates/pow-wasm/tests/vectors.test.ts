// Runs the pinned `pow-v1` vectors through the built WASM artifact
// (dist/pow-wasm, from `sh scripts/build-wasm.sh`) and checks the exported
// tier table. Run: bun test crates/pow-wasm/tests/vectors.test.ts
import { beforeAll, describe, expect, test } from "bun:test";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const root = join(import.meta.dir, "..", "..", "..");
const dist = join(root, "dist", "pow-wasm");

type Case = Record<string, any> & { id: string; op: string; expect: any };

const hex = (bytes: Uint8Array): string => Buffer.from(bytes).toString("hex");
const unhex = (text: string): Uint8Array => new Uint8Array(Buffer.from(text, "hex"));
const sha256 = (bytes: Uint8Array | Buffer): string =>
  createHash("sha256").update(bytes).digest("hex");

let wasm: typeof import("../../../dist/pow-wasm/pow_wasm.js");
let doc: { format: number; spec: string; cases: Case[] };
const cases = (op: string): Case[] => doc.cases.filter((c) => c.op === op);

function ring(keys: { key_id: number; key: string }[]): Uint8Array {
  const out = new Uint8Array(keys.length * 33);
  keys.forEach((k, i) => {
    out[i * 33] = k.key_id;
    out.set(unhex(k.key), i * 33 + 1);
  });
  return out;
}

// The challenge half of verify steps 1 to 4, written from pow-v1 section 7.
function challengeReject(challenge: Uint8Array): number {
  if (challenge.length < 3) return 1;
  if (challenge[0] !== 1 || challenge[1] !== 1 || challenge[2] !== 0) return 2;
  return challenge.length === 50 ? 0 : 1;
}

beforeAll(async () => {
  wasm = await import(join(dist, "pow_wasm.js"));
  wasm.initSync({ module: readFileSync(join(dist, "pow_wasm_bg.wasm")) });
  doc = JSON.parse(readFileSync(join(root, "vectors", "pow-v1-vectors.json"), "utf8"));
});

describe("vector file pin", () => {
  test("the pin is 64 lowercase hex characters and a newline and matches the file", () => {
    const pin = readFileSync(join(root, "vectors", "pow-v1-vectors.json.sha256"), "utf8");
    expect(pin).toMatch(/^[0-9a-f]{64}\n$/);
    const file = readFileSync(join(root, "vectors", "pow-v1-vectors.json"));
    expect(sha256(file)).toBe(pin.slice(0, 64));
    expect(doc.format).toBe(1);
    expect(doc.spec).toBe("pow-v1");
  });
});

describe("bind", () => {
  test("every bind vector", () => {
    for (const c of cases("bind")) {
      const got =
        c.kind === "game-door"
          ? wasm.bindGameDoor(unhex(c.conn_nonce), unhex(c.key))
          : wasm.bindHttps(c.endpoint, unhex(c.identifier_hash));
      expect(hex(got), c.id).toBe(c.expect.bind);
    }
  });
  test("bad lengths and numbers throw", () => {
    expect(() => wasm.bindHttps(1, new Uint8Array(31))).toThrow();
    expect(() => wasm.bindHttps(256, new Uint8Array(32))).toThrow();
    expect(() => wasm.bindHttps(1.5, new Uint8Array(32))).toThrow();
    expect(() => wasm.bindHttps(-1, new Uint8Array(32))).toThrow();
    expect(() => wasm.bindHttps(Number.NaN, new Uint8Array(32))).toThrow();
    expect(() => wasm.bindGameDoor(new Uint8Array(16), new Uint8Array(5))).toThrow();
    expect(() => wasm.bindGameDoor(new Uint8Array(15), new Uint8Array(4))).toThrow();
  });
});

describe("issue", () => {
  test("every issue vector", () => {
    for (const c of cases("issue")) {
      const v = new wasm.Verifier(ring(c.keys));
      const got = v.issue(c.key_id, c.bits, c.ttl_s, unhex(c.bind), unhex(c.salt), c.now);
      expect(hex(got), c.id).toBe(c.expect.issued);
      v.free();
    }
  });
  test("bad arguments throw", () => {
    const v = new wasm.Verifier(ring(cases("issue")[0].keys));
    const bind = new Uint8Array(16);
    const salt = new Uint8Array(8);
    expect(() => v.issue(99, 0, 60, bind, salt, 1_700_000_000)).toThrow(); // unknown key
    expect(() => v.issue(1, 256, 60, bind, salt, 1_700_000_000)).toThrow();
    expect(() => v.issue(1, 0, 60.5, bind, salt, 1_700_000_000)).toThrow();
    expect(() => v.issue(1, 0, 60, new Uint8Array(15), salt, 1_700_000_000)).toThrow();
    expect(() => v.issue(1, 0, 60, bind, new Uint8Array(9), 1_700_000_000)).toThrow();
    expect(() => v.issue(1, 0, 60, bind, salt, 2 ** 33)).toThrow(); // beyond 32-bit issued_at
    v.free();
  });
});

describe("verify", () => {
  test("every verify vector, with the exact reject code byte", () => {
    for (const c of cases("verify")) {
      const v = new wasm.Verifier(ring(c.keys));
      const out = v.verify(unhex(c.challenge), unhex(c.solution), unhex(c.bind), c.now);
      if (c.expect.ok) {
        expect(out.length, c.id).toBe(25);
        expect(out[0], c.id).toBe(0);
        expect(hex(out.slice(1, 17)), c.id).toBe(c.expect.ok.challenge_id);
        const expiresAt = new DataView(out.buffer, out.byteOffset + 17, 8).getBigUint64(0);
        expect(expiresAt, c.id).toBe(BigInt(c.expect.ok.expires_at));
      } else {
        expect(out.length, c.id).toBe(1);
        expect(out[0], c.id).toBe(c.expect.code);
      }
      v.free();
    }
  });
  test("every reject code 1 to 7 occurs in the vectors", () => {
    const seen = new Set(cases("verify").filter((c) => c.expect.code).map((c) => c.expect.code));
    expect([...seen].sort()).toEqual([1, 2, 3, 4, 5, 6, 7]);
  });
  test("a bind that is not 16 bytes throws; a bad ring throws", () => {
    const keys = cases("verify")[0].keys;
    const v = new wasm.Verifier(ring(keys));
    expect(() => v.verify(new Uint8Array(50), new Uint8Array(8), new Uint8Array(15), 0)).toThrow();
    v.free();
    expect(() => new wasm.Verifier(new Uint8Array(0))).toThrow();
    expect(() => new wasm.Verifier(new Uint8Array(34))).toThrow();
    const dup = ring([keys[0], keys[0]]);
    expect(() => new wasm.Verifier(dup)).toThrow();
    const nine = new Uint8Array(9 * 33);
    for (let i = 0; i < 9; i++) nine[i * 33] = i + 1;
    expect(() => new wasm.Verifier(nine)).toThrow(); // more than 8 keys
  });
  test("numeric arguments are checked exactly, never wrapped", () => {
    const c = cases("verify")[0];
    const v = new wasm.Verifier(ring(c.keys));
    const [ch, sol, bind] = [unhex(c.challenge), unhex(c.solution), unhex(c.bind)];
    const bad = [Number.NaN, Number.POSITIVE_INFINITY, -1, 1.5, 1e-17, 0.9999999999999999, 2 ** 53, 2 ** 64 + c.now, -(2 ** 32) + c.now];
    for (const now of bad) expect(() => v.verify(ch, sol, bind, now), String(now)).toThrow();
    expect(v.verify(ch, sol, bind, c.now)[0]).toBe(0);
    expect(v.verify(ch, sol, bind, 2 ** 53 - 1)[0]).toBe(5); // far in the future: Expired, not a throw
    const s = new wasm.Solver(ch);
    for (const budget of [Number.NaN, -1, 1.5, 2 ** 32, 2 ** 32 + 3, Number.POSITIVE_INFINITY]) {
      expect(() => s.step(budget), String(budget)).toThrow();
    }
    expect(s.step(0)[0]).toBe(0);
    expect(s.step(1)[0]).toBeLessThan(3);
    s.free();
    v.free();
  });
});

describe("challengeReject", () => {
  test("equals the challenge half of the verify steps for every vector", () => {
    for (const c of cases("verify")) {
      const challenge = unhex(c.challenge);
      const want = challengeReject(challenge);
      expect(wasm.challengeReject(challenge), c.id).toBe(want);
      if (want === 0 && (c.expect.code === 1 || c.expect.code === 2)) {
        // A valid challenge rejected at steps 1 to 4 can only be a solution length.
        expect(c.solution.length / 2 !== 8, c.id).toBe(true);
      }
    }
  });
});

describe("solver", () => {
  test("solves every ok or below-target vector challenge up to 20 bits and the result verifies", () => {
    let solved = 0;
    for (const c of cases("verify")) {
      const challenge = unhex(c.challenge);
      if (challenge.length !== 50 || challengeReject(challenge) !== 0) continue;
      const bits = challenge[3];
      const eligible = c.expect.ok || c.expect.code === 7;
      if (!eligible || bits > 20) continue;
      const s = new wasm.Solver(challenge);
      let last = s.step(1 << 14);
      while (last[0] === 0) last = s.step(1 << 14);
      expect(last[0], c.id).toBe(1);
      const solution = last.slice(1);
      expect(solution.length).toBe(8);
      if (c.expect.ok) {
        // The solver returns the first nonce from 0, so it never exceeds a nonce
        // the vector found; it equals it except for the case that picks a nonce
        // with exactly `bits` zero bits on purpose.
        const own = new DataView(solution.buffer, solution.byteOffset, 8).getBigUint64(0);
        const theirs = BigInt("0x" + c.solution);
        expect(own <= theirs, c.id).toBe(true);
        if (!c.id.includes("exactly")) expect(hex(solution), c.id).toBe(c.solution);
      }
      const v = new wasm.Verifier(ring(c.keys));
      const out = v.verify(challenge, solution, unhex(c.bind), c.now);
      expect(out[0], c.id).toBe(0);
      v.free();
      s.free();
      solved += 1;
    }
    expect(solved).toBeGreaterThan(10);
  });
  test("step(0) does no work and reports pending; progress is monotone; free mid-search is clean", () => {
    const challenge = unhex(cases("verify")[0].challenge);
    const hard = new Uint8Array(challenge);
    hard[3] = 255; // the MAC no longer matches, which the solver never checks
    const s = new wasm.Solver(hard);
    expect(Array.from(s.step(0))).toEqual([0, 0, 0]);
    let previous = 0;
    for (let i = 0; i < 20; i++) {
      const r = s.step(1 << 12);
      expect(r[0]).toBe(0);
      const permille = (r[1] << 8) | r[2];
      expect(permille).toBeGreaterThanOrEqual(previous);
      previous = permille;
    }
    s.free();
  });
  test("a challenge that does not decode throws with the reject code", () => {
    const short = new Uint8Array(49);
    short.set([1, 1, 0]);
    expect(() => new wasm.Solver(short)).toThrow("reject:1");
    const v2 = new Uint8Array(50);
    v2[0] = 2;
    expect(() => new wasm.Solver(v2)).toThrow("reject:2");
  });
});

describe("tier table", () => {
  test("the accessors equal tiers/pow-v1-tiers.json", () => {
    const json = JSON.parse(readFileSync(join(root, "tiers", "pow-v1-tiers.json"), "utf8"));
    expect(Array.from(wasm.tierTable())).toEqual([
      json.tier1_base_bits,
      json.tier1_max_bits,
      json.tier2_bits,
      json.ladder_span,
    ]);
    expect(wasm.tierOrigin()).toBe(json.origin);
    expect(wasm.tierOrigin()).toContain("phone calibration pending");
  });
});
