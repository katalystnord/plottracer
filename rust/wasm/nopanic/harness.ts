/**
 * The no-panic harness: records the real calls the bridges make into the wasm, then replays each on a SEPARATE wasm
 * instance with one argument damaged at a time, and reports every call that traps.
 *
 * A Rust panic inside wasm traps (`WebAssembly.RuntimeError: unreachable`), and in the app that aborts the whole
 * renderer: the window goes blank (the bridge bug f87ba95). So the rule checked here is simple and absolute: no
 * exported function may panic, whatever it is given. Throwing an Error is fine (that is what the TypeScript does with
 * input it refuses); returning is fine; trapping is a finding.
 *
 * The fuzzing runs in a worker thread with its own instance (worker.mjs): a trap leaves an instance unusable (its
 * stack pointer is never restored) while the bridges' instance must stay healthy for the tests around it, and a call
 * that never returns (a hang is a finding too) can only be ended by ending its thread. The panic hook in plottracer-wasm (lib.rs `start`) prints the panic's place to console.error,
 * which is captured here and goes into the finding.
 *
 * Output (directory from PLOTTRACER_NOPANIC_OUT, default the OS temp dir): `findings.jsonl` (one trap or hang per line),
 * `calls.jsonl` (how many calls each function was recorded and fuzzed with), `progress.txt` (the case being run
 * right now, so a hang names itself).
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Worker } from 'node:worker_threads';

const OUT = process.env.PLOTTRACER_NOPANIC_OUT ?? path.join(os.tmpdir(), 'plottracer-nopanic');
fs.mkdirSync(OUT, { recursive: true });
/** Distinct real calls kept per function, per test file. */
const KEEP = Number(process.env.PLOTTRACER_NOPANIC_KEEP ?? 6);
const REPO = fileURLToPath(new URL('../../..', import.meta.url));

interface Recorded {
  fn: string;
  args: unknown[];
}

const recorded: Recorded[] = [];
const seen = new Map<string, number>();
const callCounts = new Map<string, number>();

/** A cheap description of an argument's shape, for de-duplicating calls that differ only in their numbers. */
function shape(a: unknown): string {
  if (a === undefined) return 'u';
  if (a === null) return 'n';
  if (typeof a === 'number') return Number.isInteger(a) ? `i${a < 0 ? '-' : ''}${String(Math.abs(a)).length}` : 'f';
  if (typeof a === 'string') return `s${a.length > 40 ? a.length : a}`;
  if (typeof a === 'boolean') return `b${a}`;
  if (ArrayBuffer.isView(a)) return `${a.constructor.name}${Math.ceil(Math.log2(1 + (a as unknown as { length: number }).length))}`;
  if (Array.isArray(a)) return `A${a.length}`;
  return 'o';
}

function copy(a: unknown): unknown {
  if (ArrayBuffer.isView(a)) return (a as unknown as { slice: () => unknown }).slice();
  if (Array.isArray(a)) return a.map(copy);
  return a; // numbers, strings, booleans, and JavaScript objects the Rust calls back into (kept by reference)
}

/** Wraps one wasm export: the call goes through untouched, and a copy of its arguments is kept for fuzzing. */
export function probe<F extends (...a: never[]) => unknown>(fn: string, real: F): F {
  return ((...args: never[]) => {
    callCounts.set(fn, (callCounts.get(fn) ?? 0) + 1);
    // An argument that is itself a wasm object lives in THIS instance's memory: it cannot go to another.
    if (!args.some((a) => a !== null && typeof a === 'object' && '__wbg_ptr' in (a as object))) {
      const key = fn + '|' + args.map(shape).join(',');
      const n = seen.get(fn) ?? 0;
      if (!seen.has(key) && n < KEEP) {
        seen.set(key, 1);
        seen.set(fn, n + 1);
        recorded.push({ fn, args: args.map(copy) });
      }
    }
    return real(...args);
  }) as F;
}

// ---------------------------------------------------------------------------------------------------------------
// Damage: one argument at a time.

const NUMBERS = [NaN, Infinity, -Infinity, 0, -1, 0.5, -0.5, 1e308, -1e308, 2 ** 31, 2 ** 32, -(2 ** 31), 1e-300];
const STRINGS = (s: string) => ['', 'x', s.slice(0, Math.floor(s.length / 2)), s + '}', '\u0000', 'null', '[]', '{}', '-1', 'NaN'];

interface Damage {
  what: string;
  value: unknown;
}

