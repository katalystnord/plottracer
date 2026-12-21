import { test } from 'vitest';
import {
  measurementPixelValue,
  measurementValue,
  slopeDeltas,
  RECORDED_MEASURE_TOOLS,
  type MeasureTool,
} from '../../../core/measurementValues';
import { Golden, rng } from './_golden';

/**
 * Axes arrive as a named kind the Rust test rebuilds: `linear` (a per-axis affine map), `log` (x = 10^(px/100)),
 * `short` (one component only, so the slope is refused) and `empty`.
 */
type AxesSpec = { kind: 'linear'; ax: number; bx: number; ay: number; by: number } | { kind: 'log' | 'short' | 'empty' } | null;

function axesOf(spec: AxesSpec) {
  if (!spec) return null;
  switch (spec.kind) {
    case 'linear': return { pixelToData: (px: number, py: number) => [spec.ax * px + spec.bx, spec.ay * py + spec.by] };
    case 'log': return { pixelToData: (px: number, py: number) => [10 ** (px / 100), py * 2] };
    case 'short': return { pixelToData: (px: number) => [px] };
    case 'empty': return { pixelToData: () => [] as number[] };
  }
}

test('golden: model/measurement_values', () => {
  const g = new Golden('measurement_values');
  const r = rng(5);
  const coord = () => (r() < 0.04 ? [NaN, Infinity, -0][Math.floor(r() * 3)]! : (r() - 0.2) * 500);
  const tools: MeasureTool[] = ['distance', 'angle', 'area', 'slope'];
  for (let i = 0; i < 600; i++) {
    const tool = tools[Math.floor(r() * 4)]!;
    const n = Math.floor(r() * 7);
    const points = Array.from({ length: n }, () => ({ x: coord(), y: coord() }));
    // a vertical secant, now and then
    if (n >= 2 && r() < 0.1) points[1]!.x = points[0]!.x;
    const scale = r() < 0.5 ? null : { unitPerPx: r() < 0.1 ? 0 : r() * 3, unit: ['mm', 'µm', 'in', ''][Math.floor(r() * 4)]! };
    const k = r();
    const axes: AxesSpec =
      k < 0.2 ? null : k < 0.6 ? { kind: 'linear', ax: (r() - 0.5) * 4, bx: r() * 100, ay: -(r() * 3), by: r() * 50 } : k < 0.8 ? { kind: 'log' } : k < 0.9 ? { kind: 'short' } : { kind: 'empty' };
    const noCtx = r() < 0.1;
    g.add('measurementValue', { tool, points, scale, axes, noCtx }, () =>
      noCtx ? measurementValue(tool, points) : measurementValue(tool, points, { scale, axes: axesOf(axes) }));
    g.add('slopeDeltas', { points, axes }, () => slopeDeltas(points, axesOf(axes)));
    g.add('measurementPixelValue', { tool, points }, () => measurementPixelValue(tool, points));
  }
  // the agreed cases: a near-straight angle, full precision, a scale arriving later
  const straight = [{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 200, y: 1e-9 }];
  g.add('measurementValue', { tool: 'angle', points: straight, scale: null, axes: null, noCtx: true }, () => measurementValue('angle', straight));
  g.add('recordedTools', [], () => [...RECORDED_MEASURE_TOOLS]);
  g.write();
});
