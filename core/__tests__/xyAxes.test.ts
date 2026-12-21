import { describe, expect, it } from 'vitest';
import { XYAxes } from '../axes/xy.js';
import { Calibration } from '../calibration.js';

/**
 * Tests the XY axes calibration maths directly: linear, rotated, skewed and log transforms in both directions.
 *
 * The geometry throughout is a 400 x 300 px plot box with its origin at pixel (40, 360): the X references sit at
 * (40, 360) and (440, 360), the Y references at (40, 360) and (40, 60). Every expected value below is
 * hand-derivable from that, which is what makes a failure readable.
 */

/** Build a calibrated XYAxes from four (px, py, dx, dy) points. */
function calibrated(
  points: readonly [number, number, string, string][],
  { logX = false, logY = false, noRotation = false } = {}
): XYAxes {
  const calib = new Calibration(2);
  for (const [px, py, dx, dy] of points) calib.addPoint(px, py, dx, dy);
  const axes = new XYAxes();
  expect(axes.calibrate(calib, logX, logY, noRotation), 'calibration should succeed').toBe(true);
  return axes;
}

/** X1=(40,360)=2, X2=(440,360)=12, Y1=(40,360)=-1, Y2=(40,60)=5: 40 px per X unit, 50 px per Y unit. */
const ORDINARY: [number, number, string, string][] = [
  [40, 360, '2', '0'],
  [440, 360, '12', '0'],
  [40, 360, '0', '-1'],
  [40, 60, '0', '5'],
];

/** The same box turned 90°: X runs UP the image (30 px per unit), Y runs across it (400/6 px per unit). */
const ROTATED_90: [number, number, string, string][] = [
  [40, 360, '2', '0'],
  [40, 60, '12', '0'],
  [40, 360, '0', '-1'],
  [440, 360, '0', '5'],
];

describe('XYAxes - linear', () => {
  it('round-trips an interior point through dataToPixel and back', () => {
    const axes = calibrated(ORDINARY);
    // x: 40 + (7 - 2) * 40 = 240. y: 360 - (2 + 1) * 50 = 210.
    const px = axes.dataToPixel(7, 2);
    expect(px.x).toBeCloseTo(240, 9);
    expect(px.y).toBeCloseTo(210, 9);

    const data = axes.pixelToData(240, 210);
    expect(data[0]).toBeCloseTo(7, 12);
    expect(data[1]).toBeCloseTo(2, 12);
  });

  it('reads a point where Y crosses zero, between two non-zero references', () => {
    // x: 2 + 100 / 40 = 4.5. y: -1 + 50 / 50 = 0.
    const data = calibrated(ORDINARY).pixelToData(140, 310);
    expect(data[0]).toBeCloseTo(4.5, 12);
    expect(data[1]).toBeCloseTo(0, 12);
  });

  it('handles a figure whose axes are rotated 90°', () => {
    // X is the VERTICAL screen direction here, so a mutant that assumes x-data
    // maps to x-pixels survives the ordinary case above and dies here.
    // y: 360 - (7 - 2) * 30 = 210. x: 40 + (2 + 1) * 400 / 6 = 240.
    const axes = calibrated(ROTATED_90);
    const px = axes.dataToPixel(7, 2);
    expect(px.x).toBeCloseTo(240, 9);
    expect(px.y).toBeCloseTo(210, 9);

    const data = axes.pixelToData(240, 210);
    expect(data[0], 'X').toBeCloseTo(7, 12);
    expect(data[1], 'Y').toBeCloseTo(2, 12);
  });
});

describe('XYAxes - rotation correction', () => {
  // A rotation-correction test on PERPENDICULAR axes cannot tell a working
  // correction from a broken one, because the correction is a no-op there.
  // Hence two cases: one pins the no-op, the other pins a geometry where the
  // flag actually decides the answer.
  it('is a no-op when the axes are already perpendicular', () => {
    const on = calibrated(ROTATED_90).pixelToData(100, 100);
    const off = calibrated(ROTATED_90, { noRotation: true }).pixelToData(100, 100);
    expect(off[0]).toBeCloseTo(on[0]!, 12);
    expect(off[1]).toBeCloseTo(on[1]!, 12);
  });

  it('CHANGES the reading on a skewed calibration, which is the whole point', () => {
    // The y axis leans: its second reference is offset 60 px in x, so the two
    // axes are not perpendicular and the correction has something to do.
    //   Corrected: X = 0.05 px + 0.01 py - 5.6 (constant along the leaning Y axis),
    //   so (240, 210) reads 12 + 2.1 - 5.6 = 8.5.
    //   Uncorrected: X = 0.05 (px - 40), so the same pixel reads 10.
    //   Y = 0.2 (360 - py) either way: 30.
    const skewed: [number, number, string, string][] = [
      [40, 360, '0', '0'],
      [440, 360, '20', '0'],
      [40, 360, '0', '0'],
      [100, 60, '0', '60'],
    ];
    const corrected = calibrated(skewed).pixelToData(240, 210);
    const uncorrected = calibrated(skewed, { noRotation: true }).pixelToData(240, 210);

    expect(corrected[0]).toBeCloseTo(8.5, 9);
    expect(uncorrected[0]).toBeCloseTo(10, 9);
    // If the flag were ignored these would be equal.
    expect(Math.abs(corrected[0]! - uncorrected[0]!)).toBeGreaterThan(1);
    // y is unaffected by the lean, which is what makes the x difference legible.
    expect(corrected[1]).toBeCloseTo(30, 9);
    expect(corrected[1]).toBeCloseTo(uncorrected[1]!, 12);
  });
});

