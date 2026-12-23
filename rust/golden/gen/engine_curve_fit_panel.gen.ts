import { test } from 'vitest';
import {
  runCurveFit, evaluateCurveFit, formatCurveFitEquation, curveFitStats, curveFitReport, getCurveFitState, refreshCurveFit,
  setCurveFitState, sampleCurveFitLine, CURVE_FIT_NO_R2, CURVE_FIT_NOT_CONVERGED, type CurveFitState,
  type RunCurveFitOptions,
} from '../../../engine/curveFitPanel';
import { XYAxes } from '../../../core/axes/xy';
import { Calibration } from '../../../core/calibration';
import { Dataset } from '../../../core/dataset';
import { Golden, rng } from './_golden';

/** A calibrated XYAxes plus a Dataset (pixels, slot names, tuples, series metadata), recorded as plain data the Rust
 * rebuilds through the same model APIs. */
export interface FigureSpec {
  calib: [number, number, string, string][];
  logX: boolean;
  logY: boolean;
  pixels: [number, number][];
  slots: string[];
  ntuples: number; // addEmptyTupleAt(0..ntuples), then:
  tuples: [number, number, number][]; // (tuple, slot, pixel) for addToTupleAt
  meta: Record<string, unknown>;
}

export function build(spec: FigureSpec): { ds: Dataset; axes: XYAxes } {
  const cal = new Calibration(2);
  for (const [px, py, dx, dy] of spec.calib) cal.addPoint(px, py, dx, dy);
  const axes = new XYAxes();
  axes.calibrate(cal, spec.logX, spec.logY, false);
  const ds = new Dataset();
  for (const [x, y] of spec.pixels) ds.addPixel(x, y);
  ds.setSlotNames(spec.slots);
  for (let t = 0; t < spec.ntuples; t++) ds.addEmptyTupleAt(t);
  for (const [t, s, p] of spec.tuples) ds.addToTupleAt(t, s, p);
  ds.setMetadata(spec.meta);
  return { ds, axes };
}

/** The unit tests' axes: x = (px - 100) / 30, y = (250 - py) / 15. */
export const STANDARD: FigureSpec['calib'] = [
  [100, 250, '0', '0'],
  [400, 250, '10', '0'],
  [100, 250, '0', '0'],
  [100, 100, '0', '10'],
];

/** Random figure: tilted or log axes sometimes, points on a curve or scattered, slots sometimes. */
export function randomSpec(r: () => number, boxPlotChance = 0): FigureSpec {
  const logX = r() < 0.15;
  const logY = r() < 0.15;
  const tilt = r() < 0.3 ? (r() - 0.5) * 20 : 0;
  const x1 = logX ? 1 : Math.round((r() - 0.5) * 10);
  const x2 = logX ? 1000 : x1 + 1 + Math.round(r() * 100);
  const y1 = logY ? 0.1 : Math.round((r() - 0.5) * 10);
  const y2 = logY ? 100 : y1 + 1 + Math.round(r() * 50);
  const calib: FigureSpec['calib'] = [
    [100, 400 + tilt, String(x1), '0'],
    [500, 400 - tilt, String(x2), '0'],
    [100 + tilt, 400, '0', String(y1)],
    [100 - tilt, 50, '0', String(y2)],
  ];
  const n = Math.floor(r() * 14);
  const shape = Math.floor(r() * 5);
  const pixels: [number, number][] = [];
  for (let i = 0; i < n; i++) {
    const px = 100 + r() * 400;
    const t = (px - 100) / 400;
    const curve =
      shape === 0 ? 400 - 300 * t
        : shape === 1 ? 400 - 300 * t * t
          : shape === 2 ? 400 - 300 * Math.exp(-((t - 0.5) ** 2) / 0.02)
            : shape === 3 ? 400 - 300 / (1 + Math.exp(-(t - 0.5) * 12))
              : 50 + r() * 350;
    const py = r() < 0.2 ? 300 : curve + (r() < 0.5 ? 0 : (r() - 0.5) * 20);
    pixels.push(r() < 0.3 ? [Math.round(px), Math.round(py)] : [px, py]);
  }
  let slots: string[] = [];
  const tuples: [number, number, number][] = [];
  let ntuples = 0;
  if (r() < boxPlotChance) slots = ['Min', 'Q1', 'Median', 'Q3', 'Max'];
  else if (r() < 0.25) slots = ['Value', 'SD upper', 'SD lower'].slice(0, 1 + Math.floor(r() * 3));
  if (slots.length && n) {
    const nt = Math.floor(r() * 5);
    ntuples = nt;
    for (let t = 0; t < nt; t++) for (let s = 0; s < slots.length; s++) if (r() < 0.7) tuples.push([t, s, Math.floor(r() * n)]);
  }
  const meta: Record<string, unknown> = r() < 0.4 ? { errorRelation: 'symmetric', geometry: { closed: r() < 0.5 } } : {};
  return { calib, logX, logY, pixels, slots, ntuples, tuples, meta };
}

