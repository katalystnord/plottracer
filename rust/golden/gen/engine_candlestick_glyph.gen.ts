import { test } from 'vitest';
import { computeCandlestickGlyph } from '../../../engine/candlestickGlyph';
import type { BoxPlotOrientation } from '../../../engine/boxPlotGlyph';
import { Golden, rng } from './_golden';

test('golden: engine/candlestick_glyph', () => {
  const g = new Golden('engine_candlestick_glyph');
  const r = rng(104);
  const RISING = { open: { x: 100, y: 200 }, high: { x: 100, y: 120 }, low: { x: 100, y: 230 }, close: { x: 100, y: 150 } };
  const fixed = [
    RISING,
    { ...RISING, open: RISING.close, close: RISING.open },
    // opened at its low: no lower wick
    { open: { x: 100, y: 230 }, high: { x: 100, y: 120 }, low: { x: 100, y: 230 }, close: { x: 100, y: 150 } },
    // a doji
    { open: { x: 100, y: 180 }, high: { x: 100, y: 120 }, low: { x: 100, y: 230 }, close: { x: 100, y: 180 } },
    // incoherent: high below low, body outside
    { open: { x: 100, y: 100 }, high: { x: 100, y: 230 }, low: { x: 100, y: 120 }, close: { x: 100, y: 90 } },
  ];
  for (const p of fixed) for (const o of ['vertical', 'horizontal'] as BoxPlotOrientation[]) g.add('computeCandlestickGlyph', [p, o], () => computeCandlestickGlyph(p, o));
  const n = () => (r() < 0.04 ? [NaN, Infinity, -0][Math.floor(r() * 3)]! : (r() < 0.6 ? Math.round(r() * 50) * 5 : r() * 600));
  for (let i = 0; i < 400; i++) {
    const c = r() * 500;
    const x = () => (r() < 0.6 ? c : c + (r() - 0.5) * 4);
    const vals = [n(), n(), n(), n()];
    if (r() < 0.5) vals.sort((a, b) => a - b); // often a coherent candle
    const [lo, b1, b2, hi] = vals as [number, number, number, number];
    const up = r() < 0.5;
    const p = { open: { x: x(), y: up ? b1 : b2 }, high: { x: x(), y: r() < 0.5 ? lo : hi }, low: { x: x(), y: r() < 0.5 ? hi : lo }, close: { x: x(), y: up ? b2 : b1 } };
    const o: BoxPlotOrientation = r() < 0.6 ? 'vertical' : 'horizontal';
    const q = o === 'vertical' ? p : { open: { x: p.open.y, y: p.open.x }, high: { x: p.high.y, y: p.high.x }, low: { x: p.low.y, y: p.low.x }, close: { x: p.close.y, y: p.close.x } };
    g.add('computeCandlestickGlyph', [q, o], () => computeCandlestickGlyph(q, o));
  }
  g.write();
});
