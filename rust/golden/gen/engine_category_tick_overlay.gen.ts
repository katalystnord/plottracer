import { test } from 'vitest';
import {
  CATEGORY_TICK_COLOR,
  CATEGORY_TICK_DRAG_HINT,
  CONVENTION_LABELS,
  categoryAidGlyphs,
  categoryRegenerateWarning,
  categoryStageLine,
  categoryTickDetectionMessage,
  categoryTickIndexFromId,
  categoryTickMarkers,
  outwardNormal,
} from '../../../engine/categoryTickOverlay';
import type { CategoryAxisPoint } from '../../../core/categoryAxis';
import { Golden, rng } from './_golden';

/** The category axis's drawn marks and handles for seeded axes (upright, turned, degenerate), and every line the
 * categorical stage says. */
test('golden: engine/category_tick_overlay', () => {
  const g = new Golden('engine_category_tick_overlay');
  const r = rng(396);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: readonly T[]): T => xs[int(xs.length)]!;

  g.add('constants', {}, () => ({ CATEGORY_TICK_COLOR, CATEGORY_TICK_DRAG_HINT, CONVENTION_LABELS }));

  for (let k = 0; k < 150; k++) {
    const shape = pick(['upright', 'turned', 'vertical', 'degenerate', 'none', 'nan']);
    const a: CategoryAxisPoint = { x: 50 + int(100), y: 300 + int(100) };
    const b: CategoryAxisPoint =
      shape === 'upright' ? { x: a.x + 200 + int(300), y: a.y }
      : shape === 'vertical' ? { x: a.x, y: a.y - 100 - int(200) }
      : shape === 'degenerate' ? { ...a }
      : shape === 'nan' ? { x: NaN, y: a.y }
      : { x: a.x + (r() - 0.3) * 400, y: a.y + (r() - 0.5) * 300 };
    const edges = shape === 'none' ? null : ([a, b] as const);
    const n = int(8);
    const tickPoints = Array.from({ length: n }, (_, i) => {
      const t = n > 1 ? i / (n - 1) : 0.5;
      return { x: a.x + (b.x - a.x) * t + (r() < 0.2 ? r() * 3 : 0), y: a.y + (b.y - a.y) * t };
    });
    const prefix = r() < 0.3 ? pick(['hmx:', 'hmy:']) : null;
    const tickId = prefix === null ? undefined : (i: number) => `${prefix}${i}`;
    const color = r() < 0.2 ? '#123456' : undefined;
    const offeredNames = r() < 0.4 ? tickPoints.map(() => pick([null, '', 'Apples', 'Pears', 'Q3 2024'])) : undefined;
    const input = { edges, tickPoints, prefix, color: color ?? null, offeredNames: offeredNames ?? null };
    const call = { edges, tickPoints, ...(tickId ? { tickId } : {}), ...(color ? { color } : {}), ...(offeredNames ? { offeredNames } : {}) };
    if (edges) g.add('outwardNormal', { edges }, () => outwardNormal(edges));
    g.add('categoryAidGlyphs', input, () => categoryAidGlyphs(call));
    g.add('categoryTickMarkers', input, () => categoryTickMarkers(call));
  }

  for (const id of ['categoryTick0', 'categoryTick12', 'categoryTick', 'categoryTick-1', 'categoryTick1a', 'xcategoryTick3', 'categoryTick007', 'categoryTick99999999999999999999', 'hmx:3', '']) {
    g.add('categoryTickIndexFromId', { id }, () => categoryTickIndexFromId(id));
  }
  for (const count of [0, 1, 2, 5, 12, 2.5]) {
    for (const declared of [true, false]) g.add('categoryStageLine', { count, declared }, () => categoryStageLine(count, declared));
  }
  g.add('categoryStageLine.default', { count: 3 }, () => categoryStageLine(3));
  for (const adj of [true, false]) g.add('categoryRegenerateWarning', { adj }, () => categoryRegenerateWarning(adj));
  for (const found of [0, 1, 2, 5]) {
    for (const expected of [1, 4, 5]) {
      for (const applied of [true, false]) g.add('categoryTickDetectionMessage', { found, expected, applied }, () => categoryTickDetectionMessage(found, expected, applied));
    }
  }
  g.write();
});
