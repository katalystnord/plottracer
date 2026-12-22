/**
 * Golden scripts for engine/calibrationSession.ts. The session is stateful, so a case is a SCRIPT: a graph type and
 * a list of public-method calls. The generator replays it on a real TypeScript session and records, after every
 * call, what it returned and an observation of the whole session (its undo snapshot, which carries every dataset
 * through the project model's serializer, plus the walk's and the table's getters). The Rust replays the same
 * script and must match after every step.
 *
 * Where the scripts come from:
 *  1. RECORDED from the repository's own tests: every engine test that drives a CalibrationSession is run here with
 *     the session's methods wrapped, so each session the tests build yields the calls they made, in order. A call
 *     whose arguments are not plain data (an image, an axes object, a callback) ends that session's script, as does
 *     a session built from a config that is not one of the declared graph types.
 *  2. SEEDED random walks on every graph type in ALL_AXES_TYPE_CONFIGS (clicks, typed values from per-type pools,
 *     options, reuse, chosen steps, repeats, series management, undo restores).
 * Only the methods the Rust port supports so far are replayed (SUPPORTED); a script is cut at its first other call.
 *
 * Dates are read in the process's zone and a bare time on today's date, so this runs in UTC at a fixed "now":
 *   TZ=UTC npx vitest run --config rust/golden/vitest.golden.config.ts rust/golden/gen/engine_calibration_session.gen.ts
 */
import { afterAll, vi } from 'vitest';
import { readdirSync } from 'node:fs';
import path from 'node:path';
import { CalibrationSession, ALL_AXES_TYPE_CONFIGS } from '../../../engine/calibrationSession';
import type { AxesTypeConfig, CalibratedAxes } from '../../../engine/calibrationSession';
import { Golden, encode, rng } from './_golden';

const NOW = Date.UTC(2024, 2, 5, 12);

/** The public methods the Rust replays. Grows area by area. */
const SUPPORTED = new Set<string>([
  // construction, config, the walk
  'getSteps', 'getRepeatCount', 'addRepeat', 'removeRepeat', 'getOptions', 'setOption', 'setImageHeight',
  'getCalibrationInputs', 'adoptCalibration', 'showsLastCalibration', 'isCalibrated', 'getCurrentStep',
  'getStepIndex', 'getPlacedPoints', 'getPendingPixel', 'getCalibrationError', 'getGlobalFieldValues',
  'setGlobalFieldValue', 'handleCalibrationClick', 'isStepChosen', 'chooseStep', 'getReusableSteps',
  'reuseStepPixel', 'withdrawReusedPixels', 'confirmCalibrationValues', 'runCalibration', 'setSpokeName',
  'setCalibrationValues', 'updateCalibPointPixel',
  // category ticks (calibration half)
  'supportsCategoryTicks', 'setCategoryCount', 'markCategories', 'setCategoryTickConvention', 'moveCategoryTick',
  'applyDetectedCategoryTicks',
  // layers
  'getNotDataRegions', 'setNotDataRegions', 'getLegendRegion', 'setLegendRegion', 'moveNotDataRegionCorner',
  'getDataArea', 'setDataArea', 'moveDataAreaCorner',
  // series management
  'seriesWithReadings', 'setActiveDataset', 'addDataset', 'datasetNameError', 'removeDataset', 'renameDataset',
  'giveBackName', 'setDatasetColor', 'getDatasetCount', 'getActiveDatasetIndex', 'getDatasetInfos', 'getDataPoints',
  // reset, undo
  'reset', 'captureState', 'restoreState',
]);

/** Every method the recorder watches: the supported ones plus the ones not yet ported (so a script is cut there,
 * rather than silently missing a call that changed the state). */
