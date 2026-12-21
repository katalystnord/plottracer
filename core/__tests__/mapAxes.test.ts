import { describe, expect, it } from 'vitest';
import { MapAxes } from '../axes/map.js';
import { Calibration } from '../calibration.js';

/**
 * Tests the map (scale bar) calibration: reading positions, distances and areas through the scale, for both origins.
 *
 * The calibration in the first blocks: a reference bar from (30, 50) to (60, 90), a 3-4-5 triangle and so exactly
 * 50 px long, declared to span 400 um. So the scale is 8 um per pixel, and every expected number below is
 * hand-derivable from that.
 */

/** A 50 px reference bar, declared as `length` units, in an image `imageHeight` px tall. */
function calibrated(
  length: string,
  origin: 'top-left' | 'bottom-left',
  imageHeight: number
): MapAxes {
  const calib = new Calibration(2);
  calib.addPoint(30, 50, '', '');
  calib.addPoint(60, 90, '', '');
  const axes = new MapAxes();
  expect(axes.calibrate(calib, length, 'um', origin, imageHeight), 'calibration should succeed').toBe(true);
  return axes;
}

describe('MapAxes - top-left origin', () => {
  const axes = calibrated('400', 'top-left', 300);

  it('reads a pixel through the scale, y increasing downwards', () => {
    // (15, 35) px at 8 um/px.
    const data = axes.pixelToData(15, 35);
    expect(data[0]).toBe(120);
    expect(data[1]).toBe(280);
  });

  it('converts a distance by the scale', () => {
    // 12 px at 8 um/px.
    expect(axes.pixelToDataDistance(12)).toBe(96);
  });

  it('converts an area by the scale SQUARED', () => {
    // ⚑ The one worth having: area scales with the square, so 12 px² is
    // 12 * 64 = 768 um², not 96. A mutant that reuses the linear factor
    // survives the distance assertion above and dies here.
    expect(axes.pixelToDataArea(12)).toBe(768);
  });
});

describe('MapAxes - bottom-left origin', () => {
  const axes = calibrated('400', 'bottom-left', 300);

  it('flips y against the image height', () => {
    // ⚑ The non-obvious number: (300 - 35 - 1) * 8 = 2112. The `- 1` is what
    // makes the bottom row of pixels y = 0, and it is precisely the kind of
    // thing a mutant flips silently.
    const data = axes.pixelToData(15, 35);
    expect(data[0]).toBe(120);
    expect(data[1]).toBe(2112);
  });

  it('puts the bottom row of pixels at y = 0', () => {
    // Row 299 is the last row of a 300 px image.
    expect(axes.pixelToData(5, 299)).toEqual([40, 0]);
  });

  it('leaves distance and area unaffected by the origin choice', () => {
    // Origin decides where zero is; it does not change the scale.
    expect(axes.pixelToDataDistance(12)).toBe(96);
    expect(axes.pixelToDataArea(12)).toBe(768);
  });
});

describe('MapAxes - what it does NOT provide', () => {
  it('has no dataToPixel: it always answers the origin', () => {
    // Stated rather than left to be discovered. A map calibration is a scale
    // bar, so there is no inverse mapping to a unique pixel. Asserted so that
    // if someone ever implements it, this test fails and forces the decision
    // to be deliberate.
    const axes = calibrated('400', 'top-left', 300);
    expect(axes.dataToPixel(120, 280)).toEqual({ x: 0, y: 0 });
  });
});

describe('MapAxes.calibrate refuses too few calibration points (v2.0 audit)', () => {
  it('refuses rather than indexing an out-of-range getPoint() into a crash', () => {
    // A hand-edited or corrupted file with fewer than 2 points for a Map
    // axes used to hit `cal.getPoint(1)!` with nothing there, throwing a raw
    // TypeError deep inside core/ (masked in practice only because
    // PlotData.deserialize wraps the call in a blanket try/catch).
    const calib = new Calibration(2);
    calib.addPoint(10, 10, '', '');
    const axes = new MapAxes();
    expect(axes.calibrate(calib, '100', 'm', 'top-left', 500)).toBe(false);
    expect(axes.isCalibrated()).toBe(false);
  });

  it('refuses zero points too', () => {
    const axes = new MapAxes();
    expect(axes.calibrate(new Calibration(2), '100', 'm', 'top-left', 500)).toBe(false);
  });
});

/**
 * ⚑ A SCALE THAT MEASURES NOTHING - refused, rather than reported as success.
 *
 * `processCalibration` divided by `dist` (the pixel length of the reference
 * line) and multiplied by `scaleLength` (its real-world length), and returned
 * true whatever those were. MAP_AXES_CONFIG.buildAxes even carries
 * `if (!ok) return { error: 'Calibration failed - ...' }` - a refusal that
 * could never fire, which is the "a check that did not run looks exactly like
 * a check that passed" shape.
 *
 * The reachable case is not exotic. A user drawing a scale bar and typing 0
 * for its length got a calibration that reported success, showed no error, and
 * made EVERY distance and area read exactly 0 - a silently wrong number on the
 * primary path, with nothing on screen to question. A non-numeric entry read
 * null instead; coincident endpoints likewise.
 */
