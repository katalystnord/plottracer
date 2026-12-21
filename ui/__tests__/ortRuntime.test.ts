/**
 * The model runtime chooses the GPU by measuring (ui/electron-ort.cjs, v2.9): a model answers on native CPU, then
 * one background trial on WebGPU decides. These cases drive it with a stand-in runtime whose providers take a set
 * time, so the decisions are tested without a GPU and without the 110 MB model.
 */
import { describe, expect, it } from 'vitest';
import { createRequire } from 'node:module';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const require = createRequire(import.meta.url);
type Session = { inputNames: string[]; outputNames: string[]; run(feeds: unknown): Promise<{ by: string }>; release(): Promise<void> };
type Runtime = { InferenceSession: { create(bytes: Uint8Array, opts?: object): Promise<Session> }; describe(): string };
const ortModule = require(path.join(import.meta.dirname, '..', 'electron-ort.cjs')) as {
  nativeRuntime(stateDir: string | null, o: { ort: object; gpuCreateMs?: number; onTrialDone?: () => void }): Runtime;
  makeRuntimes(stateDir: string | null, o: { native: Runtime | null; wasm: Runtime }): { start<T>(build: (rt: Runtime) => Promise<T>): Promise<T> };
};

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** A stand-in onnxruntime: each provider answers after its own delay; `gpuCreate: 'never'` is an adapter that hangs. */
function fakeOrt({ cpuMs, gpuMs, gpuWarmMs = gpuMs, gpuCreate = 'ok' }: { cpuMs: number; gpuMs: number; gpuWarmMs?: number; gpuCreate?: 'ok' | 'never' | 'fails' }) {
  const released: string[] = [];
  const session = (ep: string): Session => {
    let runs = 0;
    return {
      inputNames: ['x'],
      outputNames: ['y'],
      async run() {
        runs += 1;
        await sleep(ep === 'cpu' ? cpuMs : runs === 1 ? gpuWarmMs : gpuMs);
        return { by: ep };
      },
      async release() {
        released.push(ep);
      },
    };
  };
  const ort = {
    Tensor: class {},
    InferenceSession: {
      create: async (_bytes: Uint8Array, opts: { executionProviders: string[] }) => {
        const ep = opts.executionProviders[0]!;
        if (ep === 'webgpu' && gpuCreate === 'never') return new Promise<Session>(() => {});
        if (ep === 'webgpu' && gpuCreate === 'fails') throw new Error('no adapter');
        return session(ep);
      },
    },
  };
  return { ort, released };
}

function stateDir() {
  return fs.mkdtempSync(path.join(os.tmpdir(), 'ort-runtime-'));
}

/** A native runtime over `fake`, and a promise that settles when its first GPU trial is over. */
function runtimeWith(fake: ReturnType<typeof fakeOrt>, dir: string | null = stateDir(), gpuCreateMs = 2000) {
  let done!: () => void;
  const trialDone = new Promise<void>((r) => (done = r));
  const rt = ortModule.nativeRuntime(dir, { ort: fake.ort, gpuCreateMs, onTrialDone: done });
  return { rt, trialDone };
}