/** The TypeScript's private methods: called from inside, never part of a script. */
const PRIVATE = new Set('activeEntry addCapTo adoptTickClicks afterPlacing anyPointLabels applyAxesDerivedSlots applyCalibratedCategoryAxis buildDatasetEntry candleSampleWidth capRoleInTuples capturedAsCorners categoryCoordOf categoryDirection categoryFrameFor categoryIndexOfTuple categoryPositionOfTuple chainToNextTuple completeValuelessStep computeSlotCursorFor dataOf datasetAt dataValuesOf datumCount discardTuple dropAxislessPoints endColumnOrder errorAnchorFor errorBaseWord errorCarrierSlots errorRowsByTuple fixPendingExplodedAfterTupleRemoval freeDatasetName hasGivenName isCandleRising isFoundLine isHistogramBinShape liveSpokeStepKey loseCalibration orderTupleSlotsByValue otherDatasetNames ownSlots pieceName placeErrorCap positionFrameKind problemWith rebuildInterpolation registerCategoryIndexMetadataKey registerLabelMetadataKey registerRoleMetadataKey removeErrorCapsForDatum removeLinePointsWhere renumberGivenNames rideStackAbove roundErrorAt setSectorApex setSuppliedDims snapToRim snapToSpoke spokeIndexOfPoint stackBaseFor stackedFarCornerOf stackedNearOf stackedRideContext stackedTopOf suppliedDimsAt switchActiveDataset tupleCentresAlong tupleIndexAtDatum tuplePositionSpan usesCategoryAxis wantsAutoCategoryPrefill writeLinePoints writeTupleCategoryIndex'.split(' '));
const PUBLIC = Object.getOwnPropertyNames(CalibrationSession.prototype).filter((n) => n !== 'constructor' && !PRIVATE.has(n));

type Op = [string, ...unknown[]];
interface Script {
  type: string;
  ops: Op[];
}

const configId = (c: unknown): string | null => {
  const hit = ALL_AXES_TYPE_CONFIGS.find((x) => x === c);
  return hit ? hit.id : null;
};

/** Plain data only: numbers, strings, booleans, null, arrays and plain objects of those. */
function plain(v: unknown, depth = 0): boolean {
  if (depth > 12) return false;
  if (v === null || v === undefined) return true;
  const t = typeof v;
  if (t === 'number' || t === 'string' || t === 'boolean') return true;
  if (Array.isArray(v)) return v.every((x) => plain(x, depth + 1));
  if (t === 'object' && Object.getPrototypeOf(v) === Object.prototype) return Object.values(v as object).every((x) => plain(x, depth + 1));
  return false;
}

// ---------------------------------------------------------------------------------------------------------------
// 1. Recording the tests' sessions
// ---------------------------------------------------------------------------------------------------------------

const recorded: Script[] = [];
const live = new WeakMap<object, { script: Script; open: boolean; snaps: Map<object, number> }>();
let depth = 0;

const proto = CalibrationSession.prototype as unknown as Record<string, (...a: unknown[]) => unknown>;
const originals: Record<string, (...a: unknown[]) => unknown> = {};
for (const name of PUBLIC) {
  const desc = Object.getOwnPropertyDescriptor(proto, name);
  if (!desc || typeof desc.value !== 'function') continue;
  originals[name] = desc.value;
  proto[name] = function (this: object, ...args: unknown[]) {
    if (depth === 0) note(this, name, args);
    depth++;
    try {
      const out = originals[name]!.apply(this, args);
      if (depth === 1 && name === 'captureState') {
        const rec = live.get(this);
        if (rec && rec.open && out && typeof out === 'object') rec.snaps.set(out, rec.script.ops.length - 1);
      }
      return out;
    } finally {
      depth--;
    }
  };
}

function note(session: object, name: string, args: unknown[]): void {
  let rec = live.get(session);
  if (!rec) {
    const id = configId(originals.getConfig!.call(session));
    rec = { script: { type: id ?? '', ops: [] }, open: id !== null, snaps: new Map() };
    live.set(session, rec);
    if (id !== null) recorded.push(rec.script);
  }
  if (!rec.open) return;
  if (name === 'restoreState') {
    const at = rec.snaps.get(args[0] as object);
    if (at === undefined) {
      rec.open = false;
      return;
    }
    rec.script.ops.push([name, { __snap__: at }]);
    return;
  }
  if (!args.every((a) => plain(a))) {
    rec.open = false;
    return;
  }
  rec.script.ops.push([name, ...(JSON.parse(JSON.stringify(args, (_k, v) => (v === undefined ? '__undefined__' : v))) as unknown[])]);
}

