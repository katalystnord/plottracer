# Spec: core/dataset

Interface: `docs/cleanroom/interface/core/dataset.d.ts` in plottracer-ts.

## Purpose

A `Dataset` is one captured series: an ordered list of image-pixel points, each with optional per-point metadata, plus
series-level properties (name, color, metadata keys, a free-form series metadata object). It also holds the optional
"slot/tuple" structure used by types where several points together form one datum (box plots, error bars, bar
corners, candlesticks, spider rows): a list of slot names, and a list of tuples, where a tuple maps each slot position
to a point index or to nothing. The dataset stores pixels only; conversion to data values is done by the axes it is
bound to (in `PlotData`).

## Terms used below

- **point** / **pixel**: an entry `{ x, y, metadata }` in the ordered point list. Its **index** is its position.
- **slot names**: an ordered list of strings (for example `['Value', 'Upper', 'Lower']`). The dataset "has slots" when
  this list is non-empty.
- **tuple**: an array, normally as long as the slot-name list, whose entry at slot position `g` is a point index or
  `null` ("not captured"). Tuples are kept in an ordered list; a tuple's position in it is its **tuple index**.
- The tuple list is independent of the slot names: setting slot names does not create tuples, and point removal does
  not adjust tuples unless the caller asks (see `refreshTuplesAfterPixelRemoval`). Insertion and reordering do adjust
  them.

## Public fields and constructor

- `new Dataset(dim?)`: an empty dataset. `dim` is accepted and stored but has no observable effect on any public
  member (`variableNames` stays `['x','y']` for any `dim`).
- `name`: default `'Default Dataset'`.
- `variableNames`: default `['x', 'y']`. Not read or written by any other member here.
- `colorRGB`: a `Color`; default red 200, green 0, blue 0, alpha 255 (serializes as `[200, 0, 0, 255]`).
- A fresh dataset: count 0, `hasMetadata()` false, `hasSlots()` false, `getMetadata()` `{}`, `getMetadataKeys()` `[]`,
  `getSlotNames()` `[]`, `getAllTuples()` `[]`.

## Point list

- `addPixel(x, y, metadata?)`: appends a point and returns its index (the count before the call). Values are stored as
  given; no validation. Example: on an empty dataset, `addPixel(10,10)` returns 0, `addPixel(20,20,{a:1})` returns 1.
- `getPixel(index)`: the stored point object at `index` (live: mutating its `x` changes the dataset). Out of range gives
  `undefined`.
- `getAllPixels()`: the live ordered list of points (the same array object on repeated calls until the list is
  replaced by `clearAll` or `reorderPixels`). Callers treat it as read-only.
- `getCount()`: number of points.
- `setPixelAt(index, x, y)`: moves an existing point. Ignored unless `0 <= index < count` (a negative index is a no-op,
  not an error). The last index is accepted. Metadata is untouched.
- `setMetadataAt(index, metadata)`: replaces a point's metadata. Same bound rule as `setPixelAt` (out of range,
  including negative, is a no-op). Passing `null` or `undefined` clears it.
- `insertPixel(index, x, y, metadata?)`: inserts a point so it occupies `index`, shifting later points up by one.
  Every tuple entry holding an index greater than or equal to `index` is incremented by one, so tuples keep pointing at
  the same physical points. Entries below `index`, and `null` entries, are unchanged. An `index` beyond the end appends
  (the new point gets index `count`). See "Edge cases" for negative `index`.
  - Example: points P0 (0,0), P1 (1,1); slots `['a','b']`; tuple `[0, 1]`. `insertPixel(1, 9, 9, {q:1})` gives points
    `(0,0), (9,9), (1,1)` and tuple `[0, 2]`; `hasMetadata()` becomes true.
- `removePixelAtIndex(index)`: removes the point at `index`, closing the gap. Ignored unless `0 <= index < count`.
  Tuples are NOT adjusted; the caller pairs this with `refreshTuplesAfterPixelRemoval(index)` when the series has
  tuples.
- `removeLastPixel()`: removes the last point and returns the index it had (`count - 1`). On an empty dataset it
  removes nothing and returns -1. Tuples are not adjusted.
