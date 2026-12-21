import { test } from 'vitest';
import {
  BandedAxis,
  bandCoordinateForParam,
  bandIndexForParam,
  bandIndexIn,
  dividerParamsFrom,
  edgesFromClicks,
  generateTickParams,
  paramAtPoint,
  paramOfSpan,
  pointAtParam,
  tickCountFor,
  valueOfSpan,
  type CategoryAxisPoint,
  type TickConvention,
} from '../../../core/bandedAxis';
import { Golden, encode, rng } from './_golden';

/**
 * The free functions on seeded inputs, and BandedAxis as SEQUENCES of operations with the observable state after
 * each step. Points are often snapped to whole pixels so the clamps and refusals are reached, not only the open
 * interior.
 */
type Op = { op: string; args: unknown[] };

function state(b: BandedAxis) {
  return {
    edges: b.getEdges(),
    hasGeometry: b.hasGeometry(),
    convention: b.getConvention(),
    count: b.getCount(),
    ticks: b.getTickParams(),
    tickPoints: b.getTickPoints(),
    dividers: b.getDividerParams(),
    dividerPoints: b.getDividerPoints(),
    adjusted: b.hasAdjustments(),
    stale: b.ticksAreStale(),
  };
}

function apply(b: BandedAxis, { op, args }: Op): unknown {
  const a = args as any[];
  switch (op) {
    case 'setEdges': return b.setEdges(a[0], a[1]);
    case 'moveEdges': return b.moveEdges(a[0], a[1]);
    case 'setConvention': return b.setConvention(a[0]);
    case 'setCount': return b.setCount(a[0]);
    case 'clearBands': return b.clearBands();
    case 'regenerate': return b.regenerate();
    case 'restoreTickParams': return a.length > 1 ? b.restoreTickParams(a[0], a[1]) : b.restoreTickParams(a[0]);
    case 'moveTick': return b.moveTick(a[0], a[1]);
    case 'bandIndexAt': return b.bandIndexAt(a[0]);
    case 'bandCoordinateAt': return b.bandCoordinateAt(a[0]);
    default: throw new Error(op);
  }
}

function sequenceGenerators(r: () => number) {
  const int = (lo: number, hi: number) => lo + Math.floor(r() * (hi - lo + 1));
  const coord = () => {
    const k = r();
    if (k < 0.04) return [NaN, Infinity, 1e308, -1e308][int(0, 3)]!;
    if (k < 0.5) return int(-20, 520);
    return Math.round((r() * 540 - 20) * 1000) / 1000;
  };
  const pt = (): CategoryAxisPoint => ({ x: coord(), y: coord() });
  const edgePair = (): [CategoryAxisPoint, CategoryAxisPoint] => {
    const k = r();
    const a = pt();
    if (k < 0.08) return [a, { ...a }]; // coincident
    if (k < 0.12) return [{ x: 0, y: 0 }, { x: 5e-324, y: 0 }]; // denormally short
    if (k < 0.4) return [a, { x: coord(), y: a.y }]; // horizontal
    if (k < 0.6) return [a, { x: a.x, y: coord() }]; // vertical
    return [a, pt()];
  };
  const count = () => (r() < 0.12 ? [0, -1, 2.5, NaN, Infinity][int(0, 4)]! : int(1, 12));
  const convention = (): unknown => (r() < 0.06 ? 'centered' : r() < 0.5 ? 'centred' : 'edge');
  return { int, coord, pt, edgePair, count, convention };
}