describe('XYAxes - log scales', () => {
  it('places a point by decade across an extreme range', () => {
    // X: 1e-3 -> 1e9, twelve decades over 400 px. Y: 1e-8 -> 1e4, twelve decades over 300 px.
    // 1e3 is six decades in on X: 40 + 200 = 240. 1e-2 is six decades in on Y: 360 - 150 = 210.
    const axes = calibrated(
      [
        [40, 360, '1e-3', '0'],
        [440, 360, '1e9', '0'],
        [40, 360, '0', '1e-8'],
        [40, 60, '0', '1e4'],
      ],
      { logX: true, logY: true }
    );
    const px = axes.dataToPixel(1e3, 1e-2);
    expect(px.x).toBeCloseTo(240, 9);
    expect(px.y).toBeCloseTo(210, 9);
  });

  it('handles a log axis running in the NEGATIVE direction', () => {
    // Both axes are negative throughout (the same decades as above, negated).
    // The class carries dedicated isLogScaleXNegative/YNegative state for
    // this, and nothing else in our suite reaches it.
    const axes = calibrated(
      [
        [40, 360, '-1e-3', '0'],
        [440, 360, '-1e9', '0'],
        [40, 360, '0', '-1e-8'],
        [40, 60, '0', '-1e4'],
      ],
      { logX: true, logY: true }
    );
    const px = axes.dataToPixel(-1e3, -1e-2);
    expect(px.x).toBeCloseTo(240, 9);
    expect(px.y).toBeCloseTo(210, 9);
  });

  it('round-trips a point back out of a log calibration', () => {
    // The pixelToData direction on a log axis, which the cases above do not cover.
    // X: 4 -> 4e4, four decades over 400 px, so 240 is two decades in: 400.
    // Y: 0.02 -> 20, three decades over 300 px, so 260 is one decade in: 0.2.
    const axes = calibrated(
      [
        [40, 360, '4', '0'],
        [440, 360, '4e4', '0'],
        [40, 360, '0', '0.02'],
        [40, 60, '0', '20'],
      ],
      { logX: true, logY: true }
    );
    const px = axes.dataToPixel(400, 0.2);
    expect(px.x).toBeCloseTo(240, 9);
    expect(px.y).toBeCloseTo(260, 9);

    const data = axes.pixelToData(240, 260);
    expect(data[0]).toBeCloseTo(400, 9);
    expect(data[1]).toBeCloseTo(0.2, 12);
  });
});

/**
 * ⚑ THE LOG AXIS THAT CANNOT EXIST - refused by the MODEL, not only by the UI.
 *
 * `Math.log(0)` is −Infinity and `Math.log(negative)` is NaN, and
 * `processCalibration` fed both straight into the transform matrix and then
 * returned true regardless: `isCalibrated()` said yes while every reading came
 * back null.
 *
 * The interactive path already refused this (the `logScaleGuards` in
 * engine/axesTypeConfigs.ts), whose comment named the defect exactly: every
 * value read back NaN while calibrate() still reported success. But the model has MORE THAN ONE ENTRANCE: `core/plotData.ts` calls
 * `calibrate()` when loading a project and never inspects the result, and the
 * StarryDigitizer/Engauge importers call it directly too. Everything that
 * arrives by file therefore walked past the guard.
 *
 * Found while writing importer tests: a StarryDigitizer project with a log
 * axis calibrated at zero imported "successfully".
 */