describe('a reference line that cannot set a scale is refused', () => {
  function tryScale(p1: [number, number], p2: [number, number], length: number | string) {
    const cal = new Calibration(2);
    cal.addPoint(p1[0], p1[1], '0', '0');
    cal.addPoint(p2[0], p2[1], '0', '0');
    const axes = new MapAxes();
    return { ok: axes.calibrate(cal, length, 'mm', 'top-left', 500), axes };
  }

  it('⚑ refuses a reference length of ZERO, which made every measurement read 0', () => {
    expect(tryScale([100, 100], [300, 100], 0).ok).toBe(false);
    expect(tryScale([100, 100], [300, 100], '0').ok).toBe(false);
  });

  it('refuses a negative reference length, which has no meaning as a distance', () => {
    expect(tryScale([100, 100], [300, 100], -5).ok).toBe(false);
  });

  it('refuses a reference length that is not a number at all', () => {
    expect(tryScale([100, 100], [300, 100], 'abc').ok).toBe(false);
    expect(tryScale([100, 100], [300, 100], '').ok).toBe(false);
  });

  it('⚑ refuses COINCIDENT endpoints, which divide by a zero pixel distance', () => {
    // The click path keeps the two apart (distinctPixelSteps), but a loaded
    // project calls calibrate() directly.
    expect(tryScale([100, 100], [100, 100], 10).ok).toBe(false);
  });

  it('accepts an ordinary scale and reads through it', () => {
    const { ok, axes } = tryScale([100, 100], [300, 100], 10);
    expect(ok).toBe(true);
    // 200px is 10mm, so 400px along x is 20mm.
    expect(axes.pixelToData(400, 0)[0]).toBeCloseTo(20, 9);
  });

  it('accepts a fractional length, which a scale bar often has', () => {
    expect(tryScale([100, 100], [300, 100], '2.5').ok).toBe(true);
  });

  it('a refused calibration reports itself uncalibrated', () => {
    const { axes } = tryScale([100, 100], [300, 100], 0);
    expect(axes.isCalibrated()).toBe(false);
  });
});

/**
 * ⚑ THE SCALE LENGTH GOES THROUGH InputParser - round-2 audit.
 *
 * It was the last calibration value in the app still using `parseFloat` - a
 * PREFIX parser. `core/inputParser.ts`'s own doc-table records what that
 * costs: `"1,000"` became `1`, i.e. *"Every value 1000x wrong"*, and `"5 kg"`
 * became `5`. The app-wide fix was to parse the WHOLE string with `Number()`
 * and refuse anything that is not entirely a number; map's scale length never
 * got it, so it kept the prefix behaviour on the primary map path, reachable
 * by typing.
 *
 * Refusing is the right answer, not silently interpreting: a length the user
 * wrote with a separator is a length the app should ask them to re-enter, not
 * one it should guess at.
 */
describe('the reference length is parsed the way every other value is', () => {
  function readX(length: string): number | null {
    const cal = new Calibration(2);
    cal.addPoint(100, 100, '0', '0');
    cal.addPoint(300, 100, '0', '0'); // 200 px
    const axes = new MapAxes();
    if (!axes.calibrate(cal, length, 'm', 'top-left', 500)) return null;
    return axes.pixelToData(400, 0)[0]!; // 400 px = 2x the reference
  }

  it('⚑ REFUSES a thousands separator rather than reading its first group', () => {
    // The defect: `parseFloat("1,000")` is 1, so a scale bar labelled 1,000 m
    // calibrated at 1 m and every distance came out 1000x too small, silently.
    // Now refused, exactly as the same input is refused on every other axis.
    expect(readX('1,000')).toBeNull();
  });

  it('⚑ REFUSES a unit suffix, which parseFloat would have swallowed', () => {
    expect(readX('5 km')).toBeNull();
    expect(readX('5%')).toBeNull();
  });

  it('accepts scientific notation, which IS entirely a number', () => {
    expect(readX('1e3')).toBeCloseTo(2000, 6);
  });

  it('reads a plain number unchanged', () => {
    expect(readX('10')).toBeCloseTo(20, 6);
  });

  it('reads a decimal unchanged', () => {
    expect(readX('2.5')).toBeCloseTo(5, 6);
  });

  it('still refuses what it refused before - zero, negative, empty, non-numeric', () => {
    expect(readX('0')).toBeNull();
    expect(readX('-5')).toBeNull();
    expect(readX('')).toBeNull();
    expect(readX('abc')).toBeNull();
  });

  it('⚑ refuses a DATE, which is not a length however well it parses', () => {
    expect(readX('2024/01/01')).toBeNull();
  });
});