const testDir = path.resolve(__dirname, '../../../engine/__tests__');
const testFiles = readdirSync(testDir)
  .filter((f) => f.endsWith('.test.ts'))
  .filter((f) => !/ocr|Corpus|RealPng|realFigure|RealFigure/i.test(f))
  .sort();
for (const f of testFiles) {
  const text = (await import('node:fs')).readFileSync(path.join(testDir, f), 'utf8');
  if (!text.includes('CalibrationSession')) continue;
  try {
    await import(path.join(testDir, f));
  } catch {
    /* a test file that cannot be loaded here contributes nothing */
  }
}

// ---------------------------------------------------------------------------------------------------------------
// 2. Seeded walks on every graph type
// ---------------------------------------------------------------------------------------------------------------

const VALUE_POOL = ['0', '1', '10', '100', '-5', '2.5', '1e3', '', ' 7 ', 'abc', '45', '90', '360', '3', '4', '5', '0.5', '12:30', '2020-01-01'];

function seededScripts(): Script[] {
  const out: Script[] = [];
  const r = rng(4217);
  const pick = <T>(xs: readonly T[]): T => xs[Math.floor(r() * xs.length)]!;
  const pix = () => Math.round(r() * 600 * 4) / 4;
  for (const config of ALL_AXES_TYPE_CONFIGS) {
    for (let k = 0; k < 14; k++) {
      // a probe session decides which calls are valid at each step; the script records them
      const probe = new CalibrationSession(config as AxesTypeConfig<CalibratedAxes>);
      const ops: Op[] = [];
      const run = (op: Op) => {
        ops.push(op);
        if (op[0] === 'restoreState') {
          const snap = snaps.get((op[1] as { __snap__: number }).__snap__);
          if (snap) probe.restoreState(snap);
          return;
        }
        const out = (probe as unknown as Record<string, (...a: unknown[]) => unknown>)[op[0]]!(...op.slice(1));
        if (op[0] === 'captureState') snaps.set(ops.length - 1, out as never);
      };
      const snaps = new Map<number, ReturnType<CalibrationSession<CalibratedAxes>['captureState']>>();
      const length = 10 + Math.floor(r() * 50);
      const opts = config.options ?? [];
      for (let i = 0; i < length; i++) {
        const x = r();
        const step = probe.getCurrentStep();
        const pending = probe.getPendingPixel();
        if (pending && step && x < 0.75) {
          // mostly a good value, sometimes an odd one
          const vals = step.valueFields.map((vf, fi) => (r() < 0.75 ? String(goodValue(config.id, step.key, fi, vf.field)) : pick(VALUE_POOL)));
          run(['confirmCalibrationValues', r() < 0.05 ? vals.slice(1) : vals]);
        } else if (step && x < 0.6) {
          run(['handleCalibrationClick', pix(), pix()]);
        } else if (!step && !probe.isCalibrated() && x < 0.7) {
          run(['runCalibration']);
        } else if (x < 0.66 && opts.length > 0) {
          const o = pick(opts);
          const v = o.kind === 'checkbox' ? (r() < 0.5 ? 'true' : 'false') : o.kind === 'choice' ? pick(o.choices!.map((c) => c.value)) : pick(VALUE_POOL);
          run(['setOption', o.key, v]);
        } else if (x < 0.7 && config.globalFields.length > 0) {
          run(['setGlobalFieldValue', pick(config.globalFields).key, pick(VALUE_POOL)]);
        } else if (x < 0.74) {
          const steps = probe.getSteps();
          if (steps.length) run(['chooseStep', r() < 0.9 ? pick(steps).key : 'nope']);
        } else if (x < 0.77) {
          const reusable = probe.getReusableSteps();
          run(['reuseStepPixel', reusable.length && r() < 0.8 ? pick(reusable).key : pick(probe.getSteps()).key, r() < 0.5]);
        } else if (x < 0.79) {
          run(['withdrawReusedPixels']);
        } else if (x < 0.82) {
          const placed = Object.keys(probe.getPlacedPoints());
          if (placed.length) run(['updateCalibPointPixel', pick(placed), pix(), pix()]);
        } else if (x < 0.85) {
          const placed = Object.keys(probe.getPlacedPoints());
          const key = placed.length ? pick(placed) : 'x1';
          const st = probe.getSteps().find((s) => s.key === key);
          const n = st ? st.valueFields.length : 1;
          run(['setCalibrationValues', key, Array.from({ length: n }, (_, fi) => (r() < 0.6 && st ? String(goodValue(config.id, key, fi, st.valueFields[fi]!.field)) : pick(VALUE_POOL)))]);
        } else if (x < 0.87) {
          run([r() < 0.5 ? 'addRepeat' : 'removeRepeat']);
        } else if (x < 0.89) {
          run(['captureState']);
        } else if (x < 0.91 && snaps.size > 0) {
          run(['restoreState', { __snap__: pick([...snaps.keys()]) }]);
        } else if (x < 0.93) {
          const y = r();
          if (y < 0.4) run(['addDataset', ...(r() < 0.5 ? [] : [pick(['Series 1', 'A', ' A ', 'Series 3', ''])])]);
          else if (y < 0.6) run(['removeDataset', Math.floor(r() * 4) - 1]);
          else if (y < 0.8) run(['renameDataset', Math.floor(r() * 3), pick(['B', 'Series 2', '', ' B ', 'Line 4'])]);
          else if (y < 0.9) run(['setActiveDataset', Math.floor(r() * 4) - 1]);
          else run(['giveBackName', Math.floor(r() * 3), r() < 0.5 ? {} : { relationsStay: true }]);
        } else if (x < 0.95) {
          const y = r();
          if (y < 0.3) run(['setDataArea', { x: pix(), y: pix(), width: pix() - 100, height: pix() - 100 }]);
          else if (y < 0.5) run(['moveDataAreaCorner', pick(['tl', 'tr', 'br', 'bl']), pix(), pix()]);
          else if (y < 0.7) run(['setLegendRegion', { x: pix(), y: pix(), width: pix() / 4, height: pix() / 4 }]);
          else if (y < 0.85) run(['setNotDataRegions', [{ x: pix(), y: pix(), width: pix() / 4 - 20, height: pix() / 4 }, { x: 1, y: 2, width: 3, height: 4, kind: 'legend' }]]);
          else run(['moveNotDataRegionCorner', Math.floor(r() * 3), pick(['tl', 'tr', 'br', 'bl']), pix(), pix()]);
        } else if (x < 0.96) {
          run(['setImageHeight', pick([0, 480, 600])]);
        } else if (x < 0.98 && probe.supportsCategoryTicks()) {
          const y = r();
          if (y < 0.3) run(['setCategoryTickConvention', pick(['centred', 'edge', 'edge', 'boundaries'])]);
          else if (y < 0.5) run(['setCategoryCount', pick([0, 1, 3, 5, 2.5])]);
          else if (y < 0.7) run(['markCategories']);
          else if (y < 0.85) run(['moveCategoryTick', Math.floor(r() * 5), { x: pix(), y: pix() }]);
          else run(['applyDetectedCategoryTicks', [0, 0.3, 0.6, 1].slice(0, Math.floor(r() * 5))]);
        } else if (x < 0.99) {
          run(['reset']);
        } else {
          run(['getCalibrationInputs']);
        }
      }
      out.push({ type: config.id, ops });
    }
  }
  return out;
}