const MODELS = [undefined, 'polynomial', 'exponential', 'power', 'logarithmic', 'gaussian', 'logistic', 'spline'] as const;

test('golden: engine/curve_fit_panel', () => {
  const g = new Golden('engine_curve_fit_panel');
  const r = rng(2408);
  g.add('CURVE_FIT_NO_R2', [], () => CURVE_FIT_NO_R2);
  g.add('CURVE_FIT_NOT_CONVERGED', [], () => CURVE_FIT_NOT_CONVERGED);

  const line: FigureSpec = {
    calib: STANDARD, logX: false, logY: false, pixels: [[100, 235], [130, 205], [160, 175], [190, 145]], slots: [], ntuples: 0, tuples: [], meta: {},
  };
  const flat: FigureSpec = { ...line, pixels: [[100, 200], [130, 200], [160, 200]] };
  const specs: FigureSpec[] = [line, flat, { ...line, pixels: line.pixels.slice(0, 2) }, { ...line, pixels: [] }];
  for (let i = 0; i < 260; i++) specs.push(randomSpec(r));

  const fixedOptions: RunCurveFitOptions[] = [
    { degree: 1, restrict: false },
    { degree: 2, restrict: false },
    { degree: 1, restrict: true, xMin: 0, xMax: 1.5 },
    { degree: 1, restrict: true, xMin: 5, xMax: 1 },
    { degree: 1, restrict: true },
    { degree: 1, restrict: true, xMin: NaN, xMax: 3 },
    { degree: 1, restrict: true, xMin: 2, xMax: 2 },
    { model: 'exponential', degree: 1, restrict: false },
    { model: 'logarithmic', degree: 1, restrict: false },
    { model: 'gaussian', degree: 3, restrict: true, xMin: -1, xMax: 100 },
    { model: 'spline' as never, degree: 1, restrict: false },
    { degree: 0, restrict: false },
  ];

  const fits: CurveFitState[] = [];
  specs.forEach((spec, si) => {
    const options: RunCurveFitOptions[] = si < 4 ? fixedOptions : [];
    if (si >= 4) {
      for (let k = 0; k < 3; k++) {
        const model = MODELS[Math.floor(r() * MODELS.length)];
        const restrict = r() < 0.25;
        const o: RunCurveFitOptions = { degree: Math.floor(r() * 6), restrict };
        if (model !== undefined) o.model = model as never;
        if (restrict) {
          if (r() < 0.9) o.xMin = (r() - 0.3) * 50;
          if (r() < 0.9) o.xMax = (o.xMin ?? 0) + (r() - 0.1) * 80;
        }
        options.push(o);
      }
    }
    for (const o of options) {
      g.add('runCurveFit', [spec, o], () => {
        const { ds, axes } = build(spec);
        return runCurveFit(ds, axes, o);
      });
      const { ds, axes } = build(spec);
      const res = runCurveFit(ds, axes, o);
      if ('curveFit' in res) fits.push(res.curveFit);
    }
  });

  // what the card shows, for every fit that came back, and the store's round trip
  const hand: CurveFitState[] = [
    { degree: 1, restrict: false, xMin: null, xMax: null, coefficients: [1, 2], rSquared: 1, rms: 0, n: 4, fitXMin: 0, fitXMax: 3 },
    { model: 'exponential', degree: 1, restrict: false, xMin: null, xMax: null, coefficients: [2, 0.5], rSquared: 1, rms: 0, n: 4, fitXMin: 0, fitXMax: 2, converged: true },
    { model: 'logistic', degree: 1, restrict: true, xMin: -3, xMax: 9, coefficients: [5, 1, 0.3], rms: 1e-7, n: 12, fitXMin: -2.5, fitXMax: 8, converged: false },
    { model: 'gaussian', degree: 2, restrict: false, xMin: null, xMax: null, coefficients: [-3, 0, 1e-3], rSquared: -0.0000004, rms: 123456789, n: 3, fitXMin: -1, fitXMax: 1, converged: true },
    { model: 'power', degree: 1, restrict: false, xMin: null, xMax: null, coefficients: [1.5e-12, -2.25], rSquared: 0.999999999, rms: 2.5e22, n: 7, fitXMin: 0.5, fitXMax: 0.5 },
    { model: 'spline' as never, degree: 1, restrict: false, xMin: null, xMax: null, coefficients: [1, 2], rSquared: 0.5, rms: 1, n: 2, fitXMin: 0, fitXMax: 1 },
    { degree: 3, restrict: false, xMin: null, xMax: null, coefficients: [-0, -1e-300, 7.77777e5, -0.000123456], rSquared: 0.123456789, rms: 0.5, n: 9, fitXMin: -1e6, fitXMax: 1e6 },
  ];
  for (const fit of [...hand, ...fits]) {
    g.add('formatCurveFitEquation', [fit], () => formatCurveFitEquation(fit));
    g.add('curveFitStats', [fit], () => curveFitStats(fit));
    g.add('curveFitReport', [fit], () => curveFitReport(fit));
    const samples = [0, 1, 3, 100][Math.floor(r() * 4)]!;
    g.add('sampleCurveFitLine', [fit, samples], () => sampleCurveFitLine(fit, samples));
    const xs = [fit.fitXMin, fit.fitXMax, (r() - 0.5) * 20, 0, -1];
    g.add('evaluateCurveFit', [fit, xs], () => xs.map((x) => evaluateCurveFit(fit, x)));
    // store into a series that already carries other outputs, then read back
    const prior = r() < 0.5 ? { errorRelation: 'symmetric', curveFit: { old: true }, geometry: { closed: true } } : {};
    g.add('setCurveFitState', [prior, fit], () => {
      const ds = new Dataset();
      ds.setMetadata(prior);
      setCurveFitState(ds, fit);
      const stored = JSON.stringify(ds.getMetadata());
      const back = getCurveFitState(ds);
      setCurveFitState(ds, null);
      return { stored, back: back === null ? null : curveFitReport(back), cleared: JSON.stringify(ds.getMetadata()) };
    });
  }

  // what a project file can carry under curveFit: a fit, or something that is not one
  const stored: unknown[] = [
    undefined, null, 0, false, '', 'fit', true, [], [1, 2], {},
    { degree: 2, restrict: false, xMin: null, xMax: null, coefficients: [1, null, 3] },
    { degree: 2, restrict: false, xMin: null, xMax: null, coefficients: [1, 'x', 3] },
    { degree: 2, restrict: false, xMin: null, xMax: null, coefficients: [] },
    { degree: 2, restrict: false, xMin: null, xMax: null },
    { degree: 2, restrict: false, xMin: null, xMax: null, coefficients: 'abc' },
    { degree: 2, restrict: false, xMin: null, xMax: null, coefficients: [1, -2, 0.5], rSquared: 0.99 },
    { coefficients: [true] },
    { coefficients: [[1]] },
    { coefficients: [3] },
  ];
  for (const s of stored) {
    g.add('getCurveFitState.present', [s === undefined ? '__absent__' : s], () => {
      const ds = new Dataset();
      if (s !== undefined) ds.setMetadata({ curveFit: s });
      return getCurveFitState(ds) !== null;
    });
  }
  // complete stored fits (as a saved project holds them, key order of the file) read back and shown
  for (const fit of hand) {
    const reordered = Object.fromEntries(Object.entries(fit).reverse());
    g.add('getCurveFitState', [reordered], () => {
      const ds = new Dataset();
      ds.setMetadata({ curveFit: reordered });
      const back = getCurveFitState(ds);
      return back === null ? null : { report: curveFitReport(back), samples: sampleCurveFitLine(back, 4) };
    });
  }
  // fitted again after the points changed: moved, added, taken away down to too few
  specs.forEach((spec) => {
    for (let k = 0; k < 3; k++) {
      const restrict = r() < 0.3;
      const model = MODELS[Math.floor(r() * MODELS.length)];
      const o: RunCurveFitOptions = { degree: 1 + Math.floor(r() * 3), restrict, ...(restrict ? { xMin: -5, xMax: 5 + r() * 60 } : {}), ...(model === undefined ? {} : { model: model as never }) };
      const edit = { move: r() < 0.6 ? [Math.floor(r() * 4), r() * 400, r() * 300] : null, add: r() < 0.4 ? [r() * 400, r() * 300] : null, keep: r() < 0.3 ? Math.floor(r() * 3) : null };
      g.add('refreshCurveFit', [spec, o, edit], () => {
        const { ds, axes } = build(spec);
        const first = runCurveFit(ds, axes, o);
        if ('curveFit' in first) setCurveFitState(ds, first.curveFit);
        if (edit.move) ds.setPixelAt(edit.move[0]!, edit.move[1]!, edit.move[2]!);
        if (edit.add) ds.addPixel(edit.add[0]!, edit.add[1]!);
        if (edit.keep !== null && !ds.hasSlots()) while (ds.getCount() > edit.keep) ds.removePixelAtIndex(ds.getCount() - 1);
        const why = refreshCurveFit(ds, axes);
        return { why, meta: JSON.stringify(ds.getMetadata()) };
      });
    }
  });
  g.write();
});
