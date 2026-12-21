import { test } from 'vitest';
import {
  cellIndexAt,
  cellsOf,
  checkDividers,
  dividersFromParams,
  equalDividers,
  gridParamsFrom,
  insertDivider,
  isPositionOnKey,
  moveDivider,
  removeDivider,
  type SpanMap,
} from '../../../core/heatmapGrid';
import { Golden, rng } from './_golden';

/**
 * A SpanMap is named by kind and rebuilt in the Rust test: `log` measures along a log axis between v1 and v2 (what
 * the engine's axisPositionMap gives on a log heatmap axis), `nan` answers NaN as a projector that cannot place a
 * point would.
 */
function mapOf(kind: string | null, v1: number, v2: number): SpanMap | undefined {
  if (kind === 'log') return { toParam: (v) => Math.log(v / v1) / Math.log(v2 / v1), toValue: (t) => v1 * (v2 / v1) ** t };
  if (kind === 'nan') return { toParam: () => NaN, toValue: () => NaN };
  return undefined;
}

test('golden: model/heatmap_grid', () => {
  const g = new Golden('heatmap_grid');
  const r = rng(23);
  const int = (lo: number, hi: number) => lo + Math.floor(r() * (hi - lo + 1));
  const val = () => {
    const k = r();
    if (k < 0.05) return [NaN, Infinity, -Infinity][int(0, 2)]!;
    if (k < 0.45) return int(-10, 60);
    return Math.round((r() * 120 - 20) * 1e4) / 1e4;
  };
  const list = (): number[] => {
    const k = r();
    const n = int(0, 7);
    if (k < 0.5) {
      // a usable ascending grid, sometimes with a near-coincident pair
      const xs = equalDividers(int(-5, 5), int(6, 50), Math.max(1, n)) ?? [0, 1];
      if (r() < 0.1) xs.push(xs[xs.length - 1]! + 5e-10);
      if (r() < 0.1) xs.push(xs[0]! + 2e-9);
      return xs;
    }
    return Array.from({ length: n }, val);
  };
  for (let i = 0; i < 500; i++) {
    const a = list(), b = list();
    g.add('checkDividers', [a], () => checkDividers(a));
    const from = val(), to = r() < 0.08 ? from : val();
    const count = r() < 0.12 ? [0, -1, 1.5, NaN][int(0, 3)]! : int(1, 9);
    g.add('equalDividers', [from, to, count], () => equalDividers(from, to, count));
    const sorted = checkDividers(a).dividers ?? a;
    const idx = r() < 0.12 ? [-1, sorted.length, 0.5, NaN][int(0, 3)]! : int(0, Math.max(0, sorted.length - 1));
    const neighbour = sorted[Math.min(sorted.length - 1, Math.max(0, (idx as number) + (r() < 0.5 ? -1 : 1)))];
    const v = r() < 0.2 && neighbour !== undefined ? neighbour + (r() - 0.5) * 4e-9 : val();
    g.add('moveDivider', [sorted, idx, v], () => moveDivider(sorted, idx, v));
    const finite = sorted.filter((x) => Number.isFinite(x));
    const ins = r() < 0.15 && finite.length ? finite[0]! + (r() - 0.5) * 2e-9 : val();
    g.add('insertDivider', [finite, ins], () => insertDivider(finite, ins));
    g.add('removeDivider', [sorted, idx], () => removeDivider(sorted, idx));
    g.add('cellsOf', [a, b], () => cellsOf(a, b));
    const x = r() < 0.2 && a.length ? a[int(0, a.length - 1)]! : val();
    const y = r() < 0.2 && b.length ? b[int(0, b.length - 1)]! : val();
    g.add('cellIndexAt', [a, b, x, y], () => cellIndexAt(a, b, x, y));
    const t = r() < 0.2 ? [0, 1, -0, 1 + 1e-12, -1e-12][int(0, 4)]! : r() * 1.4 - 0.2;
    g.add('isPositionOnKey', [t], () => isPositionOnKey(t));
    // the parametric store, linear and through a map
    const kind = r() < 0.5 ? null : r() < 0.85 ? 'log' : 'nan';
    const v1 = kind === 'log' ? int(1, 10) : val();
    const v2 = kind === 'log' ? int(11, 10000) : r() < 0.08 ? v1 : val();
    const divs = kind === 'log' && r() < 0.8 ? a.map((d) => Math.abs(d) + 0.5) : a;
    g.add('gridParamsFrom', [divs, v1, v2, kind], () => gridParamsFrom(divs, v1, v2, mapOf(kind, v1, v2)));
    const params = gridParamsFrom(divs, v1, v2, mapOf(kind, v1, v2)) ?? b;
    g.add('dividersFromParams', [params, v1, v2, kind], () => dividersFromParams(params, v1, v2, mapOf(kind, v1, v2)));
  }
  g.write();
});
