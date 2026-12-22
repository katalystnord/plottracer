import { test } from 'vitest';
import { polylineRunIndices, polylineRuns, runCoverage, type XY } from '../../../engine/seriesLine';
import { Golden, rng } from './_golden';

test('golden: engine/series_line', () => {
  const g = new Golden('engine_series_line');
  const r = rng(402);
  for (let i = 0; i < 250; i++) {
    const n = Math.floor(r() * 30);
    const step = [0, 0.5, 1, 1, 2, 3.9, 4, 4.1, 8, 20][Math.floor(r() * 10)]!;
    let x = r() * 100, y = r() * 100;
    const pts: XY[] = [];
    for (let k = 0; k < n; k++) {
      const jump = r() < 0.1 ? 10 + r() * 40 : 0;
      x += step + jump; y += (r() - 0.5) * step;
      pts.push({ x: r() < 0.3 ? Math.round(x) : x, y });
    }
    g.add('polylineRunIndices', [pts], () => polylineRunIndices(pts));
    g.add('polylineRuns', [pts], () => polylineRuns(pts));
    g.add('runCoverage', [pts], () => { const c = runCoverage(pts); return { dense: c.dense, strays: [...c.strays] }; });
  }
  // a curve whose median gap is above 1 px, broken by gaps between three and five times it: the break threshold
  for (let i = 0; i < 60; i++) {
    const s = 1.2 + r() * 2.7, k = 3 + r() * 2;
    const pts: XY[] = [];
    let x = 0;
    for (let j = 0; j < 12; j++) { x += j % 5 === 4 ? s * k : s; pts.push({ x, y: 0 }); }
    g.add('polylineRunIndices', [pts], () => polylineRunIndices(pts));
    g.add('runCoverage', [pts], () => { const c = runCoverage(pts); return { dense: c.dense, strays: [...c.strays] }; });
  }
  g.write();
});
