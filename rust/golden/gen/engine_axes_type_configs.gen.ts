import { test, vi } from 'vitest';
import { Calibration } from '../../../core/calibration';
import {
  ALL_AXES_TYPE_CONFIGS,
  BAR_AXES_CONFIG,
  STACKED_AXES_CONFIG,
  calibrationCompatible,
  checkGuards,
  commonOriginPairs,
  commonOriginReuse,
  defaultOptionValues,
  mustDiffer,
  optionBool,
  type AxesTypeConfig,
  type CalibStepInfo,
  type CalibratedAxes,
  type DataPointView,
} from '../../../engine/axesTypeConfigs';
import { Golden, rng } from './_golden';

/**
 * The graph-type declarations: every config's whole observable object (functions left out), and every function-valued
 * field called on seeded calibrations (biased toward the refusals) and on realistic ones that calibrate.
 *
 * Dates are read in the process's zone and a bare time on today's date, so this runs in UTC at a fixed "now":
 *
 *   TZ=UTC npx vitest run --config rust/golden/vitest.golden.config.ts rust/golden/gen/engine_axes_type_configs.gen.ts
 */
const NOW = Date.UTC(2024, 2, 5, 12);

type Slot = number | string | null;
type Pt = [number, number, Slot, Slot, Slot];
const slot = (v: Slot): unknown => (typeof v === 'number' ? { n: v } : v);

function makeCal(dims: number, pts: Pt[]): Calibration {
  const cal = new Calibration(dims);
  for (const [px, py, dx, dy, dz] of pts) cal.addPoint(px, py, dx as string, dy as string, dz as string);
  return cal;
}
function calOut(cal: Calibration): unknown {
  const out: unknown[] = [];
  for (let i = 0; i < cal.getCount(); i++) {
    const p = cal.getPoint(i)!;
    out.push([p.px, p.py, slot((p.dx ?? null) as Slot), slot((p.dy ?? null) as Slot), slot(((p as { dz?: Slot }).dz ?? null) as Slot)]);
  }
  return out;
}

const PROBES: [number, number][] = [[0, 0], [120, 380], [333.5, 210.25], [480, 60], [-40, 700]];