- `clearAll()`: removes every point and resets the metadata keys to `[]`, series metadata to `{}`, slot names to `[]`,
  tuples to `[]`, and `hasMetadata()` to false. `name`, `colorRGB` and `variableNames` are kept.

## Metadata

Per-point metadata is any value; "has metadata" means it is neither `null` nor `undefined` (an empty object `{}`
counts as having metadata).

- `hasMetadata()`: true when at least one current point has metadata. It must stay correct across `addPixel`,
  `insertPixel`, `setMetadataAt` (gaining, re-setting on the same point, clearing, clearing a point that never had
  any), `removePixelAtIndex`/`removeLastPixel`/`removeNearestPixel` of a point with metadata, `reorderPixels`, and
  `clearAll`.
  - Example: add (10,10) none, (20,20) `{a:1}`, (30,30) `null`, (40,40) `{}` gives true. Then clearing index 1 still
    true (index 3 has `{}`); clearing index 3 as well gives false; setting index 0 to `{z:1}` gives true.
- `setMetadataKeys(keys)` / `getMetadataKeys()`: the ordered list of per-point metadata key names (used by the file
  format to name array-shaped metadata). Stored by reference: `getMetadataKeys()` returns the same array object that
  was passed in. Default `[]`.
- `setMetadata(obj)` / `getMetadata()`: the series-level metadata object (for example `{ graphType: 'box' }` or
  `{ overrides: ... }`). Both directions are deep copies through JSON: mutating the object passed in, or the object
  returned, never affects the stored copy. JSON semantics apply: keys with `undefined` values vanish, `NaN` becomes
  `null`, a `Date` becomes its ISO string. Default `{}`.

## Nearest-point search

- `findNearestPixel(x, y, threshold?)`: index of the point with the smallest straight-line pixel distance to `(x, y)`,
  provided that distance is at most the threshold; -1 if no point is within it or the dataset is empty.
  - Default threshold 50 when `threshold` is `null`/`undefined`. A string is parsed as a decimal number (`'200'` acts
    as 200). A string that does not parse (for example `'abc'`) matches nothing.
  - The boundary is inclusive: a point exactly 50 away matches with the default, 50.01 does not. Threshold 0 matches
    only an exact hit. A negative threshold matches nothing.
  - Ties go to the lower index (points at (0,0) and (2,0), query (1,0) gives 0).
  - The nearest point wins, not the first in range: points (0,0) and (100,0), query (90,0) gives 1.
- `removeNearestPixel(x, y, threshold?)`: finds as above; if found, removes that point (tuples not adjusted) and
  returns its former index; otherwise returns -1 and changes nothing.

## Reordering

- `reorderPixels(order)`: `order[newIndex]` is the old index of the point that should end up at `newIndex`. Returns
  true and applies the permutation when `order` is exactly a permutation of `0..count-1`; otherwise returns false and
  changes nothing. Rejected: wrong length, a repeated index, an index out of range, a non-integer.
  - Each point moves whole, with its own metadata. Series metadata, metadata keys and slot names are unchanged.
  - Every tuple entry is translated from the old index to the new index of the same point. A tuple entry that did not
    refer to an existing point (already dangling) becomes `null`. `null` entries stay `null`.
  - The identity order is accepted; on an empty dataset `[]` is accepted.
  - Example: points with x 0, 1, 2; slots `['a','b']`; tuples `[[0,2],[7,null]]`. `reorderPixels([2,0,1])` returns
    true, x order becomes 2, 0, 1, tuples become `[[1,0],[null,null]]`. Then `[0,0,1]`, `[0,1]`, `[0,1,1.5]`,
    `[0,1,3]` each return false.

## Slots and tuples

- `getSlotNames()` / `setSlotNames(names)`: the slot-name list, stored and returned by reference. Setting names alone
  creates no tuples, even if points exist (seven points then `setSlotNames(['a'])` gives `hasSlots()` true and
  `getTupleCount()` 0).
