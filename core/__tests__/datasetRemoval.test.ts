import { describe, expect, it } from 'vitest';
import { Dataset } from '../dataset.js';

/**
 * Tests the two point removals a user triggers: `removeLastPixel` (Del on the last-placed point) and
 * `removeNearestPixel` (clicking near a point to take it out), through the public API only.
 */

/**
 * A dataset with three points at known positions. The last two are 11.2 and
 * 3.6 px from (70, 30), so both fall inside the default 50 px threshold for
 * a click there; the first is about 68.6 px away and does not.
 */
function threePoints(): Dataset {
  const ds = new Dataset(2);
  ds.addPixel(5, 8);
  ds.addPixel(60, 25);
  ds.addPixel(72, 33);
  return ds;
}

const positions = (ds: Dataset): [number, number][] =>
  ds.getAllPixels().map((p) => [p.x, p.y]);

describe('Dataset.removeLastPixel', () => {
  it('removes from the END, repeatedly, and returns the index it removed', () => {
    const ds = threePoints();

    expect(ds.removeLastPixel()).toBe(2);
    expect(positions(ds)).toEqual([
      [5, 8],
      [60, 25],
    ]);

    expect(ds.removeLastPixel()).toBe(1);
    expect(positions(ds)).toEqual([[5, 8]]);
  });

  it('keeps the metadata count honest when the removed point carried some', () => {
    // removePixelAtIndex decrements a separate counter when the point had
    // metadata. Routing through removeLastPixel must not bypass that - a stale
    // count is how a dataset starts reporting overrides it no longer holds.
    const ds = new Dataset(2);
    ds.setMetadataKeys(['overrides']);
    ds.addPixel(0, 0);
    ds.addPixel(10, 10, { overrides: { y: 5 } });
    expect(ds.hasMetadata()).toBe(true);

    ds.removeLastPixel();

    // The count is private; hasMetadata() is how the rest of the app asks. A
    // stale counter here is how a dataset starts reporting overrides it no
    // longer holds.
    expect(ds.hasMetadata()).toBe(false);
    expect(ds.getCount()).toBe(1);
  });

  it('is safe on an empty dataset', () => {
    // ⚑ THIS TEST FOUND A REAL DEFECT. removeLastPixel computes length - 1 = -1
    // and hands it to removePixelAtIndex, whose guard was `index < length` only:
    // -1 < 0 is true, so it fell through and dereferenced _dataPoints[-1],
    // throwing `TypeError: Cannot read properties of undefined`. Not reachable
    // by a user - CalibrationSession.removeLastPoint checks the count first -
    // but that put the guard in the session rather than the model. Now guarded
    // at both ends in dataset.ts.
    const ds = new Dataset(2);
    expect(() => ds.removeLastPixel()).not.toThrow();
    expect(ds.getCount()).toBe(0);
  });
});

describe('Dataset.removeNearestPixel', () => {
  it('removes the point actually nearest the click, not merely the first in range', () => {
    // ⚑ Two points sit within the default 50px threshold; the search must keep
    // looking after the first candidate and return the closer one, so this is
    // only meaningful with the search really running, not stubbed out. A mutant that returns on first match removes the
    // wrong point - and the user sees A point vanish, so nothing looks broken.
    const ds = threePoints();

    const removed = ds.removeNearestPixel(70, 30);

    expect(removed).toBe(2);
    expect(positions(ds)).toEqual([
      [5, 8],
      [60, 25],
    ]);
  });

  it('returns -1 and removes NOTHING when the click is out of range', () => {
    const ds = threePoints();

    expect(ds.removeNearestPixel(5000, 5000)).toBe(-1);
    expect(positions(ds)).toEqual([
      [5, 8],
      [60, 25],
      [72, 33],
    ]);
  });

  it('honours an explicit threshold, both sides of the boundary', () => {
    // The threshold is the difference between "nothing happened" and "a point
    // disappeared", so both sides of it are worth pinning.
    const near = threePoints();
    // An exact hit with threshold 1, and a click 2 px away with the same threshold.
    expect(near.removeNearestPixel(5, 8, 1)).toBe(0);
    expect(near.getCount()).toBe(2);

    const far = threePoints();
    expect(far.removeNearestPixel(7, 8, 1)).toBe(-1);
    expect(far.getCount()).toBe(3);
  });
});
