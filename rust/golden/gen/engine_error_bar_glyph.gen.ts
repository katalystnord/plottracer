import { test } from 'vitest';
import { computeWhiskerGlyph } from '../../../engine/errorBarGlyph';
import { Golden, rng } from './_golden';

test('golden: engine/error_bar_glyph', () => {
  const g = new Golden('engine_error_bar_glyph');
  const r = rng(105);
  const n = () => (r() < 0.04 ? [NaN, Infinity, -0][Math.floor(r() * 3)]! : (r() < 0.5 ? Math.round(r() * 500) : r() * 500));
  const fixed: [unknown, unknown][] = [
    [{ x: 100, y: 100 }, { x: 100, y: 50 }],
    [{ x: 100, y: 100 }, { x: 100, y: 100 }],
    [{ x: 100, y: 100 }, { x: 100 + 1e-12, y: 100 }],
    [{ x: 0, y: 0 }, { x: 30, y: 40 }],
  ];
  for (const [d, c] of fixed) g.add('computeWhiskerGlyph', [d, c], () => computeWhiskerGlyph(d as never, c as never));
  for (let i = 0; i < 300; i++) {
    const d = { x: n(), y: n() };
    const c = r() < 0.3 ? { x: d.x, y: n() } : r() < 0.1 ? { ...d } : { x: n(), y: n() };
    g.add('computeWhiskerGlyph', [d, c], () => computeWhiskerGlyph(d, c));
  }
  g.write();
});