function damages(a: unknown): Damage[] {
  const out: Damage[] = [];
  if (typeof a === 'number') {
    for (const v of NUMBERS) if (!Object.is(v, a)) out.push({ what: `${v}`, value: v });
  } else if (typeof a === 'boolean') {
    out.push({ what: `${!a}`, value: !a });
  } else if (typeof a === 'string') {
    for (const v of new Set(STRINGS(a))) if (v !== a) out.push({ what: JSON.stringify(v.slice(0, 30)), value: v });
  } else if (ArrayBuffer.isView(a) && !(a instanceof DataView)) {
    const t = a as unknown as { length: number; slice: (b?: number, e?: number) => typeof t; constructor: new (n: number) => typeof t } & Record<number, number>;
    const n = t.length;
    const Ctor = t.constructor;
    out.push({ what: 'empty', value: new Ctor(0) });
    if (n > 0) out.push({ what: 'one fewer', value: t.slice(0, n - 1) });
    if (n > 1) out.push({ what: 'half', value: t.slice(0, Math.floor(n / 2)) });
    const longer = new Ctor(n + 1);
    for (let i = 0; i < n; i++) longer[i] = t[i]!;
    out.push({ what: 'one more', value: longer });
    const isFloat = a instanceof Float64Array || a instanceof Float32Array;
    const elems = isFloat ? [NaN, Infinity, -Infinity, -1, 1e308, -1e308, 0.5] : a instanceof Int32Array ? [-1, 2 ** 31 - 1, -(2 ** 31)] : a instanceof Uint32Array ? [2 ** 32 - 1, 2 ** 31] : [255, 0];
    const at = n === 0 ? [] : [...new Set([0, 1, Math.floor(n / 2), n - 1].filter((i) => i < n))];
    for (const i of at) {
      for (const v of elems) {
        const d = t.slice();
        d[i] = v;
        if (d[i] !== t[i]) out.push({ what: `[${i}]=${v}`, value: d });
      }
    }
    if (isFloat && n > 0) {
      const all = new Ctor(n);
      for (let i = 0; i < n; i++) all[i] = NaN;
      out.push({ what: 'all NaN', value: all });
    }
  } else if (Array.isArray(a)) {
    out.push({ what: 'empty', value: [] });
    if (a.length > 0) out.push({ what: 'one fewer', value: a.slice(0, -1) });
    if (a.every((x) => typeof x === 'string')) out.push({ what: "with ''", value: [...a, ''] });
  } else if (a !== null && typeof a === 'object') {
    // A JavaScript object the Rust calls back into (an axes, a zone, a lookup): every answer NaN, or arrays too short.
    out.push({ what: 'answers NaN', value: answering(a as object, (r) => (typeof r === 'number' ? NaN : ArrayBuffer.isView(r) || Array.isArray(r) ? Float64Array.from(r as ArrayLike<number>, () => NaN) : r)) });
    out.push({ what: 'answers short', value: answering(a as object, (r) => (ArrayBuffer.isView(r) || Array.isArray(r) ? new Float64Array(0) : r)) });
  }
  return out;
}

function answering(o: object, f: (r: unknown) => unknown): object {
  return new Proxy(o, {
    get(target, prop, receiver) {
      const v = Reflect.get(target, prop, receiver);
      return typeof v === 'function' ? (...args: unknown[]) => f((v as (...a: unknown[]) => unknown).apply(target, args)) : v;
    },
  });
}

// ---------------------------------------------------------------------------------------------------------------
// Replay in a worker thread (worker.mjs), with a time bound per call.

/** A damaged call that has not returned after this long is reported as a hang and its worker is ended. */
const HANG_MS = Number(process.env.PLOTTRACER_NOPANIC_HANG_MS ?? 5000);
/** Arguments that ask for a long run in so many words: honoring one is not a hang. No caller in the app passes it. */
const ASKS_FOR_LONG: Record<string, number> = { levenbergMarquardt: 3 };
/** Wasm memory never shrinks: a worker whose instance has grown past this is ended after its answer. */
const RECYCLE_BYTES = 256 * 2 ** 20;
const glueUrl = new URL('../pkg/plottracer_wasm.js', import.meta.url).href;
const wasmPath = fileURLToPath(new URL('../pkg/plottracer_wasm_bg.wasm', import.meta.url));

type Outcome = { ok: true } | { threw: string } | { trapped: true; panic: string } | { missing: true } | { hang: true };

function encode(v: unknown): unknown {
  if (typeof v === 'number') return Number.isFinite(v) ? v : { __num: String(v) };
  if (ArrayBuffer.isView(v)) return { __f64: Array.from(v as unknown as ArrayLike<number>, encode) };
  if (Array.isArray(v)) return v.map(encode);
  return v;
}

class Runner {
  private worker: Worker | null = null;
  private shared = new SharedArrayBuffer(8 + (16 << 20));
  private callbacks: object[] = [];
  private pending: ((o: Outcome) => void) | null = null;

