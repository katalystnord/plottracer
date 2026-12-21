// The model runtime (v2.9): onnxruntime-node where it loads, onnxruntime-web's wasm where it does not.
//
// ⚑ WHY NATIVE. Measured (docs/v2.9-groundwork.md): the native CPU provider runs RF-DETR 4 to 6x faster than wasm
// on any CPU (5.4 s to 0.93 s on 2 cores), and a real GPU through its WebGPU provider makes it near-instant (51 ms).
// David approved it for v2.9, size accepted, 2026-12-20.
//
// ⚑⚑ THE GPU IS CHOSEN BY MEASURING, NOT BY ASKING. A software adapter (Mesa lavapipe, Windows WARP) is 25x SLOWER
// than native CPU on these models, and nothing the native library exposes says whether the adapter it got is
// hardware. Chromium's GPU status cannot say either: the app starts with disable-gpu. So a model that may use the
// GPU starts on native CPU, answers its first request there, and then runs that same input twice on WebGPU in the
// background; WebGPU is kept only if its second (warm) run beats the CPU run. On a software adapter it loses and is
// dropped; on a real GPU it wins and the CPU session is released.
//
// ⚑ Bounds, because a broken driver must not become a control that never comes back:
// - creating a WebGPU session (the adapter request) is bounded; past it, the GPU is off for this run of the app;
// - a trial whose warm-up run is far slower than the CPU run is rejected without a second run;
// - a marker file is written before a GPU trial and removed after it; if the app died during one (a driver crash
//   takes the whole process, since this is a thread), the next start finds the marker and stays off the GPU.
//
// PLOTTRACER_ORT=wasm|cpu|gpu forces one runtime (for comparisons and tests); unset, the chain above decides.
'use strict'

const fs = require('fs')
const path = require('path')

const GPU_CREATE_MS = 30000
// a warm-up (shader compilation included) slower than this many CPU runs cannot win: no second run
const WARMUP_LIMIT = 20
// WebGPU must beat the CPU clearly to be kept
const GPU_MUST_BE = 0.8

const forced = ['wasm', 'cpu', 'gpu'].includes(process.env.PLOTTRACER_ORT) ? process.env.PLOTTRACER_ORT : null

function bounded(promise, ms, what) {
  let timer = null
  return Promise.race([
    promise,
    new Promise((_, reject) => {
      timer = setTimeout(() => reject(new Error(`${what} did not answer within ${Math.round(ms / 1000)} s`)), ms)
    }),
  ]).finally(() => clearTimeout(timer))
}

const opts = (ep, given) => ({ graphOptimizationLevel: (given && given.graphOptimizationLevel) || 'all', executionProviders: [ep] })

/** The wasm runtime, as before v2.9: the last fallback. */
function wasmRuntime() {
  const ort = require('onnxruntime-web')
  return {
    name: 'wasm',
    ort,
    Tensor: ort.Tensor,
    InferenceSession: { create: (bytes, given) => ort.InferenceSession.create(bytes, opts('wasm', given)) },
    describe: () => 'wasm',
  }
}

/**
 * The native runtime, or null where onnxruntime-node does not load (no binary for this platform, a file a packaging
 * rule dropped). `stateDir` holds the GPU-trial marker; without one the GPU is not tried.
 */
function nativeRuntime(stateDir, { ort: given = null, gpuCreateMs = GPU_CREATE_MS, onTrialDone = null } = {}) {
  let ort = given
  if (!ort) {
    try {
      ort = require('onnxruntime-node')
    } catch {
      return null
    }
  }
  const marker = stateDir ? path.join(stateDir, 'gpu-trial-running') : null
  let gpuOff = forced === 'cpu' || (forced !== 'gpu' && (!marker || fs.existsSync(marker)))
  const used = new Set()

  async function createGpu(bytes, given) {
    if (gpuOff) return null
    try {
      return await bounded(ort.InferenceSession.create(bytes, opts('webgpu', given)), gpuCreateMs, 'The GPU')
    } catch {
      gpuOff = true
      return null
    }
  }

  /** A session that answers on CPU until a trial shows the GPU is faster. Same face as an InferenceSession. */
  async function createMeasured(bytes, given) {
    const cpu = await ort.InferenceSession.create(bytes, opts('cpu', given))
    if (forced === 'gpu') {
      const gpu = await ort.InferenceSession.create(bytes, opts('webgpu', given))
      await cpu.release()
      used.add('webgpu')
      return gpu
    }
    let current = cpu
    let trialStarted = gpuOff
    used.add('cpu')
    const trial = async (feeds, cpuMs) => {
      const gpu = await createGpu(bytes, given)
      if (!gpu) return
      let keep = false
      try {
        if (marker) fs.writeFileSync(marker, String(Date.now()))
        let t = performance.now()
        await gpu.run(feeds)
        const warmMs = performance.now() - t
        if (warmMs < WARMUP_LIMIT * cpuMs) {
          t = performance.now()
          await gpu.run(feeds)
          keep = performance.now() - t < GPU_MUST_BE * cpuMs
        }
      } catch {
        gpuOff = true
      } finally {
        if (marker) fs.rmSync(marker, { force: true })
      }
      if (keep) {
        current = gpu
        used.add('webgpu')
        await cpu.release().catch(() => {})
      } else {
        await gpu.release().catch(() => {})
      }
    }
    const runTrial = (feeds, cpuMs) =>
      trial(feeds, cpuMs)
        .catch(() => {})
        .finally(() => onTrialDone && onTrialDone())
    return {
      inputNames: cpu.inputNames,
      outputNames: cpu.outputNames,
      async run(feeds) {
        const t = performance.now()
        const out = await current.run(feeds)
        if (!trialStarted) {
          trialStarted = true
          // in the background: this request's answer is not held back by the trial
          void runTrial(feeds, performance.now() - t)
        }
        return out
      },
      release: () => current.release(),
    }
  }

  return {
    name: 'native',
    ort,
    Tensor: ort.Tensor,
    InferenceSession: {
      // `gpu: false` keeps a model on CPU: OCR, whose input shapes change from read to read, so a trial on one shape
      // says nothing about the next (WebGPU compiles per shape)
      create: (bytes, given) =>
        given && given.gpu === false ? ort.InferenceSession.create(bytes, opts('cpu', given)).then((s) => (used.add('cpu'), s)) : createMeasured(bytes, given),
    },
    describe: () => (used.has('webgpu') ? 'native-webgpu' : 'native-cpu'),
  }
}

/**
 * The runtime for this thread: native where it loads, wasm otherwise. `start(rt)` builds a model set with it; a
 * set the native runtime cannot build (a model it refuses) is built again on wasm, so a native failure costs speed,
 * never the feature.
 */
function makeRuntimes(stateDir, { native: nativeGiven, wasm: wasmGiven } = {}) {
  let native = forced === 'wasm' ? null : nativeGiven
  let wasm = wasmGiven || null
  const getNative = () => (native === undefined ? (native = nativeRuntime(stateDir)) : native)
  const getWasm = () => wasm || (wasm = wasmRuntime())
  return {
    async start(build) {
      const rt = getNative()
      if (rt) {
        try {
          return await build(rt)
        } catch {
          // falls through to wasm
        }
      }
      return build(getWasm())
    },
  }
}

module.exports = { makeRuntimes, nativeRuntime, wasmRuntime, GPU_CREATE_MS }
