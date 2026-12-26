# Spec: core/axes/circularChartRecorder.ts

Interface: `docs/cleanroom/interface/core/axes/circularChartRecorder.d.ts` in plottracer-ts.

## Purpose

`CircularChartRecorderAxes` reads (time, magnitude) from a circular chart recorder disc: paper that turns once per
week or per day under a pen on a pivoting arm. Magnitude is the distance from the chart center; time is the paper's
rotation angle, recovered by following the pen's arc (lines of equal time on such paper are circular arcs, not
radii). Five clicks calibrate it: three points on one pen arc (the time line T0) and two more points on the outer
magnitude circle.

## Calibration input

| index | role | values used |
|---|---|---|
| 0 | (T0, R0): on the T0 pen arc, at magnitude R0 | `dx` = time T0, `dy` = R0 |
| 1 | (T0, R1): a second point on the same pen arc | none |
| 2 | (T0, R2): a third point on the pen arc, also on the R2 magnitude circle | `dy` = R2 |
| 3 | (T1, R2): another point on the R2 circle | none |
| 4 | (T2, R2): another point on the R2 circle | none |

Plus the arguments `startTimeInput` (the chart's start time, as text), `rotationTime` and `rotationDirection`.

Parsing, all with `InputParser`:

- T0 (point 0 `dx`): valid and a single number; a date is allowed (milliseconds since the epoch, UTC) and its format
  string is kept.
- start time: valid and a single number; a date is allowed. Blank, `'abc'` and `'[1,2]'` are refused.
- R0 and R2: valid, non-date, single numbers, and different from each other.

## Geometry

- Pen circle (the arc the pen draws, center = pen pivot): the circle through points 0, 1, 2, computed with
  `getCircleFrom3Pts` (`spec/core/mathFunctions.md`). Center (xPen, yPen), radius rPen.
- Chart circle (center = chart center): the circle through points 2, 3, 4. Center (xChart, yChart).
- Both must have finite center coordinates and a finite radius > 0 (three collinear points are refused).
- chartToPenDist D = distance between the two centers.
- rMinPx = distance from point 0 to the chart center; rMaxPx = distance from point 2 to the chart center.
- thetac0 = `taninverse(yPen − yChart, xPen − xChart)` in degrees: the direction of the pivot from the chart center.
  Note the y difference is NOT negated, so angles here run clockwise on screen (image y grows downward).
- penSide: which side of the center-to-pivot line the pen arc lies on. Sum, over points 0, 1 and 2, the cross product
  (xPen − xChart)(py − yChart) − (yPen − yChart)(px − xChart); penSide = +1 if the sum is ≥ 0, else −1.

## Time scale

- time0 = T0, tStart = parsed start time (both in milliseconds when they are dates; plain numbers are used as
  millisecond values too).
- Period end: for `'week'`, timeMax = time0 advanced by 7 calendar days and tEnd = tStart advanced by 7 calendar
  days; for `'day'`, both advanced by 24 hours of wall-clock time. The advance is done in the host's LOCAL time zone
  (same local clock time 7 days, or 1 day, later), so across a daylight-saving change a week is 167 or 169 hours and a
  day 23 or 25 hours; in a zone without DST, or in UTC, a week is exactly 604800000 ms and a day 86400000 ms. Any
  other `rotationTime` value (including `'WEEK'`, `'month'`, `''`) is refused.
- thetaStartOffset = 360·(tStart − time0)/(timeMax − time0), in degrees.

## Reading a pixel P = (px, py)

- rPx = |P − chart center|.
- Magnitude: r = (rMax − rMin)·(rPx − rMinPx)/(rMaxPx − rMinPx) + rMin (rMin = R0, rMax = R2). Linear, extrapolates.
- Screen angle θp = `taninverse(py − yChart, px − xChart)` (radians, same clockwise-on-screen convention).
- Pen-arc offset: cos α = (D² + rPx² − rPen²)/(2·D·rPx), clamped to [−1, 1], α = arccos. The clamp means a point
  slightly beyond the pen's reach is read as at the end of the arc instead of NaN (a NaN cos α, e.g. 0/0, stays NaN).
- Paper angle θc = `normalizeAngleDeg`((θp − penSide·α)·180/π).
- sense = −1 when `rotationDirection` is exactly `'clockwise'`, else +1.
- time = (tEnd − tStart)·`normalizeAngleDeg`(sense·(θc − thetac0) − thetaStartOffset)/360 + tStart.

So times fall within one period after tStart: one turn of paper is one period, the T0 arc reads tStart when the chart started
at T0, and a different start time shifts every reading by the offset.

The result is `[time, magnitude]`.

## Members

### `calibrate(calib, startTimeInput, rotationTime, rotationDirection): boolean`

`isCalibrated()` becomes `false` at the start and `true` only on success. `calibration` is assigned only on success
(unlike the other axes classes).

Refused (`false`) when: fewer than 5 points; T0 invalid or not a number; start time invalid or not a number; unknown
`rotationTime`; R0 or R2 invalid, a date or not a number; R0 equals R2; either circle degenerate.

On success every public field below is set, `rotationDirection` and `rotationTime` stored as given (the direction
is not validated).

Partial state on refusal: once T0 parses, `time0` is stored (and `timeFormat` if T0 is a date); once the start time
parses, `tStart` and the string returned by `getStartTime()` are stored; once the period is known, `timeMax` and
`tEnd` are stored. A later refusal leaves these updated. `timeFormat` is never cleared: calibrating with a numeric T0
after a dated one keeps the old format (see defects).

### `pixelToData(pxi, pyi): number[]`

`[time, magnitude]` as above. A new instance returns `[0, NaN]`.

### `dataToPixel(_t, _r)`

Not implemented: always `{ x: 0, y: 0 }`.

### Public fields (all readable; values after a successful calibration)

`xChart`, `yChart` (chart center); `xPen`, `yPen`, `rPen` (pen circle); `rMin` = R0, `rMax` = R2; `rMinPx`, `rMaxPx`;
`chartToPenDist`; `thetac0` (degrees); `penSide` (+1 or −1); `thetaStartOffset` (degrees); `timeFormat` (date format
string of T0, or `null`); `time0`, `timeMax`, `tStart`, `tEnd`; `rotationDirection`; `rotationTime`.
Initial values: all numeric fields 0 except `penSide` 1; `timeFormat` `null`; `tStart` and `tEnd` `null`;
`rotationDirection` `'anticlockwise'`; `rotationTime` `'week'`. Tests read `xChart`, `yChart`, `xPen`, `yPen`, `rPen`,
`chartToPenDist`, `rMinPx`, `rMaxPx`, `time0`, `timeMax`, `tStart`, `tEnd` and `thetaStartOffset` directly.

### Queries

- `isCalibrated()`: `false` initially.
- `getStartTime()`: the `startTimeInput` string exactly as passed to the last calibration that got past the start
  time check (not reformatted; `'0'` stays `'0'`, `'2024/06/15 12:30'` stays that), `null` initially.
- `getRotationTime()`, `getRotationDirection()`: the stored fields.
- `getTimeFormat()`: `timeFormat`.
- `getInitialDateFormat(col)`: `timeFormat` for col 0, `null` for any other column.
- `isDate(col)`: `true` for col 0, `false` otherwise, regardless of calibration or whether T0 was a date.
- `getMetadata()` / `setMetadata()`: copied both ways (`spec/core/axes/types.md`).
- `numCalibrationPointsRequired()`: 5. `getDimensions()`: 2. `getAxesLabels()`: `['Time', 'Magnitude']`.
- `name`: default `'Circular Chart'`.

## Serialized data

`core/plotData.ts` writes `type: 'CircularChartRecorderAxes'`, `startTime: getStartTime()`,
`rotationTime: getRotationTime()`, `rotationDirection: getRotationDirection()`. On load it calls
`calibrate(calibration, startTime, rotationTime ?? 'week', rotationDirection ?? 'anticlockwise')`. Because the
start time is stored as typed, a numeric start time round-trips (it used to be saved as `null` and fail to reload).
Serializing reads `calibration.getCount()`, so `calibration` must be non-null whenever the data model is saved.

## Worked examples (from running the old code, host time zone CET/CEST)

Base geometry: points (200,150), (150,100), (100,150), (0,250), (0,50); R0 `'0'`, R2 `'100'`.

1. T0 `'2024/01/01 00:00'`, start `'2024/01/01 00:00'`, week, anticlockwise: fields xChart 0, yChart 150, xPen 150,
   yPen 150, rPen 50, rMin 0, rMax 100, rMinPx 200, rMaxPx 100, chartToPenDist 150, thetac0 0, penSide −1,
   thetaStartOffset 0, timeFormat `'yyyy/mm/dd hh:ii'`, time0 1704067200000, timeMax 1704672000000,
   tStart 1704067200000, tEnd 1704672000000. Readings:
   (200,150) → `[1704067200000, 0]`; (100,150) → `[1704067200000, 100]`; (150,150) → `[1704099436069.2422, 50]`;
   (0,250) → `[1704218400000, 100]` (a quarter period, 1.75 days); (0,50) → `[1704520800000, 100]` (5.25 days);
   (50,150) → `[1704067200000, 150]`; (201,150) → `[1704067200000, −1]` (beyond reach, clamped);
   (−100,150) → `[1704067200000, 100]`; (0,150) → `[1704067200000, 200]`.
2. Same, clockwise: (0,250) → 1704520800000; (0,50) → 1704218400000; (200,150) → 1704067200000.
3. Start `'2024/01/02 18:00'`: thetaStartOffset 90; (200,150) → `[1704672000000, 0]` (0.75 of a period after
   tStart); (0,250) → `[1704218400000, 100]`.
4. Day: timeMax 1704153600000, tEnd 1704153600000; (0,250) → `[1704088800000, 100]`.
5. Numeric T0 `'0'`, start `'0'`: timeFormat `null`, time0 0, timeMax 604800000, tEnd 604800000;
   `getStartTime()` `'0'`; (0,250) → `[151200000, 100]`; (150,100) → `[0, 41.88611699158102]`.
6. As 5 with point 1 at (150,200) (arc below the center line): penSide 1; (150,200) → `[0, 41.88611699158102]`;
   (0,250) → `[151200000, 100]`.
7. T0 `'1000'`, R0 `'5'`, R2 `'25'`, start `'4000'`, day: timeMax 86401000, tEnd 86404000,
   thetaStartOffset 0.0125; (0,250) → `[21601000, 25]`; (120,150) → `[4116090.3997340254, 21]`.
8. DST: T0 and start `'2024/03/30 12:00'`, day, Europe/Stockholm: timeMax − time0 = 23 hours (UTC host: 24);
   week from `'2024/03/28 00:00'`: 167 hours (UTC host: 168).
9. Test geometry "two curved arcs": points (250,300), (150,200), (50,300), (300,50), (550,300) with T0 `'2024/01/01'`,
   R0 `'0'`, R2 `'100'`, start `'2024/01/01'`: accepted. Pen arc (300,300), (300,240), (300,180): refused (collinear).
   Chart arc (50,300), (150,300), (250,300): refused.

Refusals (base geometry, T0 `'0'`, start `'0'` unless stated): R0 `'abc'`; R2 `'xyz'`; start `''`; start `'abc'`;
R0 `'1,000'`; any of T0, R0, R2, start `'[1,2]'`; 2 points; 0 points; rotationTime `'month'`, `'hour'`, `''`, `'WEEK'`.
After a refusal for equal radii with T0 `'2024/01/01'` and start `'2024/01/05'`: `getStartTime()` `'2024/01/05'`,
tStart 1704412800000, time0 1704067200000, timeFormat `'yyyy/mm/dd'`. After a refusal for `'month'` with start
`'0'`: `getStartTime()` `'0'`, tEnd `null`.

New instance: `isCalibrated()` false, `getStartTime()` `null`, `pixelToData(1, 1)` → `[0, NaN]`, `isDate(0)` true,
`isDate(1)` false, `getInitialDateFormat(0)` `null`.

## Tests exercising this unit

- `core/__tests__/circularChartRecorderAxes.test.ts`
- `core/__tests__/ccrPenSide.test.ts`
- `core/axes/__tests__/axes.test.ts` ("CircularChartRecorderAxes" block)
- `core/__tests__/plotDataAxesRoundTrip.test.ts`, `engine/__tests__/everyAxesTypeRefuses.test.ts`

## Possible defects (behavior preserved, reported here)

- The rotation period depends on the host's time zone: across a DST change a "week" is 167 or 169 hours and a "day"
  23 or 25 hours, so the same file reads different timestamps on machines in different zones. A recorder turns at a
  constant rate, so a fixed 604800000 ms / 86400000 ms is probably what is meant.
- `timeFormat` is not cleared when a later calibration uses a numeric T0, so `getTimeFormat()` and
  `getInitialDateFormat(0)` report a stale date format (reproduced: recalibrating with T0 `'0'` after `'2024/01/01'`
  keeps `'yyyy/mm/dd'`).
- Several time fields are updated before a refusal (partial state, see `calibrate`).
- `calibration` stays `null` when the first calibration is refused, while every other axes class assigns it; saving
  the data model with such an axes would fail on the null.