/** A plausible value for a step's field, so most walks calibrate. */
function goodValue(type: string, key: string, fi: number, field: string): string {
  const n = Number(key.replace(/\D/g, '')) || 1;
  if (type === 'polar') return fi === 0 ? String(n * 5) : String(n * 30);
  if (type === 'circularChartRecorder') return fi === 0 ? '12:00' : String(n * 10);
  if (type === 'pie') return String(n * 25);
  if (type === 'spider') return field === 'dz' ? `Axis ${n}` : String(n * 10);
  if (/^c\d|count|cat/i.test(key) || field === 'dz') return String(3 + (n % 3));
  return String((n - 1) * 10);
}

// ---------------------------------------------------------------------------------------------------------------
// Replaying a script on a fresh session
// ---------------------------------------------------------------------------------------------------------------

function observe(s: CalibrationSession<CalibratedAxes>): unknown {
  return {
    state: s.captureState(),
    si: s.getStepIndex(),
    cur: s.getCurrentStep()?.key ?? null,
    cal: s.isCalibrated(),
    chosen: s.isStepChosen(),
    last: s.showsLastCalibration(),
    reuse: s.getReusableSteps().map((st) => st.key),
    pts: s.getDataPoints(),
    infos: s.getDatasetInfos(),
  };
}