test('golden: model/banded_axis', () => {
  const g = new Golden('banded_axis');
  const r = rng(17);
  const { int, coord, pt, edgePair, count, convention } = sequenceGenerators(r);
  const conv = (): TickConvention => (r() < 0.5 ? 'centred' : 'edge');
  const param = () => (r() < 0.08 ? [NaN, Infinity, -Infinity, 0, 1][int(0, 4)]! : r() * 1.6 - 0.3);
  const sortedList = () => {
    const n = int(0, 7);
    const xs = Array.from({ length: n }, () => r());
    xs.sort((a, b) => a - b);
    return xs;
  };

  for (let i = 0; i < 300; i++) {
    const c = conv(), n = count();
    g.add('tickCountFor', [c, n], () => tickCountFor(c, n));
    g.add('generateTickParams', [c, n], () => generateTickParams(c, n));
    const ticks = sortedList();
    g.add('dividerParamsFrom', [c, ticks], () => dividerParamsFrom(c, ticks));
    const dividers = r() < 0.7 ? dividerParamsFrom(c, ticks) : sortedList();
    if (r() < 0.05 && dividers.length > 1) dividers[1] = NaN;
    const t = param();
    g.add('bandIndexForParam', [t, dividers], () => bandIndexForParam(t, dividers));
    g.add('bandCoordinateForParam', [t, dividers], () => bandCoordinateForParam(t, dividers));
    const policy = r() < 0.5 ? 'clamp' : 'refuse';
    g.add('bandIndexIn', [dividers, t, policy], () => bandIndexIn(dividers, t, policy as 'clamp'));
    const v = coord(), from = coord(), to = r() < 0.1 ? from : coord();
    g.add('paramOfSpan', [v, from, to], () => paramOfSpan(v, from, to));
    g.add('valueOfSpan', [t, from, to], () => valueOfSpan(t, from, to));
    const edges = edgePair();
    g.add('pointAtParam', [edges, t], () => pointAtParam(edges, t));
    const p = pt();
    g.add('paramAtPoint', [edges, p], () => paramAtPoint(edges, p));
    const clicked = r() < 0.3 ? 'edges' : 'ticks';
    g.add('edgesFromClicks', [edges[0], edges[1], n, c, clicked], () => edgesFromClicks(edges[0], edges[1], n, c, clicked));
  }
  // the agreed cases of core/__tests__/bandedAxis.test.ts
  const five = [0, 0.2, 0.4, 0.6, 0.8, 1];
  for (const v of [-1, 0, 0.1, 0.2, 0.99, 1, 1.5, NaN, Infinity]) {
    g.add('bandIndexIn', [five, v, 'clamp'], () => bandIndexIn(five, v, 'clamp'));
    g.add('bandIndexIn', [five, v, 'refuse'], () => bandIndexIn(five, v, 'refuse'));
  }
  g.add('bandIndexIn', [[0], 0, 'clamp'], () => bandIndexIn([0], 0, 'clamp'));
  g.add('bandIndexIn', [[], 0, 'refuse'], () => bandIndexIn([], 0, 'refuse'));

  for (let s = 0; s < 220; s++) {
    const ops: Op[] = [];
    const b = new BandedAxis();
    const steps = int(6, 22);
    for (let i = 0; i < steps; i++) {
      const k = r();
      const ticks = b.getTickParams().length;
      let o: Op;
      if (k < 0.15 || (!b.hasGeometry() && k < 0.5)) o = { op: 'setEdges', args: edgePair() };
      else if (k < 0.22) o = { op: 'moveEdges', args: edgePair() };
      else if (k < 0.3) o = { op: 'setConvention', args: [convention()] };
      else if (k < 0.42) o = { op: 'setCount', args: [count()] };
      else if (k < 0.44) o = { op: 'clearBands', args: [] };
      else if (k < 0.47) o = { op: 'regenerate', args: [] };
      else if (k < 0.55) {
        // a restore: the current ticks, a drag-produced set, or a corrupted one
        const cur = [...b.getTickParams()];
        const kk = r();
        if (kk < 0.2 && cur.length) cur[int(0, cur.length - 1)] = [NaN, 0, 1, -0.1, 1.2][int(0, 4)]!;
        else if (kk < 0.3) cur.push(0.5);
        else if (kk < 0.4 && cur.length > 1) cur[1] = cur[0]! + 5e-7;
        else if (kk < 0.5 && cur.length > 1) cur[1] = cur[0]! + 1e-6;
        else if (kk < 0.55 && cur.length > 1) cur.reverse();
        o = { op: 'restoreTickParams', args: r() < 0.5 ? [cur] : [cur, r() < 0.5] };
      } else if (k < 0.8) {
        const idx = r() < 0.1 ? [-1, ticks, 0.5, NaN][int(0, 3)]! : int(0, Math.max(0, ticks - 1));
        o = { op: 'moveTick', args: [idx, r() < 0.05 ? { x: 1e308, y: 1e308 } : pt()] };
      } else if (k < 0.9) o = { op: 'bandIndexAt', args: [pt()] };
      else o = { op: 'bandCoordinateAt', args: [pt()] };
      apply(b, o);
      ops.push(o);
    }
    g.add('sequence', ops, () => {
      const fresh = new BandedAxis();
      const out: unknown[] = [encode({ ret: undefined, state: state(fresh) })];
      for (const o of ops) {
        const ret = apply(fresh, o);
        out.push(encode({ ret, state: state(fresh) }));
      }
      return out;
    });
  }
  g.write();
});
