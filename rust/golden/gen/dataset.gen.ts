import { test } from 'vitest';
import { Dataset } from '../../../core/dataset';
import { Golden, rng, encode } from './_golden';

/**
 * Dataset is stateful, so a case is a SEQUENCE of operations: `input` is the list of { op, args }, `output` the
 * return value and the whole observable state after each step. Coordinates carry two decimals, so they read back
 * exactly through serde_json and a radius comparison cannot flip on a parse.
 *
 * Holes in the tuple list (addEmptyTupleAt past the end) appear only in the hand-written sequences, and only with
 * the operations that do not iterate the list: the TypeScript throws a TypeError from the iterating ones there, which
 * the Rust deliberately does not reproduce.
 */
type Op = { op: string; args: unknown[] };

function state(d: Dataset) {
  return {
    count: d.getCount(),
    hasMetadata: d.hasMetadata(),
    points: d.getAllPixels().map((p) => ({ x: p.x, y: p.y, metadata: p.metadata })),
    tuples: d.getAllTuples(),
    tupleCount: d.getTupleCount(),
    slotNames: d.getSlotNames(),
    hasSlots: d.hasSlots(),
    pointGroupsCount: d.getPointGroupsCount(),
    metadataKeys: d.getMetadataKeys(),
    seriesMetadata: d.getMetadata(),
  };
}

function apply(d: Dataset, { op, args }: Op): unknown {
  const a = args as any[];
  switch (op) {
    case 'addPixel': return a.length > 2 ? d.addPixel(a[0], a[1], a[2]) : d.addPixel(a[0], a[1]);
    case 'insertPixel': return a.length > 3 ? d.insertPixel(a[0], a[1], a[2], a[3]) : d.insertPixel(a[0], a[1], a[2]);
    case 'getPixel': return d.getPixel(a[0]);
    case 'setPixelAt': return d.setPixelAt(a[0], a[1], a[2]);
    case 'setMetadataAt': return d.setMetadataAt(a[0], a[1]);
    case 'removePixelAtIndex': return d.removePixelAtIndex(a[0]);
    case 'removeLastPixel': return d.removeLastPixel();
    case 'findNearestPixel': return d.findNearestPixel(a[0], a[1], a[2]);
    case 'removeNearestPixel': return d.removeNearestPixel(a[0], a[1], a[2]);
    case 'clearAll': return d.clearAll();
    case 'reorderPixels': return d.reorderPixels(a[0]);
    case 'setSlotNames': return d.setSlotNames(a[0]);
    case 'adoptSlots': return d.adoptSlots(a[0]);
    case 'getSlotIndexInTuple': return d.getSlotIndexInTuple(a[0], a[1]);
    case 'getPixelIndexesInGroup': return d.getPixelIndexesInGroup(a[0]);
    case 'removeSlotFromTuples': return d.removeSlotFromTuples(a[0]);
    case 'addTuple': return d.addTuple(a[0]);
    case 'addEmptyTupleAt': return d.addEmptyTupleAt(a[0]);
    case 'addToTupleAt': return d.addToTupleAt(a[0], a[1], a[2]);
    case 'swapTupleSlots': return d.swapTupleSlots(a[0], a[1], a[2]);
    case 'removeTuple': return d.removeTuple(a[0]);
    case 'removeFromTupleAt': return d.removeFromTupleAt(a[0], a[1]);
    case 'getTupleIndex': return d.getTupleIndex(a[0]);
    case 'getTuple': return d.getTuple(a[0]);
    case 'getTupleCount': return d.getTupleCount();
    case 'isTupleEmpty': return d.isTupleEmpty(a[0]);
    case 'refreshTuplesAfterGroupAdd': return d.refreshTuplesAfterGroupAdd(a[0]);
    case 'refreshTuplesAfterPixelRemoval': return d.refreshTuplesAfterPixelRemoval(a[0]);
    case 'setMetadataKeys': return d.setMetadataKeys(a[0]);
    case 'setMetadata': return d.setMetadata(a[0]);
    default: throw new Error(`unknown op ${op}`);
  }
}

function run(g: Golden, ops: Op[]): void {
  g.add('sequence', ops, () => {
    const d = new Dataset();
    const steps: unknown[] = [encode({ ret: undefined, state: state(d), name: d.name, variableNames: d.variableNames, color: d.colorRGB.serialize() })];
    for (const o of ops) {
      let ret: unknown;
      try {
        ret = encode(apply(d, o));
      } catch (e) {
        ret = { __throws__: e instanceof Error ? e.message : String(e) };
      }
      // encode now: later steps mutate the same arrays
      steps.push(encode({ ret, state: state(d) }));
    }
    return steps;
  });
}

