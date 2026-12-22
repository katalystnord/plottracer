/**
 * The slot cursor's two moves, one named case per example row of
 * docs/cleanroom/spec/engine/calibrationSession.slotCursor.md.
 */
import { describe, expect, it, vi } from 'vitest';
import { CalibrationSession, XY_AXES_CONFIG } from '../calibrationSession.js';
import type { Dataset } from '../../core/dataset.js';
import { ownSlotNames, errorSlotNames } from '../../algorithms/errorExtent.js';

type Cursor = { tupleIndex: number | null; groupIndex: number };
type Tuple = (number | null)[];
type Internals = {
  activeEntry: { dataset: Dataset; slotCursor: Cursor };
  orderTupleSlotsByValue(datasetIndex: number, tupleIndex: number): void;
};

const OWN = ['A', 'B', 'C'];

/** Slot names with `own` own slots followed by at least `width - own` error slots. */
function slotNamesFor(width: number): string[] {
  if (width <= OWN.length) return OWN;
  const names = [...OWN, ...errorSlotNames('SD', OWN)].filter((n, i, all) => all.indexOf(n) === i);
  expect(ownSlotNames(names)).toEqual(OWN);
  expect(names.length).toBeGreaterThanOrEqual(width);
  return names;
}

/** A session whose active dataset holds `tuples` (3 own slots) and `cursor`. */
function sessionWith(tuples: Tuple[], cursor: Cursor) {
  const s = new CalibrationSession(XY_AXES_CONFIG);
  const inner = s as unknown as Internals;
  const dataset = inner.activeEntry.dataset;
  const width = Math.max(OWN.length, ...tuples.map((t) => t.length));
  dataset.setSlotNames(slotNamesFor(width));
  for (const t of tuples) dataset.getAllTuples().push([...t]);
  inner.activeEntry.slotCursor = { ...cursor };
  return { s, inner };
}

const _ = null;

describe('nextSlot (spec examples)', () => {
  const rows: Array<[string, Tuple[], Cursor, Cursor]> = [
    ['moves to the next empty slot in the same tuple', [[0, _, 2]], { tupleIndex: 0, groupIndex: 0 }, { tupleIndex: 0, groupIndex: 1 }],
    ['moves to the first empty slot of a later tuple', [[0, 1, 2], [_, 4, 5]], { tupleIndex: 0, groupIndex: 2 }, { tupleIndex: 1, groupIndex: 0 }],
    ['does not look at an earlier empty slot in the same tuple', [[0, _, 2]], { tupleIndex: 0, groupIndex: 1 }, { tupleIndex: null, groupIndex: 0 }],
    ['never lands on an empty error slot', [[0, 1, 2, _, _]], { tupleIndex: 0, groupIndex: 2 }, { tupleIndex: null, groupIndex: 0 }],
    ['starts a new tuple when nothing later is empty', [[0, 1, 2], [3, 4, 5]], { tupleIndex: 1, groupIndex: 2 }, { tupleIndex: null, groupIndex: 0 }],
  ];
  for (const [name, tuples, before, after] of rows) {
    it(name, () => {
      const { s, inner } = sessionWith(tuples, before);
      s.nextSlot();
      expect(inner.activeEntry.slotCursor).toEqual(after);
    });
  }

  it('orders the current tuple before moving', () => {
    const { s, inner } = sessionWith([[0, _, 2]], { tupleIndex: 0, groupIndex: 0 });
    const spy = vi.spyOn(inner, 'orderTupleSlotsByValue');
    s.nextSlot();
    expect(spy).toHaveBeenCalledWith(0, 0);
  });

  it('a null cursor stays null and nothing is ordered', () => {
    const { s, inner } = sessionWith([[0, _, 2]], { tupleIndex: null, groupIndex: 0 });
    const spy = vi.spyOn(inner, 'orderTupleSlotsByValue');
    s.nextSlot();
    expect(inner.activeEntry.slotCursor).toEqual({ tupleIndex: null, groupIndex: 0 });
    expect(spy).not.toHaveBeenCalled();
  });
});

describe('previousSlot (spec examples)', () => {
  const rows: Array<[string, Tuple[], Cursor, Cursor]> = [
    ['moves to an earlier empty slot in the same tuple', [[_, 1, 2]], { tupleIndex: 0, groupIndex: 2 }, { tupleIndex: 0, groupIndex: 0 }],
    ['moves to an empty slot of an earlier tuple', [[0, _, 2], [3, 4, 5]], { tupleIndex: 1, groupIndex: 1 }, { tupleIndex: 0, groupIndex: 1 }],
    ['from a null cursor searches the last tuple from its last slot', [[0, 1, 2], [3, 4, _]], { tupleIndex: null, groupIndex: 0 }, { tupleIndex: 1, groupIndex: 2 }],
    ['stays put when nothing before it is empty', [[0, 1, 2]], { tupleIndex: 0, groupIndex: 2 }, { tupleIndex: 0, groupIndex: 2 }],
    // v2.9.1: an error slot is never a destination, walking back as forward.
    ['never lands on an empty error slot', [[0, 1, 2, _]], { tupleIndex: null, groupIndex: 0 }, { tupleIndex: null, groupIndex: 0 }],
    ['a cursor past the end of the tuples becomes null', [[0, 1]], { tupleIndex: 3, groupIndex: 0 }, { tupleIndex: null, groupIndex: 0 }],
    ['a null cursor with no tuples stays null', [], { tupleIndex: null, groupIndex: 0 }, { tupleIndex: null, groupIndex: 0 }],
    ['the first slot of the first tuple does not move', [[_, _, _]], { tupleIndex: 0, groupIndex: 0 }, { tupleIndex: 0, groupIndex: 0 }],
  ];
  for (const [name, tuples, before, after] of rows) {
    it(name, () => {
      const { s, inner } = sessionWith(tuples, before);
      s.previousSlot();
      expect(inner.activeEntry.slotCursor).toEqual(after);
    });
  }
});
