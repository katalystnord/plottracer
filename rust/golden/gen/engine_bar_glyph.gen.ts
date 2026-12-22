import { test } from 'vitest';
import { computeBarGlyph } from '../../../engine/barGlyph';
import { Golden, rng } from './_golden';

test('golden: engine/bar_glyph', () => {
  const g = new Golden('engine_bar_glyph');
  const r = rng(102);
  const special = [0, -0, 1, -1, NaN, Infinity, -Infinity, 300];
  const n = () => (r() < 0.1 ? special[Math.floor(r() * special.length)]! : (r() < 0.5 ? Math.round(r() * 600) : r() * 600 - 50));
  const pt = () => ({ x: n(), y: n() });
  // the TS tests' shapes: an upright bar on a baseline, a rotated one, and a bar clicked short of the axis
  const fixed: [unknown, unknown, number, boolean][] = [
    [{ x: 100, y: 200 }, { x: 140, y: 400 }, 400, false],
    [{ x: 100, y: 400 }, { x: 140, y: 200 }, 400, false],
    [{ x: 300, y: 100 }, { x: 80, y: 140 }, 80, true],
    [{ x: 100, y: 200 }, { x: 140, y: 380 }, 400, false],
    [{ x: 100, y: 200 }, { x: 140, y: 200 }, NaN, false],
    // corners equally far from the origin on either side: the tie keeps the first corner
    [{ x: 100, y: 300 }, { x: 140, y: 500 }, 400, false],
    [{ x: 300, y: 100 }, { x: 500, y: 140 }, 400, true],
    [{ x: 300, y: 100 }, { x: 300, y: 140 }, 400, true],
  ];
  for (const [a, b, base, rot] of fixed) g.add('computeBarGlyph', [a, b, base, rot], () => computeBarGlyph(a as never, b as never, base, rot));
  for (let i = 0; i < 400; i++) {
    const a = pt(), b = r() < 0.15 ? { x: n(), y: a.y } : pt();
    const base = r() < 0.2 ? special[Math.floor(r() * special.length)]! : (r() < 0.3 ? a.y : n());
    const rot = r() < 0.5;
    g.add('computeBarGlyph', [a, b, base, rot], () => computeBarGlyph(a, b, base, rot));
  }
  g.write();
});
