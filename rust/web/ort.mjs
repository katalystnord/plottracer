// ONNX Runtime's browser build, called without waiting: its processor-only build answers at once, and the reader that
// calls it is ordinary Rust that cannot wait for a promise. Runs in the models' worker, never on the page.
let m = null;

function why(what) {
  const s = m.stackSave();
  const p = m.stackAlloc(8);
  m._OrtGetLastError(p, p + 4);
  const text = m.getValue(p + 4, '*') ? m.UTF8ToString(m.getValue(p + 4, '*')) : '';
  m.stackRestore(s);
  return new Error(text || what);
}

/** Start the runtime. `threads` above 1 needs a page that is cross-origin isolated. */
export async function start(factory, options, threads) {
  if (m) return;
  const made = await factory({ numThreads: threads, ...options });
  m = made;
  if (m._OrtInit(threads, 3) !== 0) throw why('the runtime did not start');
}

const FILES = new Map();

/** Keep a fetched file until the reader asks for it. */
export function keep(name, bytes) {
  FILES.set(name, bytes);
}

/** A kept file's text. */
export function text(name) {
  const bytes = FILES.get(name);
  if (!bytes) throw new Error('it was not fetched');
  return new TextDecoder().decode(bytes);
}

export function load(name) {
  const bytes = FILES.get(name);
  if (!bytes) throw new Error('it was not fetched');
  // the runtime has its own copy of the bytes; asked for again, it is the same model
  if (bytes instanceof Uint8Array) FILES.set(name, create(bytes));
  return FILES.get(name);
}

function create(bytes) {
  const at = m._malloc(bytes.length);
  if (!at) throw new Error('not enough memory for the model');
  m.HEAPU8.set(bytes, at);
  const options = m._OrtCreateSessionOptions(99, false, false, 0, false, 0, 0, 3, 0, 0);
  try {
    const session = m._OrtCreateSession(at, bytes.length, options);
    if (typeof session !== 'number') throw new Error('this build of the runtime does not answer at once');
    if (session === 0) throw why('it could not be read');
    return describe(session);
  } finally {
    m._OrtReleaseSessionOptions(options);
    m._free(at);
  }
}

function describe(session) {
  const s = m.stackSave();
  const p = m.stackAlloc(8);
  m._OrtGetInputOutputCount(session, p, p + 4);
  const inputs = m.getValue(p, 'i32');
  const outputs = m.getValue(p + 4, 'i32');
  const names = [];
  for (let i = 0; i < inputs + outputs; i++) {
    if (m._OrtGetInputOutputMetadata(session, i, p, p + 4) !== 0) throw why('its inputs could not be read');
    names.push(m.getValue(p, '*'));
    m._OrtFree(m.getValue(p + 4, '*'));
  }
  m.stackRestore(s);
  return { session, input: names[0], outputs: names.slice(inputs), names: names.slice(inputs).map((n) => m.UTF8ToString(n)) };
}

/** One run: [{ name, dims, data }], the outputs that are numbers. */
export function run(model, dims, input) {
  const data = m._malloc(input.length * 4);
  if (!data) throw new Error('not enough memory for the figure');
  new Float32Array(m.HEAPU8.buffer, data, input.length).set(input);
  const s = m.stackSave();
  const n = model.outputs.length;
  const shape = m.stackAlloc(4 * dims.length);
  dims.forEach((d, i) => m.setValue(shape + 4 * i, d, 'i32'));
  const tensor = m._OrtCreateTensor(1, data, input.length * 4, shape, dims.length, 1);
  const options = m._OrtCreateRunOptions(3, 0, false, 0);
  const list = (values) => {
    const at = m.stackAlloc(4 * values.length);
    values.forEach((v, i) => m.setValue(at + 4 * i, v, '*'));
    return at;
  };
  const outs = list(model.outputs.map(() => 0));
  try {
    if (!tensor) throw why('the input was refused');
    const code = m._OrtRun(model.session, list([model.input]), list([tensor]), 1, list(model.outputs), n, outs, options);
    if (typeof code !== 'number') throw new Error('this build of the runtime does not answer at once');
    if (code !== 0) throw why('the model did not run');
    return model.names.flatMap((name, i) => {
      const t = m.getValue(outs + 4 * i, '*');
      const p = m.stackAlloc(16);
      if (m._OrtGetTensorData(t, p, p + 4, p + 8, p + 12) !== 0) throw why('its answer could not be read');
      const [type, at, sizes, rank] = [0, 4, 8, 12].map((o) => m.getValue(p + o, 'i32') >>> 0);
      const d = Array.from({ length: rank }, (_, k) => m.getValue(sizes + 4 * k, 'i32'));
      m._OrtFree(sizes);
      return type === 1 ? [{ name, dims: d, data: new Float32Array(m.HEAPU8.buffer, at, d.reduce((a, b) => a * b, 1)).slice() }] : [];
    });
  } finally {
    for (let i = 0; i < n; i++) {
      const t = m.getValue(outs + 4 * i, '*');
      if (t) m._OrtReleaseTensor(t);
    }
    if (tensor) m._OrtReleaseTensor(tensor);
    m._OrtReleaseRunOptions(options);
    m.stackRestore(s);
    m._free(data);
  }
}