test('golden: model/dataset', () => {
  const g = new Golden('dataset');
  const r = rng(7);
  const int = (lo: number, hi: number) => lo + Math.floor(r() * (hi - lo + 1));
  const coord = () => (r() < 0.05 ? [NaN, Infinity, -0][int(0, 2)] : Math.round((r() * 400 - 50) * 100) / 100);
  const meta = (): unknown[] => {
    const k = r();
    if (k < 0.4) return [];
    if (k < 0.55) return [null];
    if (k < 0.65) return [undefined];
    const m: Record<string, unknown> = {};
    if (r() < 0.6) m.categoryIndex = int(0, 5);
    if (r() < 0.4) m.label = ['a', 'B', '2019', ''][int(0, 3)];
    if (r() < 0.2) m.nested = { v: [1, 2, int(0, 9)], ok: r() < 0.5, nil: null };
    return [m];
  };
  const names = () => Array.from({ length: int(0, 4) }, (_, i) => ['lower', 'upper', 'mean', 'q1', 'q3'][i]!);
  const tlen = (d: Dataset) => d.getTupleCount();

  for (let s = 0; s < 110; s++) {
    const d = new Dataset(); // shadow model, so the generator can bias indexes toward valid ones
    const ops: Op[] = [];
    const steps = int(10, 26);
    for (let i = 0; i < steps; i++) {
      const n = d.getCount();
      const slots = d.getSlotNames().length;
      const k = r();
      let o: Op;
      if (k < 0.22 || n === 0) o = { op: 'addPixel', args: [coord(), coord(), ...meta()] };
      else if (k < 0.27) o = { op: 'insertPixel', args: [int(-3, n + 2), coord(), coord(), ...meta()] };
      else if (k < 0.3) o = { op: 'getPixel', args: [int(-1, n)] };
      else if (k < 0.33) o = { op: 'setPixelAt', args: [int(-1, n), coord(), coord()] };
      else if (k < 0.36) o = { op: 'setMetadataAt', args: [int(-1, n), meta()[0] ?? null] };
      else if (k < 0.39) o = { op: 'removePixelAtIndex', args: [int(-1, n)] };
      else if (k < 0.41) o = { op: 'removeLastPixel', args: [] };
      else if (k < 0.45) {
        const t = r();
        const thr = t < 0.3 ? undefined : t < 0.4 ? null : t < 0.5 ? NaN : t < 0.6 ? ['20', ' 12.5px', 'abc', '1e2', '-3'][int(0, 4)] : int(-5, 120);
        o = { op: 'findNearestPixel', args: [coord(), coord(), thr] };
      } else if (k < 0.47) o = { op: 'removeNearestPixel', args: [coord(), coord(), r() < 0.5 ? undefined : int(0, 100)] };
      else if (k < 0.48) o = { op: 'clearAll', args: [] };
      else if (k < 0.52) {
        const order = Array.from({ length: n }, (_, i) => i).sort(() => r() - 0.5);
        const bad = r();
        if (bad < 0.1 && n > 1) order[0] = order[1]!;
        else if (bad < 0.15) order.push(n);
        else if (bad < 0.2 && n > 0) order[0] = n + 3;
        else if (bad < 0.23 && n > 0) order[0] = -1;
        o = { op: 'reorderPixels', args: [order] };
      } else if (k < 0.54) o = { op: 'setSlotNames', args: [names()] };
      else if (k < 0.57) o = { op: 'adoptSlots', args: [names()] };
      else if (k < 0.59) o = { op: 'getSlotIndexInTuple', args: [int(-1, tlen(d)), int(-1, n)] };
      else if (k < 0.61) o = { op: 'getPixelIndexesInGroup', args: [int(-1, slots + 1)] };
      else if (k < 0.62) o = { op: 'removeSlotFromTuples', args: [int(-2, slots)] };
      else if (k < 0.66) o = { op: 'addTuple', args: [int(-1, n)] };
      else if (k < 0.68) o = { op: 'addEmptyTupleAt', args: [int(0, tlen(d))] };
      else if (k < 0.73) o = { op: 'addToTupleAt', args: [int(-1, tlen(d)), int(0, slots + 1), int(-1, n)] };
      else if (k < 0.75) o = { op: 'swapTupleSlots', args: [int(-1, tlen(d)), int(0, slots + 1), int(0, slots + 1)] };
      else if (k < 0.77) o = { op: 'removeTuple', args: [int(-1, tlen(d))] };
      else if (k < 0.79) o = { op: 'removeFromTupleAt', args: [int(-1, tlen(d)), int(-1, n)] };
      else if (k < 0.82) o = { op: 'getTupleIndex', args: [int(-1, n)] };
      else if (k < 0.84) o = { op: 'getTuple', args: [int(-1, tlen(d))] };
      else if (k < 0.86) o = { op: 'isTupleEmpty', args: [int(-1, tlen(d))] };
      else if (k < 0.88) o = { op: 'refreshTuplesAfterGroupAdd', args: [int(0, 2)] };
      else if (k < 0.92) o = { op: 'refreshTuplesAfterPixelRemoval', args: [int(-1, n)] };
      else if (k < 0.95) o = { op: 'setMetadataKeys', args: [['label', 'categoryIndex', 'x'].slice(0, int(0, 3))] };
      else o = { op: 'setMetadata', args: [r() < 0.3 ? {} : { source: 'fig 2', n: int(0, 9), list: [1, 'two', null], deep: { a: r() < 0.5 } }] };
      try {
        apply(d, o);
      } catch {
        /* the replay records the throw */
      }
      ops.push(o);
    }
    run(g, ops);
  }

  // The agreed cases from core/__tests__/dataset*.test.ts, as sequences.
  const P = (x: number, y: number, ...m: unknown[]): Op => ({ op: 'addPixel', args: [x, y, ...m] });
  run(g, [P(1, 2), P(3, 4, { a: 1 }), P(5, 6, null), { op: 'adoptSlots', args: [['lo', 'hi']] }, { op: 'insertPixel', args: [1, 9, 9] },
    { op: 'getTupleIndex', args: [3] }, { op: 'removePixelAtIndex', args: [1] }, { op: 'refreshTuplesAfterPixelRemoval', args: [1] },
    { op: 'addToTupleAt', args: [0, 1, 2] }, { op: 'addToTupleAt', args: [0, 1, 2] }, { op: 'swapTupleSlots', args: [0, 0, 1] },
    { op: 'isTupleEmpty', args: [0] }, { op: 'removeFromTupleAt', args: [0, 2] }, { op: 'removeFromTupleAt', args: [7, 2] },
    { op: 'reorderPixels', args: [[2, 0, 1]] }, { op: 'removeSlotFromTuples', args: [-1] }, { op: 'refreshTuplesAfterGroupAdd', args: [2] }]);
  run(g, [P(0, 0), P(10, 0), P(0, 10), { op: 'findNearestPixel', args: [6, 0] }, { op: 'findNearestPixel', args: [5, 0] },
    { op: 'findNearestPixel', args: [100, 100] }, { op: 'findNearestPixel', args: [100, 100, '200'] }, { op: 'findNearestPixel', args: [0, 3, 3] },
    { op: 'findNearestPixel', args: [0, 3, 2.99] }, { op: 'removeNearestPixel', args: [9, 1] }, { op: 'removeLastPixel', args: [] },
    { op: 'removeLastPixel', args: [] }, { op: 'removeLastPixel', args: [] }]);
  // Holes in the tuple list, with the operations that do not iterate it.
  run(g, [P(1, 1), P(2, 2), { op: 'setSlotNames', args: [['a', 'b']] }, { op: 'addTuple', args: [0] }, { op: 'addEmptyTupleAt', args: [3] },
    { op: 'getTupleCount', args: [] }, { op: 'getTuple', args: [1] }, { op: 'getTuple', args: [3] }, { op: 'getPixelIndexesInGroup', args: [0] },
    { op: 'getTupleIndex', args: [0] }, { op: 'getTupleIndex', args: [1] }, { op: 'addTuple', args: [1] }, { op: 'addToTupleAt', args: [2, 0, 1] },
    { op: 'isTupleEmpty', args: [3] }, { op: 'addToTupleAt', args: [3, 4, 1] }, { op: 'getTuple', args: [3] }, { op: 'swapTupleSlots', args: [1, 0, 1] },
    { op: 'getSlotIndexInTuple', args: [3, 1] }, { op: 'removeTuple', args: [1] }, { op: 'getTupleIndex', args: [1] }, { op: 'addEmptyTupleAt', args: [0] }]);
  // A zero-width tuple still holds its first point.
  run(g, [P(1, 1), { op: 'addTuple', args: [0] }, { op: 'addTuple', args: [0] }, { op: 'addEmptyTupleAt', args: [1] }, { op: 'addTuple', args: [5] },
    { op: 'getTupleIndex', args: [5] }, { op: 'adoptSlots', args: [['x']] }, { op: 'clearAll', args: [] }, { op: 'adoptSlots', args: [['x']] }]);
  g.write();
});
