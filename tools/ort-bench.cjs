// Times the chart-element detector (RF-DETR) on each model runtime, in Electron's own Node:
//   ELECTRON_RUN_AS_NODE=1 npx electron tools/ort-bench.cjs [runs]
// One JSON line per runtime: wasm, native CPU, and the app's own choice after its GPU trial (ui/electron-ort.cjs).
'use strict'

const fs = require('fs')
const os = require('os')
const path = require('path')
const { decodePng } = require('../ui/electron-ocr-png.cjs')
const figdet = require('../ui/electron-figdet.cjs')
const { nativeRuntime, wasmRuntime } = require('../ui/electron-ort.cjs')

const RUNS = Number(process.argv[2] || 5)
const image = decodePng(fs.readFileSync(path.join(__dirname, '..', 'samples', 'xy-stress-strain.png')))
const base = { platform: process.platform, arch: process.arch, cpus: os.cpus().length, electron: process.versions.electron || null }
const median = (v) => v.slice().sort((a, b) => a - b)[Math.floor(v.length / 2)]
const log = (o) => console.log(JSON.stringify({ ...base, ...o }))

async function time(name, rt, afterFirst) {
  const t0 = performance.now()
  const models = await figdet.startDetector(rt)
  const startMs = performance.now() - t0
  let t = performance.now()
  const first = await figdet.detect(models, image)
  const firstMs = performance.now() - t
  if (afterFirst) await afterFirst()
  const ms = []
  for (let i = 0; i < RUNS; i++) {
    t = performance.now()
    await figdet.detect(models, image)
    ms.push(performance.now() - t)
  }
  log({ runtime: name, used: rt.describe(), startMs: Math.round(startMs), firstMs: Math.round(firstMs), medianMs: Math.round(median(ms)), found: first.detections.length })
}

async function main() {
  try {
    require('onnxruntime-node')
  } catch (e) {
    log({ runtime: 'native', error: `onnxruntime-node did not load: ${e.message.split('\n')[0]}` })
  }
  await time('wasm', wasmRuntime())
  const cpu = nativeRuntime(null)
  if (cpu) await time('native-cpu', cpu)
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'ort-bench-'))
  let done
  const trialDone = new Promise((r) => (done = r))
  const chosen = nativeRuntime(dir, { onTrialDone: done })
  if (chosen) await time('app-choice', chosen, () => Promise.race([trialDone, new Promise((r) => setTimeout(r, 120000))]))
}

main().then(
  () => process.exit(0),
  (e) => {
    log({ error: String(e && e.stack ? e.stack : e) })
    process.exit(1)
  }
)
