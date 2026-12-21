/**
 * Shared by the golden-vector generators. A case is { fn, input, output }: `fn` names the function called, `input`
 * its arguments as JSON, `output` what the TypeScript returned. The Rust test for the module replays every case and
 * compares with `assert_close` (rust/crates/plottracer-core/tests/common/mod.rs).
 *
 * JSON cannot carry NaN or the infinities, so they are written as the strings "NaN", "Infinity" and "-Infinity",
 * and `undefined` (an absent value, a different claim from null in this project) as the string "__undefined__".
 * Typed arrays become plain arrays.
 */
import { mkdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';

/** mulberry32, the same generator tools/cleanroom-compare.cjs uses, so a case can be reproduced from its seed. */
export function rng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function encode(v: unknown): unknown {
  if (v === undefined) return '__undefined__';
  if (typeof v === 'number') {
    if (Number.isNaN(v)) return 'NaN';
    if (v === Infinity) return 'Infinity';
    if (v === -Infinity) return '-Infinity';
    return v;
  }
  if (ArrayBuffer.isView(v) && !(v instanceof DataView)) return Array.from(v as unknown as ArrayLike<number>, encode);
  if (Array.isArray(v)) return v.map(encode);
  if (v instanceof Map) return Object.fromEntries([...v.entries()].map(([k, x]) => [String(k), encode(x)]));
  if (v instanceof Set) return [...v].map(encode);
  if (v && typeof v === 'object') {
    const out: Record<string, unknown> = {};
    for (const [k, x] of Object.entries(v)) {
      if (typeof x === 'function') continue;
      out[k] = encode(x);
    }
    return out;
  }
  return v;
}

export interface Case {
  fn: string;
  input: unknown;
  output: unknown;
}

export class Golden {
  readonly cases: Case[] = [];
  constructor(readonly name: string) {}
  /** Records fn(input) -> output; a throw is recorded as { "__throws__": message }. */
  add(fn: string, input: unknown, call: () => unknown): void {
    let output: unknown;
    try {
      output = encode(call());
    } catch (e) {
      output = { __throws__: e instanceof Error ? e.message : String(e) };
    }
    this.cases.push({ fn, input: encode(input), output });
  }
  write(): void {
    const dir = path.resolve(__dirname, '../data');
    mkdirSync(dir, { recursive: true });
    writeFileSync(path.join(dir, `${this.name}.json`), JSON.stringify({ module: this.name, cases: this.cases }) + '\n');
  }
}
