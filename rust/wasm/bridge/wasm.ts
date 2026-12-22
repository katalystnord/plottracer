/**
 * The plottracer-wasm module, instantiated synchronously on first import so a bridge can be a drop-in for a
 * synchronous TypeScript module. Built by rust/wasm/build.sh into rust/wasm/pkg/.
 */
import { initSync } from '../pkg/plottracer_wasm.js';
import { wasmBase64 } from '../pkg/wasmBytes.js';

function bytes(b64: string): Uint8Array {
  if (typeof Buffer !== 'undefined') return new Uint8Array(Buffer.from(b64, 'base64'));
  const s = atob(b64);
  const out = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
  return out;
}

initSync({ module: bytes(wasmBase64) });

export * from '../pkg/plottracer_wasm.js';