- `hasSlots()`: true when the slot-name list is non-empty.
- `getPointGroupsCount()`: length of the slot-name list.
- `adoptSlots(names)`: turns slots on without losing existing points. Always sets the slot names to `names`. If the
  dataset currently has zero tuples, it then builds one tuple per existing point, in point order, each of length
  `names.length`, with the point's index in slot 0 and `null` in every other slot. If the dataset already has at least
  one tuple, the tuples are left exactly as they are (only the names change). Therefore calling it twice is harmless.
  - Example: points P0, P1; `adoptSlots(['V','U','L'])` gives tuples `[[0,null,null],[1,null,null]]`. A second call
    with `['V','U']` changes the names only; tuples stay three wide.
  - Empty dataset: names set, no tuples. If a point is then added and `adoptSlots` called again, that point gets
    a tuple `[0, null]` (the decision is made by "are there tuples", not by "are there names").
- `addTuple(pixelIndex)`: if no existing tuple has `pixelIndex` in slot 0, appends a new tuple of length
  `getPointGroupsCount()` with `pixelIndex` in slot 0 and `null` elsewhere, and returns its tuple index. Otherwise
  returns `null` and adds nothing. Example with three slots: `addTuple(4)` gives 0, `addTuple(4)` again gives `null`,
  `addTuple(6)` gives 1.
- `addEmptyTupleAt(tupleIndex)`: if there is no tuple at `tupleIndex`, puts an all-`null` tuple (slot-count long)
  there; an existing tuple is left alone. An index beyond the end lengthens the list and leaves the positions in
  between empty (see "Edge cases").
- `addToTupleAt(tupleIndex, groupIndex, pixelIndex)`: writes `pixelIndex` into slot `groupIndex` of that tuple, unless
  the tuple already contains `pixelIndex` in any slot (then nothing changes). Overwrites whatever the slot held. Throws
  if there is no tuple at `tupleIndex`.
- `swapTupleSlots(tupleIndex, groupA, groupB)`: exchanges the contents of two slots of one tuple (a missing slot value
  counts as `null`). This works even though the same pixel cannot be added twice through `addToTupleAt`. A
  non-existent tuple is a no-op. Example: tuple `[0,1,null]`, swap 0 and 1 gives `[1,0,null]`.
- `removeTuple(tupleIndex)`: removes that tuple, shifting later tuples down. Out of range is a no-op.
- `removeFromTupleAt(tupleIndex, pixelIndex)`: sets the slot holding `pixelIndex` to `null`; no-op if the tuple does
  not hold it. Throws if there is no tuple at `tupleIndex`.
- `getTupleIndex(pixelIndex)`: index of the first tuple containing `pixelIndex` in any slot, or -1.
- `getSlotIndexInTuple(tupleIndex, pixelIndex)`: the slot position of `pixelIndex` within that tuple, -1 if absent or
  if there is no such tuple.
- `getTuple(tupleIndex)`: the live tuple array, or `undefined` if none.
- `getTupleCount()`: length of the tuple list.
- `getAllTuples()`: the live tuple list.
- `isTupleEmpty(tupleIndex)`: true when every slot of that tuple is `null`. Throws if there is no tuple there.
- `getPixelIndexesInGroup(groupIndex)`: for a valid slot position (less than the slot count), one entry per tuple in
  tuple order: that tuple's value at the slot, `null` when empty or missing. For a slot position at or beyond the slot
  count, `[]`. Example: tuples `[[4,8,null],[6,null,null]]`, slot 1 gives `[8, null]`; slot 3 of three gives `[]`.
- `removeSlotFromTuples(groupIndex)`: for a valid slot position, deletes that position from every tuple (later slots
  shift left, so tuples get one shorter). The slot-name list is NOT changed; the caller updates names separately. A
  position at or beyond the slot count is a no-op. Example: three slots, tuple `[0,1,2]`, remove 1 gives `[0,2]` and
  names still three long.
- `refreshTuplesAfterGroupAdd(count)`: appends `count` `null` entries to every tuple. Slot names unchanged.
- `refreshTuplesAfterPixelRemoval(removedIndex)`: to be called after a point was removed. In every tuple, an entry
  equal to `removedIndex` becomes `null`, and an entry greater than it is decremented by one. Example: tuples
  `[[0,3],[4,null]]`, removed 3, gives `[[0,null],[3,null]]`.
  - Example of the required pairing: points 0..2, tuple `[0,2]`; `removePixelAtIndex(1)` leaves the tuple `[0,2]`
    (now stale); `refreshTuplesAfterPixelRemoval(1)` makes it `[0,1]`.