/** `{ state: { placed, ... }, si, ... }` as `{ "state.placed": json, ..., "si": json }`. */
function flatten(obs: Record<string, unknown>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(obs)) {
    if (k === 'state' && v && typeof v === 'object') for (const [k2, v2] of Object.entries(v)) out[`state.${k2}`] = JSON.stringify(v2);
    else out[k] = JSON.stringify(v);
  }
  return out;
}

function replay(script: Script): { ops: Op[]; steps: unknown[] } | null {
  const config = ALL_AXES_TYPE_CONFIGS.find((c) => c.id === script.type)!;
  const s = new CalibrationSession(config as AxesTypeConfig<CalibratedAxes>);
  const snaps = new Map<number, unknown>();
  const ops: Op[] = [];
  const steps: unknown[] = [];
  let prev: Record<string, string> = {};
  for (const op of script.ops) {
    const [name, ...rawArgs] = op;
    if (!SUPPORTED.has(name)) break;
    const args = rawArgs.map((a) => (a === '__undefined__' ? undefined : a));
    let ret: unknown;
    try {
      if (name === 'restoreState') {
        const snap = snaps.get((args[0] as { __snap__: number }).__snap__);
        if (snap === undefined) break;
        s.restoreState(structuredClone(snap) as never);
        ret = undefined;
      } else {
        ret = (s as unknown as Record<string, (...a: unknown[]) => unknown>)[name]!(...args);
        if (name === 'captureState') snaps.set(ops.length, structuredClone(ret));
      }
    } catch (e) {
      ret = { __throws__: e instanceof Error ? e.message : String(e) };
    }
    ops.push(op);
    // only what CHANGED since the previous step, at the observation's second level (the Rust compares the same way)
    const flat = flatten(encode(observe(s)) as Record<string, unknown>);
    const delta: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(flat)) if (prev[k] !== v) delta[k] = JSON.parse(v);
    for (const k of Object.keys(prev)) if (!(k in flat)) delta[k] = '__gone__';
    steps.push({ ret: encode(ret), obs: delta });
    prev = flat;
  }
  return ops.length ? { ops, steps } : null;
}

afterAll(() => {
  if (process.env.TZ !== 'UTC') throw new Error(`run with TZ=UTC (got "${process.env.TZ}")`);
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  const g = new Golden('engine_calibration_session');
  const kept: { type: string; ops: Op[]; steps: unknown[]; key: string }[] = [];
  for (const script of [...recorded, ...seededScripts()]) {
    if (!script.type || script.ops.length === 0) continue;
    const r = replay(script);
    if (r) kept.push({ type: script.type, ...r, key: JSON.stringify(r.ops) });
  }
  // a script that is a prefix of another of its type adds nothing: the longer one replays the same steps
  kept.sort((a, b) => b.ops.length - a.ops.length);
  const out: typeof kept = [];
  for (const k of kept) {
    const prefix = k.key.slice(0, -1);
    if (out.some((o) => o.type === k.type && (o.key === k.key || o.key.startsWith(prefix + ',')))) continue;
    out.push(k);
  }
  for (const k of out) g.cases.push({ fn: 'script', input: { type: k.type, ops: k.ops }, output: k.steps });
  g.write();
  vi.useRealTimers();
});
