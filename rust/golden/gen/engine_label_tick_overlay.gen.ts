import { test } from 'vitest';
import { labelTickFromId, labelTickGlyphs, labelTickMarkers, moveLabelTick } from '../../../engine/labelTickOverlay';
import type { AxesFromLabels, AxisFromLabels } from '../../../engine/labelCalibration';
import { Golden, rng } from './_golden';

/** The read tick marks drawn and dragged, for seeded reads: every side, refused axes, reads with and without
 * corner points, and drops inside, beyond and across the neighbors. */
test('golden: engine/label_tick_overlay', () => {
  const g = new Golden('engine_label_tick_overlay');
  const r = rng(9701);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: readonly T[]): T => xs[int(xs.length)]!;
  const box = { x0: 1, y0: 2, x1: 3, y1: 4 };

  const axis = (a: 'x' | 'y'): AxisFromLabels => {
    const n = int(6);
    const base = 50 + int(400);
    const ticks: [number, number][] = Array.from({ length: n }, () => {
      const along = 20 + r() * 500;
      const across = base + (r() < 0.2 ? r() * 4 - 2 : 0);
      return a === 'x' ? [along, across] : [across, along];
    });
    if (r() < 0.1 && n > 1) ticks[1] = [...ticks[0]!];
    const pairs = ticks.map((t, i) => ({ value: i * 10, label: String(i * 10), labelBox: box, tick: t }));
    if (r() < 0.15) return { axis: a, ok: false, reason: 'not read', pairs, unused: [] };
    const side = a === 'x' ? pick(['bottom', 'top'] as const) : pick(['left', 'right'] as const);
    return { axis: a, ok: true, log: r() < 0.3, side, second: null, pairs, unused: [] };
  };

  for (let k = 0; k < 220; k++) {
    const x = axis('x');
    const y = axis('y');
    const points: AxesFromLabels['points'] =
      r() < 0.4
        ? Array.from({ length: pick([4, 4, 4, 2, 1]) }, () => ({ px: r() * 600, py: r() * 600, x: 0, y: 0 }))
        : null;
    const read: AxesFromLabels = { x, y, points };
    g.add('labelTickGlyphs', { read }, () => labelTickGlyphs(read));
    g.add('labelTickMarkers', { read }, () => labelTickMarkers(read));
    for (let j = 0; j < 3; j++) {
      const ax = pick(['x', 'y'] as const);
      const n = read[ax].pairs.length;
      const id = r() < 0.1 ? pick(['labelTick:z:0', 'region:0:tl', `labelTick:${ax}:${n + 1}`, `labelTick:${ax}:00`]) : `labelTick:${ax}:${int(Math.max(n, 1))}`;
      const drop = r() < 0.05 ? { x: NaN, y: 3 } : { x: r() * 600, y: r() * 600 };
      g.add('moveLabelTick', { read, id, drop }, () => moveLabelTick(read, id, drop));
    }
  }
  for (const id of ['labelTick:x:0', 'labelTick:y:12', 'labelTick:z:1', 'labelTick:x:', 'labelTick:x:1a', 'xlabelTick:x:1', 'labelTick:y:007', 'labelTick:x:99999999999999999999', 'labelTick:x:-1', 'labelTick:x:1\n', '']) {
    g.add('labelTickFromId', { id }, () => labelTickFromId(id));
  }
  g.write();
});