## Edge cases (current behavior)

- `insertPixel` with a negative index: the point is inserted counting from the end (index -1 puts it just before
  the last point), but every non-null tuple entry is incremented, because every index is at least -1. Tuples can then
  point at the wrong points. No caller passes a negative index. Recorded as a probable bug, see the report.
- `swapTupleSlots` with a slot position beyond the tuple's length lengthens that tuple, leaving empty positions in
  between.
- `addEmptyTupleAt` with an index beyond the end leaves empty positions in the tuple list; `getTupleIndex` then throws
  on those positions. `PlotData`'s loader is written so it never produces such positions.
- `addToTupleAt`, `removeFromTupleAt` and `isTupleEmpty` throw when the tuple does not exist; `getTuple` returns
  `undefined` and `getSlotIndexInTuple` returns -1 instead.
- `addPixel`/`insertPixel` store non-finite coordinates without complaint; `PlotData`'s loader filters those before
  they get here.

## Worked examples (from running the current code)

| Sequence | Observed |
|---|---|
| fresh: `name`, `variableNames`, `colorRGB.serialize()` | `'Default Dataset'`, `['x','y']`, `[200,0,0,255]` |
| `findNearestPixel` on points (12,13), (20,20), (30,30), (40,40): query (12,13) / (15,15) / (100,100) / (100,100,'200') / (25,25,0) / (20,20,0) / (20,20,-1) | 0 / 0 / -1 / 3 / -1 / 1 / -1 |
| single point (0,0): query (50,0) / (50.01,0) / (0,0,'abc') | 0 / -1 / -1 |
| points (0,0),(100,0): `removeNearestPixel(90,0)` then `(500,0)` | 1, then -1; remaining `[(0,0)]` |
| empty: `removeLastPixel()` | -1, count 0 |
| one point with `{m:1}`: `removeLastPixel()` | 0, count 0, `hasMetadata()` false |
| three slots, `addTuple(4)`, `addTuple(4)`, `addTuple(6)`, `addToTupleAt(0,2,4)`, `addToTupleAt(0,1,8)` | returns 0, `null`, 1; tuples `[[4,8,null],[6,null,null]]` (the second write refused, pixel 4 already in tuple 0) |
| then `getSlotIndexInTuple(0,8)`, `(9,8)`, `(0,99)`; `getTupleIndex(8)`, `(99)` | 1, -1, -1; 0, -1 |
| two slots, tuples `[0,null]`, `[1,2]`: `removeFromTupleAt(1,2)`, `removeFromTupleAt(1,77)`, `removeTuple(0)`, `removeTuple(5)` | tuples `[[1,null]]`, `isTupleEmpty(0)` false |
| one slot, tuple `[0]`, `refreshTuplesAfterGroupAdd(2)` | `[[0,null,null]]`, names still `['a']` |
| `setMetadata({a:{b:1}})`, mutate input and output | stored stays `{a:{b:1}}` |
| `setMetadata({u:undefined, n:NaN, d:new Date(0)})` then get | `{n:null, d:'1970-01-01T00:00:00.000Z'}` |
| `clearAll()` on a named, slotted, keyed, metadata-carrying dataset | name kept; count 0; keys `[]`; names `[]`; tuples `[]`; metadata `{}` |

## Tests that exercise this unit

- `core/__tests__/dataset.test.ts`
- `core/__tests__/datasetMutations.test.ts`
- `core/__tests__/datasetRemoval.test.ts`
- `core/__tests__/datasetSelectionAndGroups.test.ts`
- `core/__tests__/adoptSlotsKeepsPoints.test.ts`
- indirectly: every `core/__tests__/plotData*.test.ts`, `core/__tests__/loadDoorTupleBounds.test.ts`, and the engine
  tests that drive `CalibrationSession`.
