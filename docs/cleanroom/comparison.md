# Step 3: black-box comparison, old against new

Run 2026-12-21 on branch `cleanroom-core`. "Old" is v2.9 compiled (`plottracer-benchmarks/work/engine-v29`),
"new" is this branch compiled the same way (`harness/build-engine.sh`). Both are driven through the public
interface only.

## The units: `tools/cleanroom-compare.cjs`

Seeded random inputs, 3,000 per check, 38 checks covering every public function and every axes class
(calibrate, then readings, inverse readings and getters). Run under three time zones, because date handling
depends on the zone. A run of old against itself gives 0 differences.

| Time zone | Checks with no difference | Differences, all classified |
|---|---|---|
| UTC | 34 of 38 | 476 `normalizeAngleDeg(-1e-15)` now 0, not 360; 2 polar, 39 map, 122 chart recorder (below) |
| Europe/Stockholm | 33 of 38 | the same, plus 217 month names (old printed January as "February") |
| America/New_York | 34 of 38 | the same as UTC |

- **Polar, 2:** both reference points the same distance from the origin. Old accepted it and read NaN for
  every radius; new refuses the calibration.
- **Map, 39:** an unknown origin string. Old accepted it; new refuses.
- **Chart recorder, 122:** both versions refuse the calibration. Old then forgot the calibration it was given;
  new keeps it, so a project with a refused chart recorder can still be saved.

Every difference is a row in `differences.md`. Nothing else differs: no reading, getter or inverse reading of
an accepted calibration, in any zone.

The `.001` second fix sits on the parse side: old parsed `12:30:15.001` as `12:30:15.000` for some whole
seconds (floating-point comparison); new keeps the millisecond.

## The project model: `tools/cleanroom-compare-projects.cjs`

Every project file in the repository (`real-project.json` and the four WebPlotDigitizer-format files, all
regenerated 2026-12-21 from our own figures, see `engine/__tests__/fixtures/wpd/PROVENANCE.md`), each loaded and
saved as it is, plus 1,000 random corruptions of each: a field deleted, set to null, renumbered, retyped or
duplicated. 5,005 loads in total. (The first run used WebPlotDigitizer's own test files, before they were
replaced; it found the same classes of difference.)

The five unmodified files load and save identically, apart from the last bit of computed readings. The
corrupted files, every difference classified:

| What differs | Cases |
|---|---|
| The last bit of a reading only (about 1e-15 relative) | 1,815 |
| A refused axes keeps its declared options; its readings are unspecified | 174 |
| An axes is refused that old accepted with unusable readings (coincident, parallel or missing references) | 81 |
| A `colorRGB` that is not three numbers keeps the default color (old saved the bad entries, or read a string character by character) | 35 |
| A WPD 3 point's metadata is not an array: no label (old took one character of it) | 16 |
| A field of the wrong type counts as missing, so the load fails as it does for a missing one | 7 |
| A version 4 metadata value past the last key: no key named "undefined" | 7 |
| A load fails in both: the half-built model differs, and both callers discard it | 3 |
| Unexplained | 0 |

Step 3 also found two faults in the new code, both fixed before this report: saving crashed on a measurement
connection that was not an array, and a short or non-numeric `colorRGB` array saved as `[null, null, null, 255]`.

## End to end: CHART-Infographics

The scoring from `docs/v2.9-wpd-head-to-head.md`, rerun with the new engine on split 4 (lines and scatter).
The per-figure results are identical, byte for byte after sorting keys: 72.5% of line points (10,338 of
14,265) and 91.0% of scatter points within tolerance, for both.

## Speed

Measured on one machine only (beast: Ryzen 9 5900X, Node 24.16, 7 runs each, alternating, median of the last 6). The
ratios are what matter; other machines have not been measured.

| Work | Old | New | New / old |
|---|---|---|---|
| Date parse and format, 2,000 values | 1,820 ms | 4.6 ms | **0.003 (about 400x faster)** |
| `detectBlobs`, 1600x1200 mask, 5 times | 247 ms | 220 ms | 0.89 |
| Project load and save, 200 times | 87 ms | 86 ms | 0.99 |
| Polar `pixelToData`, 1 million | 52 ms | 59 ms | 1.13 |
| `colorFilter`, 1600x1200, 10 times | 81 ms | 102 ms | 1.26 |
| XY log `pixelToData`, 1 million | 46 ms | 73 ms | 1.56 |
| CHART-Infographics split 4, whole run (warm) | 5.4 s | 4.6 s | 0.85 |

- The date formatter is the one large change: old took about 1 ms per value, because it rebuilt all 24
  month names through `toLocaleString` on every call; new takes 2 to 6 microseconds. Month names still follow
  the system locale in both (checked under en-US, sv-SE and de-DE: `maj`, `Mai`). It matters wherever dates are
  printed in bulk: date-axis exports and tick labels.
- The slower rows are small in absolute terms: 27 ns more per XY reading, 2 ms more per filtered
  1600x1200 image. Not tuned yet; worth a look before release.