test('golden: engine/axes_type_configs', () => {
  if (process.env.TZ !== 'UTC') throw new Error(`run with TZ=UTC (got "${process.env.TZ}")`);
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  const g = new Golden('engine_axes_type_configs');
  const r = rng(4359);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: readonly T[]): T => xs[int(xs.length)]!;
  const configs = ALL_AXES_TYPE_CONFIGS as readonly AxesTypeConfig<CalibratedAxes>[];
  const byId = (id: string) => configs.find((c) => c.id === id)!;

  try {
    // --- the declarations themselves -------------------------------------------------------------------
    for (const c of configs) {
      g.add('config', { id: c.id }, () => c);
      g.add('defaultOptionValues', { id: c.id }, () => defaultOptionValues(c));
      g.add('commonOriginPairs', { id: c.id }, () => commonOriginPairs(c));
      const keys = [...c.fixedSteps.map((s) => s.key), 'k1', 'nope'];
      for (const a of keys) for (const b of keys) g.add('mustDiffer', { id: c.id, a, b }, () => mustDiffer(c, a, b));
      for (const d of configs) g.add('calibrationCompatible', { a: c.id, b: d.id }, () => calibrationCompatible(c, d));
      // commonOriginReuse over every next step, placement and reshaped target
      const stepKeys = [undefined, ...c.fixedSteps.map((s) => s.key)];
      for (const enabled of [true, false]) {
        for (const next of stepKeys) {
          for (const placedSet of [[], ['x1'], ['x1', 'y1'], c.fixedSteps.map((s) => s.key)]) {
            const placed = Object.fromEntries(placedSet.map((k) => [k, { px: 1, py: 2 }]));
            for (const fields of [undefined, 0, 1, 2]) {
              const toStep = fields === undefined ? undefined : { valueFields: Array.from({ length: fields }, (_, i) => ({ key: `f${i}`, label: 'L', field: 'dx' as const })) };
              g.add('commonOriginReuse', { id: c.id, enabled, next: next ?? null, placed: placedSet, fields: fields ?? null }, () =>
                commonOriginReuse(c, enabled, next, placed, toStep)
              );
            }
          }
        }
      }
    }

    for (const key of ['isLogX', 'isCircular', 'nope']) {
      for (const v of ['true', 'false', 'True', '']) {
        g.add('optionBool', { options: { [key]: v }, key: 'isLogX' }, () => optionBool({ [key]: v }, 'isLogX'));
      }
    }

    // --- stepsForOptions, every combination of the options it reads ------------------------------------
    const combos = (keys: string[]) =>
      Array.from({ length: 1 << keys.length }, (_, m) => Object.fromEntries(keys.map((k, i) => [k, String(!!(m & (1 << i)))])));
    const reshapers: [string, string[]][] = [
      ['contour', ['hasColourKey', 'isLogLevel']],
      ['heatmap', ['xIsCategory', 'yIsCategory', 'xTicksCentred', 'yTicksCentred', 'isLogValue']],
      ['polar', ['isCircular', 'isLogR', 'isDegrees']],
    ];
    for (const [id, keys] of reshapers) {
      const c = byId(id);
      for (const options of combos(keys)) g.add('stepsForOptions', { id, options }, () => c.stepsForOptions!(c.fixedSteps, options));
    }

    // --- seeded calibrations, per type -----------------------------------------------------------------
    const j = (s: number) => (r() - 0.5) * s;
    const badValue = (): Slot => pick(['', ' ', 'abc', '0', '-5', '1e3', '2020-01-01', '12:30', ' 7 ', NaN, Infinity, 0, -1, 1, 100, 2.5, null, '[1,2]']);
    const num = (lo: number, hi: number) => Math.round((lo + r() * (hi - lo)) * 100) / 100;
    const val = (good: () => Slot): Slot => (r() < 0.1 ? badValue() : good());

    const realistic = (id: string): { dims: number; pts: Pt[]; globals: Record<string, string> } => {
      switch (id) {
        case 'xy':
        case 'histogram':
        case 'contour': {
          const rot = r() < 0.3 ? j(30) : 0;
          const pts: Pt[] = [
            [100 + j(4), 400 + rot, val(() => pick([0, 1, 10, '0', 0.5])), null, null],
            [500 + j(4), 400 - rot, val(() => pick([10, 100, '1000', 4])), null, null],
            [100 + rot, 400 + j(4), null, val(() => pick([0, 1, '1', -2])), null],
            [100 - rot, 50 + j(4), null, val(() => pick([50, 100, '1e4', 8])), null],
          ];
          if (id === 'contour' && r() < 0.7) {
            pts.push([600, 80 + j(4), null, null, null], [620 + j(6), 300 + j(6), null, null, null]);
            pts.push([610, 100 + j(30), null, val(() => pick([0, 1, 10])), null], [610, 250 + j(30), null, val(() => pick([5, 100, 1])), null]);
          }
          return { dims: 2, pts, globals: {} };
        }
        case 'heatmap': {
          const count = (): Slot => val(() => pick(['5', '3', '1', '2', '', '0', '2.5', 4]));
          const pts: Pt[] = [
            [100 + j(4), 400, val(() => pick([0, 1, '10'])), null, null],
            [500 + j(4), 400, val(() => pick([10, 100, '50'])), null, count()],
            [100, 400 + j(4), null, val(() => pick([0, 1, '2'])), null],
            [100, 60 + j(4), null, val(() => pick([10, 100, '8'])), count()],
          ];
          if (r() < 0.8) {
            const horizontal = r() < 0.5;
            pts.push([540, 80, null, null, null]);
            pts.push(horizontal ? [700 + j(4), 100 + j(8), null, null, null] : [560 + j(8), 380 + j(4), null, null, null]);
            pts.push([550, 120, null, val(() => pick([0, 1, 10, '0'])), null], [550, 300, null, val(() => pick([10, 100, 1, '1000'])), null]);
          }
          return { dims: 3, pts, globals: {} };
        }
        case 'bar':
        case 'stacked':
        case 'span':
        case 'boxplot':
        case 'candlestick':
        case 'categorical': {
          const pts: Pt[] = [
            [60, 400 + j(4), null, val(() => pick([0, 1, '0', 10])), null],
            [60, 80 + j(4), null, val(() => pick([100, 50, '1000', 10])), null],
            [90 + j(4), 410, null, null, null],
            [480 + j(4), 410 + (r() < 0.1 ? 0 : j(2)), null, null, val(() => pick(['5', '3', '1', '', '0', '2.5', 7]))],
          ];
          if (r() < 0.1) pts[3] = [60, 300, null, null, '4']; // category axis along the value axis
          return { dims: 3, pts, globals: {} };
        }
        case 'polar': {
          const ox = 300, oy = 300;
          const a1 = r() * 6.28, a2 = r() < 0.5 ? a1 : r() * 6.28;
          const r1 = 50 + r() * 100, r2 = r() < 0.15 ? r1 : 120 + r() * 100;
          return {
            dims: 2,
            pts: [
              [ox, oy, val(() => pick(['', '0', 1, '2'])), null, null],
              [ox + r1 * Math.cos(a1), oy - r1 * Math.sin(a1), val(() => pick([1, 5, '10'])), val(() => pick([0, 30, '45', 90])), null],
              [ox + r2 * Math.cos(a2), oy - r2 * Math.sin(a2), val(() => pick([10, 20, '100'])), val(() => pick([null, 0, 120, '200', '45'])), null],
            ],
            globals: {},
          };
        }
        case 'ternary': {
          const name = (): Slot => pick(['', 'Sand', 'Clay', null, 'Silt']);
          const flat = r() < 0.1;
          return { dims: 3, pts: [[100, 400, null, null, name()], [500, flat ? 400 : 400 + j(4), null, null, name()], [300, flat ? 400 : 60 + j(4), null, null, name()]], globals: {} };
        }
        case 'map':
          return { dims: 2, pts: [[100 + j(10), 200, null, null, null], [400, 200 + j(10), val(() => pick([10, '5', '2.5', 1])), null, null]], globals: {} };
        case 'ccr': {
          // The core unit tests' disc: the pen arc through the first three, the chart circle through the last three.
          const disc: [number, number][] = [[200, 150], [150, 100], [100, 150], [0, 250], [0, 50]];
          const pts = disc.map(([x, y]) => [x + j(2), y + j(2), null, null, null] as Pt);
          pts[0]![2] = val(() => pick(['2024/01/01 00:00', '0', 0, '2024/03/01 08:00']));
          pts[0]![3] = val(() => pick([0, '0', 1]));
          pts[2]![3] = val(() => pick([100, '100', 50]));
          return { dims: 2, pts, globals: { startTime: String(pick(['2024/01/01 00:00', '2024/01/01 00:00', '0', '12:30', 'abc', '', '2024/06/15 12:30'])) } };
        }
        case 'spider': {
          const n = 2 + int(5);
          const pts: Pt[] = [[300, 300, null, val(() => pick([0, '0', 1, 0, '5'])), null]];
          for (let i = 0; i < n; i++) {
            const a = (i / n) * 6.28 + j(0.2), rad = r() < 0.05 ? 0 : 50 + r() * 150;
            pts.push([300 + rad * Math.sin(a), 300 - rad * Math.cos(a), val(() => pick([10, 100, '50', 20, '1'])), null, pick(['', `Axis ${i}`, null, 'Speed'])]);
          }
          return { dims: 3, pts, globals: {} };
        }
        case 'pie': {
          const n = 3 + int(5);
          const squash = r() < 0.4 ? 0.5 : 1;
          const pts: Pt[] = [];
          for (let i = 0; i < n; i++) {
            const a = (i / n) * 6.28 + j(0.3);
            pts.push([300 + 150 * Math.cos(a) + j(1), 300 + 150 * squash * Math.sin(a) + j(1), null, null, null]);
          }
          if (r() < 0.1) for (const p of pts) p[1] = 300; // collinear
          return {
            dims: 2,
            pts,
            globals: { total: String(pick(['100', '100', '100', '50', '0', '-5', 'abc', ''])), sweep: String(pick(['360', '360', '360', '180', '0', '400', ''])) },
          };
        }
      }
      throw new Error(id);
    };

    const randomOptions = (c: AxesTypeConfig<CalibratedAxes>): Record<string, string> => {
      const o: Record<string, string> = {};
      for (const opt of c.options ?? []) {
        if (r() < 0.1) continue; // absent
        if (opt.kind === 'checkbox') o[opt.key] = String(r() < 0.35);
        // A choice outside its list, except the chart recorder's direction: the Rust axes holds it as a two-way enum
        // (plot_data_axes documents reading an odd one as anticlockwise), so it cannot echo the odd text back.
        else if (opt.kind === 'choice') o[opt.key] = r() < 0.05 && opt.key !== 'rotationDirection' ? 'bogus' : pick(opt.choices).value;
        else o[opt.key] = pick(['', 'km', 'mi']);
      }
      return o;
    };

    const stepsFor = (c: AxesTypeConfig<CalibratedAxes>, options: Record<string, string>, count: number): CalibStepInfo[] => {
      const fixed = c.stepsForOptions ? c.stepsForOptions(c.fixedSteps, options) : [...c.fixedSteps];
      const rep = c.repeatingStep;
      if (!rep) return fixed;
      const steps = [...fixed];
      for (let i = 1; i <= count - fixed.length; i++) {
        steps.push({
          ...rep.step,
          key: `${rep.step.key}${i}`,
          label: rep.step.label.replace('#', String(i)),
          prompt: rep.step.prompt.replace('#', String(i)),
          valueFields: rep.step.valueFields.map((vf) => ({ ...vf, key: `${vf.key}${i}` })),
        });
      }
      return steps;
    };

    const summarize = (c: AxesTypeConfig<CalibratedAxes>, axes: CalibratedAxes) => ({
      name: (axes as unknown as { name: string }).name,
      labels: axes.getAxesLabels(),
      meta: axes.getMetadata(),
      readings: PROBES.map(([x, y]) => axes.pixelToData(x, y)),
      options: c.extractOptions ? c.extractOptions(axes) : null,
      globals: c.extractGlobalValues ? c.extractGlobalValues(axes) : null,
      slots: c.slotsFromAxes ? c.slotsFromAxes(axes) : null,
    });

    const PER_TYPE = 70;
    for (const c of configs) {
      for (let k = 0; k < PER_TYPE; k++) {
        const { dims, pts, globals } = realistic(c.id);
        // occasional damage: a duplicated pixel, a dropped point
        if (r() < 0.1 && pts.length > 1) {
          const a = int(pts.length), b = int(pts.length);
          pts[b] = [pts[a]![0], pts[a]![1], pts[b]![2], pts[b]![3], pts[b]![4]];
        }
        if (r() < 0.05 && pts.length > 1 && c.id !== 'map') pts.pop();
        const options = randomOptions(c);
        const imageHeight = pick([0, 480, 1000]);
        const steps = stepsFor(c, options, pts.length);
        const input = { id: c.id, dims, points: pts.map((p) => [p[0], p[1], slot(p[2]), slot(p[3]), slot(p[4])]), options, globals, imageHeight };
        g.add('checkGuards', { ...input, steps: steps.map((st) => [st.key, st.label]) }, () => checkGuards(c, makeCal(dims, pts), options, globals, steps));
        if (c.checkValues) g.add('checkValues', input, () => c.checkValues!(makeCal(dims, pts), options, globals));
        g.add('buildAxes', input, () => {
          const cal = makeCal(dims, pts);
          const result = c.buildAxes(cal, { options, globalValues: globals, imageHeight });
          return 'error' in result ? { error: result.error, cal: calOut(cal) } : { axes: summarize(c, result.axes), cal: calOut(cal) };
        });
      }
    }

    // --- a count against the pixels of its axis: at, just past and far past what they hold ----------------
    for (const id of ['heatmap', 'bar', 'stacked', 'span', 'boxplot', 'candlestick', 'categorical']) {
      const c = byId(id);
      for (const length of [0, 1, 200, 200.5]) {
        for (const count of ['1', '2', '3', '200', '201', '202', ' 202 ', 202, '1e4', '10000000000', 1e21]) {
          const pts: Pt[] = [
            [60, 400, '0', '0', null],
            [60 + (id === 'heatmap' ? length : 0), id === 'heatmap' ? 400 : 80, '10', '10', id === 'heatmap' ? count : null],
            [90, 410, null, '0', null],
            [90 + (id === 'heatmap' ? 0 : length), id === 'heatmap' ? 410 - length : 410, null, '5', count],
          ];
          const input = { id, dims: 3, points: pts.map((p) => [p[0], p[1], slot(p[2]), slot(p[3]), slot(p[4])]), options: {}, globals: {}, imageHeight: 0 };
          g.add('checkValues', input, () => c.checkValues!(makeCal(3, pts), {}, {}));
        }
      }
    }

    // --- derived tuple values on calibrated axes -------------------------------------------------------
    const derivedTypes: [string, AxesTypeConfig<CalibratedAxes>][] = [
      ['histogram', byId('histogram')],
      ['bar', BAR_AXES_CONFIG as unknown as AxesTypeConfig<CalibratedAxes>],
      ['stacked', STACKED_AXES_CONFIG as unknown as AxesTypeConfig<CalibratedAxes>],
      ['span', byId('span')],
      ['pie', byId('pie')],
    ];
    for (const [id, c] of derivedTypes) {
      let made = 0;
      for (let attempt = 0; made < 60 && attempt < 2000; attempt++) {
        const { dims, pts, globals } = realistic(id);
        const options = randomOptions(c);
        // the BAR config's functions are also read on stacked axes
        const as = id === 'bar' && r() < 0.3 ? (STACKED_AXES_CONFIG as unknown as AxesTypeConfig<CalibratedAxes>) : c;
        const built = as.buildAxes(makeCal(dims, pts), { options, globalValues: globals, imageHeight: 0 });
        if ('error' in built) continue;
        made++;
        const realAxes = built.axes;
        const dv = c.derivedTupleValue!;
        const tuples = Array.from({ length: 10 }, () => {
          const pv = (): DataPointView | null => {
            if (r() < 0.08) return null;
            const px = 40 + r() * 500, py = 40 + r() * 400;
            const snapBase = id === 'bar' && r() < 0.4;
            const y = snapBase ? 400 + pick([0, 0.5, 1, 3, -2]) : py;
            return { px, py: y, data: r() < 0.05 ? null : realAxes.pixelToData(px, y) };
          };
          const apex = id === 'pie' && r() < 0.3 ? { x: 300 + j(40), y: 300 + j(40) } : null;
          const stackBase = r() < 0.4 ? pick([0, 10, -5, NaN, 33.3]) : undefined;
          return { tuple: [pv(), pv()], apex, stackBase };
        });
        const input = {
          id: c.id,
          axesFrom: as.id,
          dims,
          points: pts.map((p) => [p[0], p[1], slot(p[2]), slot(p[3]), slot(p[4])]),
          options,
          globals,
          tuples: tuples.map((t) => ({ ...t, stackBase: t.stackBase ?? null })),
        };
        g.add('derived', input, () =>
          tuples.map(({ tuple, apex, stackBase }) => {
            const ctx = { apex, ...(stackBase === undefined ? {} : { stackBase }) };
            const out: Record<string, unknown> = { compute: dv.compute(tuple, realAxes, ctx) };
            if (dv.interval) out.interval = dv.interval(tuple, realAxes);
            if (dv.advisory) out.advisory = dv.advisory(tuple, realAxes);
            if (dv.namesFor) out.namesFor = dv.namesFor(realAxes);
            if (dv.cellsFor) {
              out.cellsFor = dv.cellsFor(tuple, realAxes, ctx);
              out.cellsForNoCtx = dv.cellsFor(tuple, realAxes);
            }
            return out;
          })
        );
      }
    }
  } finally {
    vi.useRealTimers();
  }
  g.write();
});
