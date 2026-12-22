// The no-panic harness's worker (see harness.ts): holds its own plottracer-wasm instance and runs one damaged call
// per message, so a call that never returns can be ended by terminating this thread, and a trap costs only this
// instance: the main thread ends this worker after one and starts another. Loading a second instance here instead
// would leak the first: Node never unloads an imported module, and the glue module holds its wasm memory (measured
// 2026-12-22: every byte kept after a forced collection; it took a 30 GB machine out of memory).
//
// A JavaScript object the Rust calls back into (an axes, a zone) cannot cross threads, so it arrives as
// { __cb: n } and becomes a stub here: each method call is posted to the main thread, which runs it on the real
// object, writes the answer into the shared buffer and wakes this thread (Atomics.wait / notify).
/* global console, TextDecoder, WebAssembly */
import { parentPort, workerData } from 'node:worker_threads';
import fs from 'node:fs';

const { glueUrl, wasmPath, shared } = workerData;
const bytes = fs.readFileSync(wasmPath);
const flag = new Int32Array(shared, 0, 2); // [state, byteLength]: state 0 waiting, 1 answered
const payload = new Uint8Array(shared, 8);

const glue = await import(glueUrl);
const { memory } = glue.initSync({ module: bytes });

const captured = [];
console.error = (...m) => void captured.push(m.map(String).join(' '));

function decode(v) {
  if (v === null || typeof v !== 'object') return v;
  if (v.__num !== undefined) return Number(v.__num);
  if (v.__f64 !== undefined) return Float64Array.from(v.__f64, decode);
  if (Array.isArray(v)) return v.map(decode);
  return v;
}

function stub(n) {
  return new Proxy({}, {
    get(_t, prop) {
      if (typeof prop === 'symbol') return undefined;
      return (...args) => {
        Atomics.store(flag, 0, 0);
        parentPort.postMessage({ callback: n, prop, args });
        if (Atomics.wait(flag, 0, 0, 10_000) === 'timed-out') throw new Error('callback answer timed out');
        const text = new TextDecoder().decode(payload.slice(0, Atomics.load(flag, 1)));
        const r = JSON.parse(text);
        if (r.threw) throw new Error(r.threw);
        return decode(r.value);
      };
    },
  });
}

const restore = (a) => (a !== null && typeof a === 'object' && !ArrayBuffer.isView(a) && !Array.isArray(a) && a.__cb !== undefined ? stub(a.__cb) : Array.isArray(a) ? a.map(restore) : a);

parentPort.on('message', ({ fn, args }) => {
  const f = glue[fn];
  if (typeof f !== 'function') return parentPort.postMessage({ missing: true });
  captured.length = 0;
  try {
    const r = f(...args.map(restore));
    r?.free?.();
    parentPort.postMessage({ ok: true, memory: memory.buffer.byteLength });
  } catch (e) {
    if (e instanceof WebAssembly.RuntimeError) {
      const panic = captured.find((c) => c.startsWith('plottracer-wasm')) ?? String(e);
      parentPort.postMessage({ trapped: true, panic });
    } else {
      parentPort.postMessage({ threw: String(e?.message ?? e), memory: memory.buffer.byteLength });
    }
  }
});