describe('a log axis whose endpoints cannot be logged is refused', () => {
  const box = (x1: string, x2: string, y1: string, y2: string) =>
    [
      [40, 360, x1, '0'],
      [440, 360, x2, '0'],
      [40, 360, '0', y1],
      [40, 60, '0', y2],
    ] as const;

  function tryCalibrate(pts: readonly (readonly [number, number, string, string])[], opts: { logX?: boolean; logY?: boolean }) {
    const calib = new Calibration(2);
    for (const [px, py, dx, dy] of pts) calib.addPoint(px, py, dx, dy);
    const axes = new XYAxes();
    return { ok: axes.calibrate(calib, opts.logX ?? false, opts.logY ?? false, false), axes };
  }

  it('refuses a log X axis with a zero endpoint', () => {
    const { ok, axes } = tryCalibrate(box('0', '100', '0', '10'), { logX: true });
    expect(ok).toBe(false);
    expect(axes.isCalibrated()).toBe(false);
  });

  it('refuses a log Y axis with a zero endpoint', () => {
    const { ok } = tryCalibrate(box('0', '10', '0', '100'), { logY: true });
    expect(ok).toBe(false);
  });

  it('⚑ refuses endpoints of MIXED sign, which log10 turns into NaN', () => {
    // The all-negative case below is legitimate and must stay legitimate; it
    // is the MIX that has no logarithm. A guard written as "both must be
    // positive" would break the negative decade axis WPD supports.
    expect(tryCalibrate(box('-1', '100', '0', '10'), { logX: true }).ok).toBe(false);
    expect(tryCalibrate(box('1', '-100', '0', '10'), { logX: true }).ok).toBe(false);
  });

  it('still accepts an all-NEGATIVE log axis, which WPD supports', () => {
    const { ok, axes } = tryCalibrate(box('-100', '-1', '0', '10'), { logX: true });
    expect(ok).toBe(true);
    // −100 at the left edge and −1 at the right: the midpoint is −10.
    expect(axes.pixelToData(240, 360)[0]).toBeCloseTo(-10, 6);
  });

  it('still accepts an ordinary positive log axis', () => {
    const { ok, axes } = tryCalibrate(box('1', '100', '0', '10'), { logX: true });
    expect(ok).toBe(true);
    expect(axes.pixelToData(240, 360)[0]).toBeCloseTo(10, 6);
  });

  it('leaves a LINEAR axis through zero completely alone', () => {
    // The commonest calibration there is. The guard must be conditional on the
    // log flag, or it refuses almost every real figure.
    expect(tryCalibrate(box('0', '100', '-50', '50'), {}).ok).toBe(true);
  });

  it('⚑ a refused calibration reads NOTHING, rather than reading NaN', () => {
    // The point of returning false: `isCalibrated()` is what every caller
    // consults before showing a number, so an honest false is what keeps the
    // NaN off the screen and out of the export.
    const { axes } = tryCalibrate(box('0', '100', '0', '10'), { logX: true });
    expect(axes.isCalibrated()).toBe(false);
  });
});

/**
 * ⚑ getBounds UNDOES THE NEGATIVE-DECADE REFLECTION - round-2 audit.
 *
 * For an axis calibrated −100..−1 the stored xmin/xmax hold log10(−x); the
 * reflection is applied in `pixelToData` and was never undone here, so
 * getBounds reported +100/+1. `calibrationCheck` then took Math.log(−100) =
 * NaN, its finiteness filter rejected the box, and the Check-calibration
 * overlay silently drew NOTHING on exactly the axis type it helps most.
 * Readings themselves were always correct.
 */
describe('the bounds of a negative-decade log axis', () => {
  it('⚑ come back negative, as the user typed them', () => {
    const axes = calibrated(
      [
        [40, 360, '-100', '0'],
        [440, 360, '-1', '0'],
        [40, 360, '0', '1'],
        [40, 60, '0', '10'],
      ],
      { logX: true }
    );
    const b = axes.getBounds();
    expect(b.x1).toBeCloseTo(-100, 6);
    expect(b.x2).toBeCloseTo(-1, 6);
  });

  it('agrees with what pixelToData reads at the same two pixels', () => {
    // The invariant that makes the bounds usable at all: a bound is the value
    // AT that calibration pixel.
    const axes = calibrated(
      [
        [40, 360, '-100', '0'],
        [440, 360, '-1', '0'],
        [40, 360, '0', '1'],
        [40, 60, '0', '10'],
      ],
      { logX: true }
    );
    expect(axes.getBounds().x1).toBeCloseTo(axes.pixelToData(40, 360)[0]!, 6);
    expect(axes.getBounds().x2).toBeCloseTo(axes.pixelToData(440, 360)[0]!, 6);
  });

  it('still reports an ordinary positive log axis unchanged', () => {
    const axes = calibrated(
      [
        [40, 360, '1', '0'],
        [440, 360, '100', '0'],
        [40, 360, '0', '1'],
        [40, 60, '0', '10'],
      ],
      { logX: true }
    );
    expect(axes.getBounds().x1).toBeCloseTo(1, 6);
    expect(axes.getBounds().x2).toBeCloseTo(100, 6);
  });

  it('leaves a linear axis alone', () => {
    const axes = calibrated([
      [40, 360, '-50', '0'],
      [440, 360, '50', '0'],
      [40, 360, '0', '0'],
      [40, 60, '0', '10'],
    ]);
    expect(axes.getBounds().x1).toBeCloseTo(-50, 6);
    expect(axes.getBounds().x2).toBeCloseTo(50, 6);
  });
});
