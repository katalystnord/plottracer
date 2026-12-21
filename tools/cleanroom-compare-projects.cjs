/*
 * Black-box comparison of the project model (clean-room rewrite, step 3): load project files with the old and
 * new builds of core/plotData, save them again, and compare. Besides the files themselves, each file is mutated
 * at random (a field dropped, nulled, renumbered, retyped or duplicated) so damaged files are compared too.
 *
 * Usage: node tools/cleanroom-compare-projects.cjs <old-build-dir> <new-build-dir> <mutations-per-file> <file>...
 */
'use strict';
const fs = require('fs');
const path = require('path');
const { pathToFileURL } = require('url');

const [oldDir, newDir, perFileArg, ...files] = process.argv.slice(2);
const PER_FILE = Number(perFileArg || 500);

function rng(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Every path to a value inside a JSON document. */
function paths(node, at = []) {
  const out = [at];
  if (node && typeof node === 'object') for (const k of Object.keys(node)) out.push(...paths(node[k], [...at, k]));
  return out;
}

function mutate(doc, r) {
  const copy = JSON.parse(JSON.stringify(doc));
  const all = paths(copy).filter((p) => p.length > 0);
  const n = 1 + Math.floor(r() * 3);
  for (let i = 0; i < n && all.length; i++) {
    const p = all[Math.floor(r() * all.length)];
    let parent = copy;
    for (const k of p.slice(0, -1)) parent = parent?.[k];
    if (!parent || typeof parent !== 'object') continue;
    const key = p[p.length - 1];
    const v = parent[key];
    const choice = r();
    if (choice < 0.25) {
      if (Array.isArray(parent)) parent.splice(Number(key), 1);
      else delete parent[key];
    } else if (choice < 0.45) parent[key] = null;
    else if (choice < 0.65 && typeof v === 'number') parent[key] = [v * 2, -v, 0, NaN, v + 0.5][Math.floor(r() * 5)];
    else if (choice < 0.8) parent[key] = [String(v), 1, true, [], {}, 'x'][Math.floor(r() * 6)];
    else if (Array.isArray(v) && v.length) v.push(JSON.parse(JSON.stringify(v[0])));
    else parent[key] = undefined;
  }
  return copy;
}

const quiet = { log: console.log, error: console.error, warn: console.warn };

/** Both builds log their own complaints about damaged files; keep them out of the report. */
function silence(on) {
  for (const k of Object.keys(quiet)) console[k] = on ? () => {} : quiet[k];
}

function outcome(M, doc) {
  silence(true);
  try {
    return outcomeLoud(M, doc);
  } finally {
    silence(false);
  }
}

function outcomeLoud(M, doc) {
  try {
    const pd = new M.PlotData();
    const result = pd.deserialize(JSON.parse(JSON.stringify(doc)));
    let saved;
    try {
      saved = JSON.parse(JSON.stringify(pd.serialize()));
    } catch (e) {
      saved = 'save threw ' + (e && e.constructor ? e.constructor.name : e);
    }
    // Which axes calibrated: after a refusal only isCalibrated() is specified (docs/cleanroom/differences.md).
    const calibrated = pd.getAxesColl().map((ax) => ax.isCalibrated());
    return { loaded: JSON.parse(JSON.stringify(result ?? null)), saved, calibrated };
  } catch (e) {
    return { loadThrew: e && e.constructor ? e.constructor.name : String(e) };
  }
}

async function main() {
  const O = await import(pathToFileURL(path.resolve(oldDir, 'core/plotData.js')).href);
  const N = await import(pathToFileURL(path.resolve(newDir, 'core/plotData.js')).href);
  const summary = [];
  for (const file of files) {
    const raw = JSON.parse(fs.readFileSync(file, 'utf8'));
    // A saved PlotTracer project wraps the model in { plotData }; WPD files are the model itself.
    const doc = raw.plotData ?? raw;
    const r = rng(file.length * 7919);
    const s = { file, cases: 0, same: 0, differ: 0, examples: [] };
    for (let i = 0; i <= PER_FILE; i++) {
      const d = i === 0 ? doc : mutate(doc, r);
      const a = JSON.stringify(outcome(O, d));
      const b = JSON.stringify(outcome(N, d));
      s.cases++;
      if (a === b) s.same++;
      else {
        s.differ++;
        if (s.examples.length < Number(process.env.EXAMPLES || 5)) s.examples.push({ case: i, input: i === 0 ? '(the file itself)' : d, old: JSON.parse(a), new: JSON.parse(b) });
      }
    }
    summary.push(s);
  }
  process.stdout.write(JSON.stringify(summary, null, 1) + '\n');
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
