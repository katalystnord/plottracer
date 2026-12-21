import { test } from 'vitest';
import { CategoryAxis } from '../../../core/categoryAxis';
import type { CategoryAxisPoint } from '../../../core/bandedAxis';
import { Golden, encode, rng } from './_golden';

/** CategoryAxis as SEQUENCES of operations, with the observable state after each step. */
type Op = { op: string; args: unknown[] };

function state(c: CategoryAxis) {
  return {
    name: c.name,
    categories: c.getCategories(),
    count: c.getCategoryCount(),
    edges: c.getAxisEdges(),
    hasGeometry: c.hasGeometry(),
    marked: c.categoriesMarked(),
    clicked: c.getClicked(),
    convention: c.getConvention(),
    ticks: c.getTickParams(),
    tickPoints: c.getTickPoints(),
    dividers: c.getDividerParams(),
    dividerPoints: c.getDividerPoints(),
    adjusted: c.hasAdjustments(),
    stale: c.ticksAreStale(),
    declared: c.hasDeclaredCount(),
  };
}

function apply(c: CategoryAxis, { op, args }: Op): unknown {
  const a = args as any[];
  switch (op) {
    case 'addCategory': return c.addCategory(a[0]);
    case 'renameCategory': return c.renameCategory(a[0], a[1]);
    case 'getCategoryIndex': return c.getCategoryIndex(a[0]);
    case 'reorderCategories': return c.reorderCategories(a[0]);
    case 'removeCategory': return c.removeCategory(a[0]);
    case 'setAxisEdges': return c.setAxisEdges(a[0], a[1]);
    case 'markCategories': return c.markCategories();
    case 'setClicked': return c.setClicked(a[0]);
    case 'setConvention': return c.setConvention(a[0]);
    case 'setCategoryCount': return c.setCategoryCount(a[0]);
    case 'regenerateTicks': return c.regenerateTicks();
    case 'restoreTickParams': return a.length > 1 ? c.restoreTickParams(a[0], a[1]) : c.restoreTickParams(a[0]);
    case 'markCountDeclared': return c.markCountDeclared();
    case 'moveTick': return c.moveTick(a[0], a[1]);
    case 'bandIndexAt': return c.bandIndexAt(a[0]);
    case 'bandCoordinateAt': return c.bandCoordinateAt(a[0]);
    default: throw new Error(op);
  }
}