  private start(): Worker {
    const w = new Worker(new URL('./worker.mjs', import.meta.url), { workerData: { glueUrl, wasmPath, shared: this.shared } });
    w.on('message', (m: Record<string, unknown>) => {
      if (m.callback !== undefined) return this.answer(m as { callback: number; prop: string; args: unknown[] });
      if (this.worker !== w) return;
      if (m.trapped || (typeof m.memory === 'number' && m.memory > RECYCLE_BYTES)) this.end();
      const p = this.pending;
      this.pending = null;
      p?.(m as Outcome);
    });
    w.on('error', (e) => {
      if (this.worker !== w) return;
      const p = this.pending;
      this.pending = null;
      p?.({ threw: `worker error: ${String(e)}` });
      this.worker = null;
    });
    return w;
  }

  /** Ends the worker, which is what frees its wasm memory; the next run starts another. */
  private end(): void {
    void this.worker?.terminate();
    this.worker = null;
  }

  private answer({ callback, prop, args }: { callback: number; prop: string; args: unknown[] }): void {
    let text: string;
    try {
      const o = this.callbacks[callback] as Record<string, (...a: unknown[]) => unknown>;
      text = JSON.stringify({ value: encode(o[prop]!(...args)) });
    } catch (e) {
      text = JSON.stringify({ threw: String(e) });
    }
    const b = new TextEncoder().encode(text);
    new Uint8Array(this.shared, 8).set(b);
    const flag = new Int32Array(this.shared, 0, 2);
    Atomics.store(flag, 1, b.length);
    Atomics.store(flag, 0, 1);
    Atomics.notify(flag, 0);
  }

  private wire(a: unknown): unknown {
    if (a === null || typeof a !== 'object' || ArrayBuffer.isView(a)) return a;
    if (Array.isArray(a)) return a.map((x) => this.wire(x));
    this.callbacks.push(a);
    return { __cb: this.callbacks.length - 1 };
  }

  run(fn: string, args: unknown[]): Promise<Outcome> {
    this.worker ??= this.start();
    this.callbacks = [];
    const wired = args.map((a) => this.wire(a));
    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        this.pending = null;
        this.end();
        resolve({ hang: true });
      }, HANG_MS);
      this.pending = (o) => {
        clearTimeout(timer);
        resolve(o);
      };
      this.worker!.postMessage({ fn, args: wired });
    });
  }

  async stop(): Promise<void> {
    await this.worker?.terminate();
    this.worker = null;
  }
}

function describe(a: unknown): string {
  if (ArrayBuffer.isView(a)) {
    const t = a as unknown as ArrayLike<number>;
    const head = Array.from({ length: Math.min(t.length, 12) }, (_, i) => t[i]);
    return `${a.constructor.name}(${t.length})[${head.join(',')}${t.length > 12 ? ',...' : ''}]`;
  }
  if (typeof a === 'string') return JSON.stringify(a.length > 200 ? a.slice(0, 200) + '...' : a);
  if (typeof a === 'number' || typeof a === 'boolean' || a === undefined || a === null) return String(a);
  if (Array.isArray(a)) return JSON.stringify(a).slice(0, 200);
  return '<object>';
}

/** Fuzzes every call recorded so far in this test file; the file name goes into each finding. */
export async function fuzzRecorded(file: string): Promise<void> {
  const progress = fs.openSync(path.join(OUT, 'progress.txt'), 'w');
  const findings = fs.openSync(path.join(OUT, 'findings.jsonl'), 'a');
  const fuzzed = new Map<string, number>();
  const runner = new Runner();
  for (const call of recorded.splice(0)) {
    for (let k = 0; k < call.args.length; k++) {
      for (const d of damages(call.args[k])) {
        const args = call.args.map((a, i) => (i === k ? d.value : copy(a)));
        fs.writeSync(progress, `${file} ${call.fn} arg ${k} ${d.what}\n`);
        const o = await runner.run(call.fn, args);
        if ('missing' in o) break;
        fuzzed.set(call.fn, (fuzzed.get(call.fn) ?? 0) + 1);
        if ('trapped' in o || ('hang' in o && ASKS_FOR_LONG[call.fn] !== k)) {
          const kind = 'trapped' in o ? 'panic' : 'hang';
          const panic = 'trapped' in o ? o.panic : `no return in ${HANG_MS} ms`;
          fs.writeSync(findings, JSON.stringify({ kind, file: path.relative(REPO, file), fn: call.fn, arg: k, damage: d.what, panic, args: args.map(describe) }) + '\n');
        }
      }
    }
  }
  await runner.stop();
  const counts = fs.openSync(path.join(OUT, 'calls.jsonl'), 'a');
  for (const [fn, n] of callCounts) fs.writeSync(counts, JSON.stringify({ file: path.relative(REPO, file), fn, calls: n, fuzzed: fuzzed.get(fn) ?? 0 }) + '\n');
  callCounts.clear();
  seen.clear();
  for (const fd of [progress, findings, counts]) fs.closeSync(fd);
}
