# Spec: the slot cursor's two moves (`CalibrationSession.nextSlot`, `CalibrationSession.previousSlot`)

Clean-room specification. Behavior only; written from the old methods' observable results.

## What it is

A dataset with named slots records points in tuples: each tuple is a list with one entry per slot, holding a
pixel index or `null` for a slot not yet filled. The session keeps one cursor per dataset,
`this.activeEntry.slotCursor`, an object `{ tupleIndex: number | null, groupIndex: number }`. The cursor names
the slot the next click fills. `tupleIndex: null` means "the next click starts a new tuple", and then
`groupIndex` is 0.

A dataset's tuples come from `dataset.getAllTuples()`. A tuple can be longer than the type's own slots: error
slots are appended after them. `this.ownSlots(dataset).length` is the number of own slots.

Both methods act on the active dataset only, change only the cursor's two fields (`nextSlot` also orders the
current tuple, below), and return nothing.

## `nextSlot()`

1. Given a cursor with `tupleIndex: null`: nothing happens.
2. Otherwise, the current tuple's slots are first put in value order by calling the existing private method
   `this.orderTupleSlotsByValue(this.activeDatasetIndex, cursor.tupleIndex)`. Everything below sees the tuples
   after that call.
3. The cursor then moves to the first empty slot (an entry equal to `null`) found in this order: the current
   tuple's slots after the current one, then every later tuple's slots from its first, tuple by tuple.
   **Only own slots count:** an empty error slot (position at or beyond the own-slot count) is never a
   destination.
4. If there is no such slot, the cursor becomes `{ tupleIndex: null, groupIndex: 0 }`.

Examples (own slots 3 unless stated; `_` is null, numbers are pixel indices):

| Tuples | Cursor before | Cursor after |
|---|---|---|
| `[[0, _, 2]]` | `{0, 0}` | `{0, 1}` |
| `[[0, 1, 2], [_, 4, 5]]` | `{0, 2}` | `{1, 0}` |
| `[[0, _, 2]]` | `{0, 1}` | `{null, 0}` (an earlier empty slot in the same tuple is not looked at) |
| `[[0, 1, 2, _, _]]`, own slots 3 | `{0, 2}` | `{null, 0}` (positions 3 and 4 are error slots) |
| `[[0, 1, 2], [3, 4, 5]]` | `{1, 2}` | `{null, 0}` |
| any | `{null, 0}` | `{null, 0}` and no ordering call |

## `previousSlot()`

1. Given a cursor at `{ tupleIndex: 0, groupIndex: 0 }`: nothing happens.
2. The walk starts at the cursor's tuple, or, when the cursor's `tupleIndex` is `null`, at the last tuple.
3. It looks for the nearest empty slot **before** the cursor: in the starting tuple (when that is the cursor's
   own tuple), the slots before the current one, nearest first; then each earlier tuple, from its last slot
   down to its first, tuple by tuple down to tuple 0. **Only own slots count**, as in `nextSlot()`: an
   empty error slot is never a destination. (Until v2.9.1 every slot counted here, so Del on the newest
   point could park the cursor on an error slot, where no click can fill it.)
4. Found: the cursor moves there.
5. If the walk meets a tuple index with no tuple (only possible when the cursor's `tupleIndex` points past the
   end of the list), the cursor becomes `{ tupleIndex: null, groupIndex: 0 }` and the walk stops.
6. Nothing found: the cursor is left as it was.
7. With `tupleIndex: null` and no tuples at all: nothing happens.

Note the start in step 2 when the cursor is `null`: the last tuple is searched from its last slot, because the
cursor is not in it.

Examples (`_` is null):

| Tuples | Cursor before | Cursor after |
|---|---|---|
| `[[_, 1, 2]]` | `{0, 2}` | `{0, 0}` |
| `[[0, _, 2], [3, 4, 5]]` | `{1, 1}` | `{0, 1}` |
| `[[0, 1, 2], [3, 4, _]]` | `{null, 0}` | `{1, 2}` |
| `[[0, 1, 2]]` | `{0, 2}` | `{0, 2}` (nothing empty before it) |
| `[[0, 1, 2, _]]` (one error slot) | `{null, 0}` | `{null, 0}` (the error slot is not a destination) |
| `[[0, 1]]` | `{3, 0}` | `{null, 0}` |
| `[]` | `{null, 0}` | `{null, 0}` |
| any | `{0, 0}` | `{0, 0}` |
