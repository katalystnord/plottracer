import { test } from 'vitest';
import { computeBinGlyph } from '../../../engine/histogramGlyph';
import { Golden, rng } from './_golden';

test('golden: engine/histogram_glyph', () => {
  const g = new Golden('engine_histogram_glyph');
  const r = rng(101);
  const special = [0, -0, 1, -1, NaN, Infinity, -Infinity, 1e300, 0.5];
  const n = () => (r() < 0.15 ? special[Math.floor(r() * special.length)]! : (r() < 0.5 ? Math.round((r() - 0.3) * 1000) : (r() - 0.3) * 1000));
  const pt = () => ({ x: n(), y: n() });
  g.add('computeBinGlyph', [{ x: 100, y: 50 }, { x: 140, y: 50 }], () => computeBinGlyph({ x: 100, y: 50 }, { x: 140, y: 50 }));
  for (let i = 0; i < 300; i++) {
    const a = pt(), b = r() < 0.1 ? { ...a } : pt();
    g.add('computeBinGlyph', [a, b], () => computeBinGlyph(a, b));
  }
  g.write();
});
