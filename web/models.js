// The models' own worker: it fetches a model's file when a question first needs it, and answers with the same Rust
// that draws the page. A figure's pixels come here from the page and go nowhere else.
import init, { models_answer } from './plottracer.js';
import * as ort from './ort.mjs';
import factory from './ort/ort-wasm-simd-threaded.mjs';

const HAVE = new Set();
let ready;

async function begin() {
  // several threads only where the server lets the page have them (build.sh says how)
  const threads = self.crossOriginIsolated ? Math.max(1, Math.min(4, Math.floor(navigator.hardwareConcurrency / 2))) : 1;
  await Promise.all([init(), ort.start(factory, { locateFile: (n) => new URL('./ort/' + n, import.meta.url).href }, threads)]);
}

const mb = (n) => (n / 1e6).toFixed(n < 1e7 ? 1 : 0);

/** A model's file. The browser keeps it, so it is fetched once. */
async function fetched(file, say) {
  const url = new URL('./models/' + file, import.meta.url).href;
  // another name when the files change, so that a browser that keeps the old ones fetches the new
  await caches.delete('plottracer-models-1').catch(() => {});
  const kept = await caches.open('plottracer-models-2').catch(() => null);
  let answer = await kept?.match(url);
  if (answer) return new Uint8Array(await answer.arrayBuffer());
  answer = await fetch(url).catch(() => null);
  if (!answer?.ok) throw new Error('its model could not be fetched. Check the connection, and try again.');
  const whole = +answer.headers.get('content-length') || 0;
  const parts = [];
  let size = 0;
  let said = 0;
  const from = answer.body.getReader();
  for (;;) {
    const { done, value } = await from.read();
    if (done) break;
    parts.push(value);
    size += value.length;
    if (whole > 1e6 && performance.now() - said > 200) {
      said = performance.now();
      say(`Fetching the reader, once: ${mb(size)} of ${mb(whole)} MB\u2026`);
    }
  }
  const bytes = new Uint8Array(size);
  let at = 0;
  for (const p of parts) {
    bytes.set(p, at);
    at += p.length;
  }
  // a full disk or a private window: it is fetched again next time
  await kept?.put(url, new Response(bytes)).catch(() => {});
  return bytes;
}

self.onmessage = async ({ data: q }) => {
  const say = (fetching) => self.postMessage({ id: q.id, fetching });
  try {
    ready ??= begin();
    await ready;
    for (const f of q.files) {
      if (HAVE.has(f)) continue;
      ort.keep(f, await fetched(f, say));
      HAVE.add(f);
    }
    say('');
    self.postMessage({ id: q.id, answer: models_answer(q.question, q.pixels, q.width, q.height) });
  } catch (e) {
    self.postMessage({ id: q.id, error: 'Could not start the reader: ' + (e?.message ?? e) });
    // whatever stopped it, the next question tries from the beginning
    if (!HAVE.size) ready = undefined;
  }
};
