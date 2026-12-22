import { test } from 'vitest';
import { resolveMeasureClick, scaleFromDraft, snapToNearestPoint } from '../../../engine/measureCapture';
import { Golden, rng } from './_golden';

test('golden: engine/measure_capture', () => {
  const g = new Golden('engine_measure_capture');
  const r = rng(305);
  const pick = <T,>(xs: T[]): T => xs[Math.floor(r() * xs.length)]!;
  const pt = () => ({ x: r() < 0.3 ? Math.round(r() * 400) : r() * 400, y: r() < 0.3 ? Math.round(r() * 400) : r() * 400 });
  for (let i = 0; i < 200; i++) {
    const points = Array.from({ length: Math.floor(r() * 6) }, () => ({ px: r() * 400, py: r() * 400 }));
    const q = r() < 0.5 && points.length ? { x: points[0]!.px + (r() - 0.5) * 30, y: points[0]!.py + (r() - 0.5) * 30 } : pt();
    const scale = pick([1, 2, 0.5, 0, -1, 1e-6, 10, 0.1]);
    g.add('snapToNearestPoint', [q.x, q.y, points, scale], () => snapToNearestPoint(q.x, q.y, points, scale));
  }
  // to_data: a linear map whose components may be null or missing, so the slope arithmetic sees what JS sees
  type Map = { ax: number; bx: number; ay: number; by: number; shape: 'both' | 'nullY' | 'nullX' | 'short' } | null;
  const toDataOf = (m: Map) => (m === null ? null : (x: number, y: number): (number | null)[] => {
    const dx = m.ax * x + m.bx, dy = m.ay * y + m.by;
    if (m.shape === 'nullY') return [dx, null];
    if (m.shape === 'nullX') return [null, dy];
    if (m.shape === 'short') return [dx];
    return [dx, dy];
  });
  for (let i = 0; i < 400; i++) {
    const pending = Array.from({ length: Math.floor(r() * 4) }, pt);
    const point = r() < 0.1 && pending.length ? { ...pending[0]! } : pt();
    const settingScale = r() < 0.2;
    const tool = pick(['distance', 'angle', 'area', 'slope', 'colour', null] as const);
    const slopeReady = r() < 0.8;
    const map: Map = r() < 0.15 ? null : { ax: pick([1, 2, -0.5, 0]), bx: r() * 10, ay: pick([-1, 0.25, 3]), by: r() * 10, shape: pick(['both', 'both', 'both', 'nullY', 'nullX', 'short'] as const) };
    g.add('resolveMeasureClick', [point, pending, settingScale, tool, slopeReady, map], () =>
      resolveMeasureClick({ point, pending, settingScale, tool, slopeReady, toData: toDataOf(map) }));
  }
  const drafts: [number | null, string, string][] = [
    [null, '5', 'mm'], [0, '5', 'mm'], [-3, '5', 'mm'], [NaN, '5', 'mm'], [Infinity, '5', 'mm'], [100, '5', 'mm'], [100, ' 2.5cm', ''],
    [100, '0', 'mm'], [100, '-1', 'mm'], [100, 'abc', 'mm'], [100, '', 'mm'], [100, '1e3', '  µm  '], [100, 'Infinity', 'x'], [37.5, '12', '\t'], [3, '.5e-2x', 'nm'],
  ];
  for (let i = 0; i < 40; i++) drafts.push([r() * 300, String(Math.round(r() * 1000) / 10), pick(['mm', '', ' in ', 'km'])]);
  for (const [d, v, u] of drafts) g.add('scaleFromDraft', [d, v, u], () => scaleFromDraft(d, v, u));
  g.write();
});
