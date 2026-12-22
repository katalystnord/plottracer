import { test } from 'vitest';
import { FIT_MODELS, findFitModel, levenbergMarquardt, modelFitStats, fitModel, type FitModelId } from '../../../algorithms/nonlinearFit';
import { Golden, rng } from './_golden';

test('golden: algorithms/nonlinear_fit', () => {
  const g = new Golden('nonlinear_fit');
  const r = rng(21);
  g.add('FIT_MODELS', [], () => FIT_MODELS.map((m) => ({ id: m.id, label: m.label, form: m.form, paramNames: m.paramNames, requires: m.requires, domainRequires: m.domainRequires ?? null })));
  for (const id of ['exponential', 'power', 'logarithmic', 'gaussian', 'logistic', 'nope', '']) g.add('findFitModel', [id], () => findFitModel(id)?.id ?? null);
  const range = (a: number, b: number, n: number) => Array.from({ length: n }, (_, i) => a + ((b - a) * i) / (n - 1));
  const sample = (f: (x: number) => number, xs: number[]) => xs.map((x) => ({ x, y: f(x) }));
  const jitter = (pts: { x: number; y: number }[], k: number) => pts.map((p) => ({ x: p.x, y: p.y * (1 + (r() - 0.5) * 2 * k) }));
  const truths: Record<FitModelId, () => (x: number) => number> = {
    exponential: () => { const a = (r() - 0.3) * 10, b = (r() - 0.5) * 1.5; return (x) => a * Math.exp(b * x); },
    power: () => { const a = r() * 5, b = (r() - 0.5) * 4; return (x) => a * Math.pow(x, b); },
    logarithmic: () => { const a = (r() - 0.5) * 10, b = (r() - 0.5) * 6; return (x) => a + b * Math.log(x); },
    gaussian: () => { const a = (r() - 0.2) * 10, b = (r() - 0.5) * 6, c = 0.3 + r() * 3; return (x) => a * Math.exp(-((x - b) ** 2) / (2 * c * c)); },
    logistic: () => { const a = r() * 10, b = (r() - 0.5) * 6, c = (r() - 0.3) * 3; return (x) => a / (1 + Math.exp(-(x - b) / c)); },
  };
  // the unit tests' series
  const sets: { id: FitModelId; pts: { x: number; y: number }[] }[] = [
    { id: 'exponential', pts: sample((x) => 3.5 * Math.exp(0.4 * x), range(0, 5, 20)) },
    { id: 'exponential', pts: sample((x) => 10 * Math.exp(-0.75 * x), range(0, 6, 25)) },
    { id: 'exponential', pts: jitter(sample((x) => 3.5 * Math.exp(0.4 * x), range(0, 5, 30)), 0.03) },
    { id: 'power', pts: sample((x) => 2.25 * Math.pow(x, 1.7), range(0.5, 8, 25)) },
    { id: 'logarithmic', pts: sample((x) => 1.5 + 2.75 * Math.log(x), range(0.5, 20, 25)) },
    { id: 'gaussian', pts: sample((x) => 4.2 * Math.exp(-((x - 3) ** 2) / (2 * 1.25 ** 2)), range(-2, 8, 40)) },
    { id: 'logistic', pts: sample((x) => 8 / (1 + Math.exp(-(x - 4) / 0.9)), range(-2, 10, 40)) },
    { id: 'exponential', pts: sample((x) => 1.2 * Math.exp(0.3 * x), range(0, 4, 15)) },
    { id: 'gaussian', pts: [1, 2, 3, 4].map((x) => ({ x, y: 5 })) },
    { id: 'gaussian', pts: [0, 1, 2, 3, 4].map((x) => ({ x, y: 10 * Math.exp(-((x - 2) ** 2) / 2) })) },
    { id: 'power', pts: [{ x: 1, y: -1 }, { x: 2, y: 3 }, { x: 3, y: 5 }] },
    { id: 'power', pts: [{ x: 0, y: 1 }, { x: 2, y: 3 }] },
    { id: 'logarithmic', pts: [{ x: -1, y: 1 }, { x: 2, y: 3 }] },
    { id: 'exponential', pts: [{ x: 1, y: -1 }, { x: 2, y: -3 }] },
    { id: 'exponential', pts: [{ x: 1, y: 1 }] },
    { id: 'gaussian', pts: [{ x: 1, y: 1 }, { x: 2, y: 2 }] },
    { id: 'logistic', pts: [{ x: 1, y: 0 }, { x: 1, y: 0 }, { x: 1, y: 0 }] },
    { id: 'exponential', pts: [{ x: 2, y: 1 }, { x: 2, y: 5 }, { x: 2, y: 3 }] },
    { id: 'gaussian', pts: [{ x: 1, y: -1 }, { x: 2, y: -2 }, { x: 3, y: -1 }] },
  ];
  const ids = Object.keys(truths) as FitModelId[];
  for (let i = 0; i < 90; i++) {
    const id = ids[Math.floor(r() * ids.length)]!;
    const n = 2 + Math.floor(r() * 30);
    const lo = id === 'power' || id === 'logarithmic' ? 0.1 + r() * 2 : (r() - 0.5) * 10;
    const xs = range(lo, lo + 1 + r() * 10, n);
    let pts = sample(truths[id](), xs);
    if (r() < 0.6) pts = jitter(pts, r() * 0.2);
    // fit the series with its own model and, sometimes, with another (a poor or refused fit)
    sets.push({ id, pts });
    if (r() < 0.4) sets.push({ id: ids[Math.floor(r() * ids.length)]!, pts });
  }
  for (const { id, pts } of sets) {
    const m = findFitModel(id)!;
    g.add('fitModel', [id, pts], () => fitModel(m, pts));
    const start = m.initialGuess(pts);
    g.add('initialGuess', [id, pts], () => start);
    if (start) {
      g.add('modelFitStats', [id, start, pts], () => modelFitStats(m, start, pts));
      const maxIterations = [1, 2, 5, 200][Math.floor(r() * 4)]!, tolerance = [1e-14, 1e-10, 1e-4][Math.floor(r() * 3)]!;
      g.add('levenbergMarquardt', [id, pts, start, maxIterations, tolerance], () => levenbergMarquardt(m, pts, start, { maxIterations, tolerance }));
    }
    for (const x of [pts[0]?.x ?? 1, 0, -1, 2.5]) g.add('evaluate', [id, start ?? [1, 1, 1], x], () => m.evaluate(start ?? [1, 1, 1], x));
  }
  // unit tests: one iteration from a far start; a start with no finite residual
  {
    const gm = findFitModel('gaussian')!;
    const pts = sample((x) => 5 * Math.exp(-((x - 2) ** 2) / 2), range(-3, 7, 30));
    g.add('levenbergMarquardt', ['gaussian', pts, [0.1, -8, 6], 1, 1e-14], () => levenbergMarquardt(gm, pts, [0.1, -8, 6], { maxIterations: 1, tolerance: 1e-14 }));
    const lin = sample((x) => x, range(1, 5, 5));
    g.add('levenbergMarquardt', ['gaussian', lin, [1, 1, 0], 200, 1e-10], () => levenbergMarquardt(gm, lin, [1, 1, 0]));
  }
  // the equation text: every magnitude, signs, exact halves, the non-finite
  const nums = [0, -0, 1, -1, 1.5, -2.75, 3.14159265, 12345.678, 999999, 1e6, -1e6, 1e-4, 9.99999e-5, 0.000123456, 1e21, 1.23455,
    NaN, Infinity, -Infinity, 1e-300, 123456.5, 0.1 + 0.2];
  for (const id of ids) {
    const m = findFitModel(id)!;
    for (let i = 0; i < 40; i++) {
      const p = Array.from({ length: 3 }, () => (r() < 0.4 ? nums[Math.floor(r() * nums.length)]! : (r() - 0.5) * 10 ** Math.floor(r() * 16 - 8)));
      g.add('formatEquation', [id, p], () => m.formatEquation(p));
    }
  }
  g.write();
});