test('golden: model/category_axis', () => {
  const g = new Golden('category_axis');
  const r = rng(19);
  const int = (lo: number, hi: number) => lo + Math.floor(r() * (hi - lo + 1));
  const coord = () => {
    const k = r();
    if (k < 0.03) return [NaN, Infinity, 1e308][int(0, 2)]!;
    if (k < 0.5) return int(-20, 520);
    return Math.round((r() * 540 - 20) * 1000) / 1000;
  };
  const pt = (): CategoryAxisPoint => ({ x: coord(), y: coord() });
  const edgePair = (): [CategoryAxisPoint, CategoryAxisPoint] => {
    const k = r();
    const a = pt();
    if (k < 0.08) return [a, { ...a }];
    if (k < 0.11) return [{ x: 0, y: 0 }, { x: 5e-324, y: 0 }];
    if (k < 0.45) return [a, { x: coord(), y: a.y }];
    return [a, pt()];
  };
  const names = ['A', 'B', '2019', '', 'Control', 'A'];
  const badIndex = () => [-1, 0.5, NaN, 99][int(0, 3)]!;

  for (let s = 0; s < 220; s++) {
    const ops: Op[] = [];
    const c = new CategoryAxis();
    const steps = int(6, 24);
    for (let i = 0; i < steps; i++) {
      const n = c.getCategoryCount();
      const ticks = c.getTickParams().length;
      const k = r();
      let o: Op;
      if (k < 0.1) o = { op: 'addCategory', args: [names[int(0, 5)]] };
      else if (k < 0.15) o = { op: 'renameCategory', args: [r() < 0.2 ? badIndex() : int(0, n), names[int(0, 5)]] };
      else if (k < 0.18) o = { op: 'getCategoryIndex', args: [names[int(0, 5)]] };
      else if (k < 0.22) {
        const order = Array.from({ length: n }, (_, j) => j).sort(() => r() - 0.5) as number[];
        const bad = r();
        if (bad < 0.1 && n > 1) order[0] = order[1]!;
        else if (bad < 0.15) order.push(n);
        else if (bad < 0.2 && n > 0) order[0] = 0.5;
        o = { op: 'reorderCategories', args: [order] };
      } else if (k < 0.25) o = { op: 'removeCategory', args: [r() < 0.3 ? badIndex() : int(0, n)] };
      else if (k < 0.36 || (!c.hasGeometry() && k < 0.5)) o = { op: 'setAxisEdges', args: edgePair() };
      else if (k < 0.38) o = { op: 'markCategories', args: [] };
      else if (k < 0.4) o = { op: 'setClicked', args: [r() < 0.5 ? 'edges' : 'ticks'] };
      else if (k < 0.46) o = { op: 'setConvention', args: [r() < 0.06 ? 'between' : r() < 0.5 ? 'centred' : 'edge'] };
      else if (k < 0.56) o = { op: 'setCategoryCount', args: [r() < 0.12 ? [0, -2, 1.5, NaN][int(0, 3)] : int(1, 10)] };
      else if (k < 0.59) o = { op: 'regenerateTicks', args: [] };
      else if (k < 0.66) {
        const cur = [...c.getTickParams()];
        const kk = r();
        if (kk < 0.2 && cur.length) cur[int(0, cur.length - 1)] = [NaN, 0, 1, 1.5][int(0, 3)]!;
        else if (kk < 0.3) cur.pop();
        else if (kk < 0.4 && cur.length > 1) cur[1] = cur[0]! + 1e-6;
        o = { op: 'restoreTickParams', args: r() < 0.5 ? [cur] : [cur, r() < 0.5] };
      } else if (k < 0.68) o = { op: 'markCountDeclared', args: [] };
      else if (k < 0.85) o = { op: 'moveTick', args: [r() < 0.1 ? badIndex() : int(0, Math.max(0, ticks - 1)), pt()] };
      else if (k < 0.93) o = { op: 'bandIndexAt', args: [pt()] };
      else o = { op: 'bandCoordinateAt', args: [pt()] };
      apply(c, o);
      ops.push(o);
    }
    g.add('sequence', ops, () => {
      const fresh = new CategoryAxis();
      const out: unknown[] = [encode({ ret: undefined, state: state(fresh) })];
      for (const o of ops) {
        const ret = apply(fresh, o);
        out.push(encode({ ret, state: state(fresh) }));
      }
      return out;
    });
  }

  // agreed cases from core/__tests__/categoryAxis.test.ts: a drag against its neighbor rounds DOWN, and the load
  // door must still accept the set it produced
  const H = (x: number) => ({ x, y: 100 });
  for (const n of [2, 3, 4, 7, 12, 24]) {
    for (const idx of [0, 1]) {
      const ops: Op[] = [
        { op: 'setAxisEdges', args: [H(0), H(1000)] },
        { op: 'setCategoryCount', args: [n] },
        { op: 'moveTick', args: [idx, H(idx === 0 ? 2000 : -2000)] },
      ];
      g.add('dragThenRestore', ops, () => {
        const c = new CategoryAxis();
        for (const o of ops) apply(c, o);
        const ticks = [...c.getTickParams()];
        const d = new CategoryAxis();
        d.setAxisEdges(H(0), H(1000));
        d.setCategoryCount(n);
        return { ticks, restored: d.restoreTickParams(ticks, true), after: d.getTickParams() };
      });
    }
  }
  g.write();
});