describe('the model runtime keeps the GPU only where it measured faster', () => {
  it('given a real GPU (warm run faster than CPU), later requests run on it and the CPU session is released', async () => {
    const fake = fakeOrt({ cpuMs: 60, gpuMs: 5, gpuWarmMs: 200 });
    const { rt, trialDone } = runtimeWith(fake);
    const s = await rt.InferenceSession.create(new Uint8Array());
    expect((await s.run({})).by, 'the first request is answered on CPU, not held back by the trial').toBe('cpu');
    await trialDone;
    expect((await s.run({})).by).toBe('webgpu');
    expect(fake.released).toEqual(['cpu']);
    expect(rt.describe()).toBe('native-webgpu');
  });

  it('given a software adapter (slower than CPU), the model stays on CPU and the GPU session is released', async () => {
    const fake = fakeOrt({ cpuMs: 20, gpuMs: 60, gpuWarmMs: 100 });
    const { rt, trialDone } = runtimeWith(fake);
    const s = await rt.InferenceSession.create(new Uint8Array());
    await s.run({});
    await trialDone;
    expect((await s.run({})).by).toBe('cpu');
    expect(fake.released).toEqual(['webgpu']);
    expect(rt.describe()).toBe('native-cpu');
  });

  it('given a GPU that is only a little faster, it is not worth switching for', async () => {
    const fake = fakeOrt({ cpuMs: 50, gpuMs: 45, gpuWarmMs: 60 });
    const { rt, trialDone } = runtimeWith(fake);
    const s = await rt.InferenceSession.create(new Uint8Array());
    await s.run({});
    await trialDone;
    expect((await s.run({})).by).toBe('cpu');
  });

  it('given an adapter request that never answers, the model stays on CPU once the bound passes', async () => {
    const fake = fakeOrt({ cpuMs: 10, gpuMs: 1, gpuCreate: 'never' });
    const { rt, trialDone } = runtimeWith(fake, stateDir(), 100);
    const s = await rt.InferenceSession.create(new Uint8Array());
    await s.run({});
    await trialDone;
    expect((await s.run({})).by).toBe('cpu');
  });

  it('given no adapter at all, the model stays on CPU', async () => {
    const fake = fakeOrt({ cpuMs: 10, gpuMs: 1, gpuCreate: 'fails' });
    const { rt, trialDone } = runtimeWith(fake);
    const s = await rt.InferenceSession.create(new Uint8Array());
    await s.run({});
    await trialDone;
    expect((await s.run({})).by).toBe('cpu');
  });

  it('given a GPU trial that was running when the app last died, the GPU is not tried again', async () => {
    const dir = stateDir();
    fs.writeFileSync(path.join(dir, 'gpu-trial-running'), '1');
    const fake = fakeOrt({ cpuMs: 60, gpuMs: 1 });
    const rt = ortModule.nativeRuntime(dir, { ort: fake.ort });
    const s = await rt.InferenceSession.create(new Uint8Array());
    await s.run({});
    await sleep(150);
    expect((await s.run({})).by).toBe('cpu');
    expect(fake.released).toEqual([]);
  });

  it('given a finished trial, its marker is gone, so the next start may use the GPU', async () => {
    const dir = stateDir();
    const fake = fakeOrt({ cpuMs: 60, gpuMs: 5 });
    const { rt, trialDone } = runtimeWith(fake, dir);
    const s = await rt.InferenceSession.create(new Uint8Array());
    await s.run({});
    await trialDone;
    expect(fs.existsSync(path.join(dir, 'gpu-trial-running'))).toBe(false);
  });

  it('given no folder for the marker (plain node), the GPU is not tried', async () => {
    const fake = fakeOrt({ cpuMs: 60, gpuMs: 1 });
    const rt = ortModule.nativeRuntime(null, { ort: fake.ort });
    const s = await rt.InferenceSession.create(new Uint8Array());
    await s.run({});
    await sleep(150);
    expect((await s.run({})).by).toBe('cpu');
  });

  it('given a model asked to stay on CPU (OCR), no trial runs', async () => {
    const fake = fakeOrt({ cpuMs: 60, gpuMs: 1 });
    const rt = ortModule.nativeRuntime(stateDir(), { ort: fake.ort });
    const s = await rt.InferenceSession.create(new Uint8Array(), { gpu: false });
    await s.run({});
    await sleep(150);
    expect((await s.run({})).by).toBe('cpu');
  });
});

describe('a native failure costs speed, never the feature', () => {
  const wasm: Runtime = { InferenceSession: { create: async () => ({}) as Session }, describe: () => 'wasm' };

  it('given no native runtime for this platform, models are built on wasm', async () => {
    const runtimes = ortModule.makeRuntimes(null, { native: null, wasm });
    expect(await runtimes.start(async (rt) => rt.describe())).toBe('wasm');
  });

  it('given a model the native runtime refuses, that model is built again on wasm', async () => {
    const native: Runtime = { InferenceSession: { create: async () => ({}) as Session }, describe: () => 'native-cpu' };
    const runtimes = ortModule.makeRuntimes(null, { native, wasm });
    const built = await runtimes.start(async (rt) => {
      if (rt === native) throw new Error('unsupported operator');
      return rt.describe();
    });
    expect(built).toBe('wasm');
  });
});
