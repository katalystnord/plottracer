import { test } from 'vitest';
import { computeBoxPlotGlyph, type BoxPlotOrientation } from '../../../engine/boxPlotGlyph';
import { Golden, rng } from './_golden';

test('golden: engine/box_plot_glyph', () => {
  const g = new Golden('engine_box_plot_glyph');
  const r = rng(103);
  const n = () => (r() < 0.05 ? [NaN, Infinity, -0][Math.floor(r() * 3)]! : (r() < 0.5 ? Math.round(r() * 800) : r() * 800 - 100));
  const pt = () => ({ x: n(), y: n() });
  const tidy = { min: { x: 100, y: 400 }, q1: { x: 100, y: 330 }, median: { x: 100, y: 300 }, q3: { x: 100, y: 260 }, max: { x: 100, y: 200 } };
  for (const o of ['vertical', 'horizontal'] as BoxPlotOrientation[]) g.add('computeBoxPlotGlyph', [tidy, o], () => computeBoxPlotGlyph(tidy, o));
  for (let i = 0; i < 300; i++) {
    const c = n();
    const wobble = () => c + (r() - 0.5) * 6;
    const p = r() < 0.5
      ? { min: { x: wobble(), y: n() }, q1: { x: wobble(), y: n() }, median: { x: wobble(), y: n() }, q3: { x: wobble(), y: n() }, max: { x: wobble(), y: n() } }
      : { min: pt(), q1: pt(), median: pt(), q3: pt(), max: pt() };
    const o: BoxPlotOrientation = r() < 0.5 ? 'vertical' : 'horizontal';
    g.add('computeBoxPlotGlyph', [p, o], () => computeBoxPlotGlyph(p, o));
  }
  g.write();
});
