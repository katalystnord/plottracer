import { test } from 'vitest';
import {
  roundHalfEven, pathLength, prefixWithin, centroid, polyfit, polyval, hermite, nearestDistances, netTurn, unit, cross,
  type Pt,
} from '../../../algorithms/findLines/geom';
import { Golden, rng } from './_golden';

/** Also the JavaScript number semantics the Rust `find_lines::geom::js` module reproduces, replayed bit for bit. */
test('golden: algorithms/find_lines/geom', () => {
  const g = new Golden('geom');
  const r = rng(11);
  const special = [0, -0, 0.5, -0.5, 1.5, 2.5, -2.5, 1e-300, NaN, Infinity, -Infinity, 1e21, 123456789.125, 0.1, 1e-7];
  const num = (scale = 1e3) => (r() < 0.2 ? special[Math.floor(r() * special.length)]! : (r() - 0.5) * scale * 10 ** Math.floor(r() * 4 - 2));
  for (let i = 0; i < 600; i++) {
    // + 0: JSON cannot carry -0, so the Rust would be handed +0
    const x = num() + 0, y = num() + 0;
    g.add('exp', [x / 100], () => Math.exp(x / 100));
    g.add('log', [x], () => Math.log(x));
    g.add('log10', [x], () => Math.log10(x));
    g.add('atan2', [y, x], () => Math.atan2(y, x));
    g.add('sin', [x], () => Math.sin(x));
    g.add('cos', [x], () => Math.cos(x));
    g.add('tan', [x], () => Math.tan(x));
    g.add('hypot', [x, y], () => Math.hypot(x, y));
    g.add('hypot3', [x, y, x - y], () => Math.hypot(x, y, x - y));
    g.add('pow', [x, 3], () => x ** 3);
    g.add('round', [x / 7], () => Math.round(x / 7));
    g.add('roundHalfEven', [x / 4], () => roundHalfEven(x / 4));
    g.add('String', [x], () => String(x));
    g.add('toFixed', [x, i % 4], () => (Math.abs(x) < 1e21 ? x.toFixed(i % 4) : 'skip'));
    g.add('toPrecision12', [x], () => (Number.isFinite(x) ? Number(x.toPrecision(12)) : x));
  }
  for (const [x, f] of [[0.25, 1], [0.35, 1], [2.5, 0], [-2.5, 0], [1.005, 2], [-0.04, 1], [9.96, 1], [0.5, 0], [1234.5678, 2]] as const) {
    g.add('toFixed', [x, f], () => x.toFixed(f));
  }
  for (const x of [0.5, 1.5, 2.5, -0.5, -1.5, -2.5, 3.5, 7.25]) g.add('roundHalfEven', [x], () => roundHalfEven(x));
  for (const x of [1234567890125, 0.000123456789012345, 99999999999950, 1e-7, 5e-324]) g.add('toPrecision12', [x], () => Number(x.toPrecision(12)));
  const path = (n: number, wobble: number): Pt[] => {
    const p: Pt[] = [];
    let x = r() * 100, y = r() * 100, a = r() * 6.28;
    for (let i = 0; i < n; i++) {
      p.push([x, y]);
      a += (r() - 0.5) * wobble;
      const step = r() < 0.1 ? 0 : 0.5 + r() * 2;
      x += Math.cos(a) * step;
      y += Math.sin(a) * step;
      if (r() < 0.3) { x = Math.round(x); y = Math.round(y); }
    }
    return p;
  };
  for (let i = 0; i < 150; i++) {
    const p = path(Math.floor(r() * 60), r() < 0.3 ? 1.5 : 0.3);
    const q = path(Math.floor(r() * 10), 1);
    g.add('pathLength', [p], () => pathLength(p));
    const L = r() * 40;
    g.add('prefixWithin', [p, L], () => prefixWithin(p, L));
    g.add('centroid', [p], () => centroid(p));
    g.add('netTurn', [p], () => netTurn(p));
    g.add('nearestDistances', [q, p], () => nearestDistances(q, p));
    const deg = Math.floor(r() * 5);
    const xs = p.map((v) => v[0]), ys = p.map((v) => v[1]);
    if (r() < 0.1) xs.fill(0);
    g.add('polyfit', [xs, ys, deg], () => polyfit(xs, ys, deg));
    const co = [r() - 0.5, r() * 3, r() * 10 - 5];
    g.add('polyval', [co, xs[0] ?? 1], () => polyval(co, xs[0] ?? 1));
    const p0: Pt = [r() * 100, r() * 100], p1: Pt = [r() * 100, r() * 100];
    const t0 = unit([r() - 0.5, r() - 0.5]), t1 = unit([r() - 0.5, r() - 0.5]);
    const straight = r() < 0.3, step = r() < 0.7 ? 1 : 0.5 + r() * 3;
    g.add('hermite', [p0, t0, p1, t1, straight, step], () => hermite(p0, t0, p1, t1, straight, step));
    g.add('unit', [[p0[0] - p1[0], 0]], () => unit([p0[0] - p1[0], 0]));
    g.add('cross', [p0, t1], () => cross(p0, t1));
  }
  g.write();
});
