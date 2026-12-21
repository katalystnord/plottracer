import { test } from 'vitest';
import { fitNaturalSpline, evalSpline, getGeometryPoints, computeGeometry, pointInPolygon, GEOMETRY_ARC_SUBSTEPS } from '../../../algorithms/geometry';
import { Dataset } from '../../../core/dataset';
import { Golden, rng } from './_golden';

test('golden: algorithms/geometry', () => {
  const g = new Golden('geometry');
  const r = rng(20);
  g.add('GEOMETRY_ARC_SUBSTEPS', [], () => GEOMETRY_ARC_SUBSTEPS);
  const v = () => (r() - 0.5) * 10 ** Math.floor(r() * 4);
  for (let i = 0; i < 150; i++) {
    const vals = Array.from({ length: Math.floor(r() * 9) }, v);
    g.add('fitNaturalSpline', [vals], () => fitNaturalSpline(vals));
    if (vals.length >= 2) {
      const sp = fitNaturalSpline(vals);
      for (const t of [0, vals.length - 1, r() * (vals.length - 1), -0.5, vals.length + 0.5, Math.floor(r() * vals.length)]) {
        g.add('evalSpline', [vals, t], () => evalSpline(sp, t));
      }
    }
  }
  // the unit tests' shapes (a unit circle closed, a straight line, a parabola) and random curves
  const circle = Array.from({ length: 24 }, (_, k) => ({ x: Math.cos((k * 2 * Math.PI) / 24), y: Math.sin((k * 2 * Math.PI) / 24) }));
  const line = [0, 1, 2, 3].map((x) => ({ x, y: 2 * x + 1 }));
  const para = Array.from({ length: 11 }, (_, k) => ({ x: k - 5, y: (k - 5) ** 2 }));
  const sets = [circle, line, para, [], [{ x: 1, y: 1 }], [{ x: 0, y: 0 }, { x: 1, y: 1 }], [{ x: 2, y: 2 }, { x: 2, y: 2 }, { x: 2, y: 2 }]];
  for (let i = 0; i < 120; i++) sets.push(Array.from({ length: Math.floor(r() * 15) }, () => ({ x: v(), y: v() })));
  for (const pts of sets) for (const closed of [false, true]) g.add('computeGeometry', [pts, closed], () => computeGeometry(pts, closed));
  // pointInPolygon: a square, a concave ring, degenerate rings, points on edges and vertices
  const sq = [{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 10, y: 10 }, { x: 0, y: 10 }];
  const concave = [{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 10, y: 10 }, { x: 5, y: 3 }, { x: 0, y: 10 }];
  const rings = [sq, concave, [], [{ x: 0, y: 0 }, { x: 1, y: 1 }], [{ x: 0, y: 0 }, { x: 1, y: 0 }, { x: 2, y: 0 }]];
  for (let i = 0; i < 30; i++) rings.push(Array.from({ length: 3 + Math.floor(r() * 8) }, () => ({ x: Math.round(r() * 20), y: Math.round(r() * 20) })));
  // points on vertices and on horizontal edges, where the half-open crossing convention decides
  for (const ring of rings.slice(0, 2)) for (const p of [{ x: 5, y: 0 }, { x: 5, y: 10 }, { x: 0, y: 0 }, { x: 10, y: 10 }, { x: 0, y: 10 }, { x: 5, y: 3 }, { x: 2, y: 3 }, { x: 8, y: 3 }, { x: -1, y: 0 }, { x: -1, y: 10 }, { x: 10, y: 5 }, { x: 0, y: 5 }]) {
    g.add('pointInPolygon', [p, ring], () => pointInPolygon(p, ring));
  }
  for (const ring of rings) for (let k = 0; k < 20; k++) {
    const p = { x: Math.round(r() * 44) / 2 - 1, y: Math.round(r() * 44) / 2 - 1 };
    g.add('pointInPolygon', [p, ring], () => pointInPolygon(p, ring));
  }
  // getGeometryPoints through a real Dataset, as curve_fit's getFitPoints
  for (let i = 0; i < 60; i++) {
    const ds = new Dataset();
    const n = Math.floor(r() * 7);
    for (let k = 0; k < n; k++) ds.addPixel(Math.round(r() * 400), Math.round(r() * 300));
    const slots = r() < 0.5 ? [] : ['Value', 'SD upper', 'SD lower'];
    ds.setSlotNames(slots);
    if (slots.length) for (let t = 0; t < 3; t++) { ds.addEmptyTupleAt(t); for (let s = 0; s < 3; s++) if (n && r() < 0.6) ds.addToTupleAt(t, s, Math.floor(r() * n)); }
    const ax = { a: 0.5, b: 0.01, c: -0.02, d: -0.5, e: 3, f: 7, oneD: false };
    const axes = { pixelToData: (x: number, y: number) => [ax.a * x + ax.b * y + ax.e, ax.c * x + ax.d * y + ax.f] };
    g.add('getGeometryPoints', [ds.getAllPixels().map((p) => [p.x, p.y]), slots.length ? ds.getAllTuples() : null, ax], () => getGeometryPoints(ds, axes as never));
  }
  g.write();
});
