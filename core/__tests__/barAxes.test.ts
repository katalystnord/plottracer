import { describe, expect, it } from 'vitest';
import { BarAxes } from '../axes/bar.js';
import { Calibration } from '../calibration.js';

/**
 * BarAxes - the geometry, the orientation, and the readout.
 *
 * ⚑ WHY THIS FILE EXISTS. `bar.ts` scored **41.18%** on mutation testing with 37
 * mutants uncovered - the weakest axes class in the project, and the only one the
 * pre-v2.0 audit did NOT move (40% → 41%, while xy went 45→68 and polar 35→63).
 * That matters because **v2.0 rewrites this model**: building the bar record on top
 * of a file where three changes in five go unnoticed is building on green-but-
 * unchecked ground.
 *
 * `barCalibrateGuards.test.ts` already covers what calibrate() REFUSES. This covers
 * what it does when it accepts: the orientation classifier, the projection, log
 * scale, and the two methods whose contents nothing had ever asserted.
 */

/** Calibrate a bar chart from two points, given as pixels and their values. */
function bar(
  p1: [number, number],
  p2: [number, number],
  v1 = '0',
  v2 = '100',
  { isLog = false, isRotated = false } = {}
): BarAxes {
  const cal = new Calibration(2);
  cal.addPoint(p1[0], p1[1], '0', v1);
  cal.addPoint(p2[0], p2[1], '0', v2);
  const axes = new BarAxes();
  expect(axes.calibrate(cal, isLog, isRotated)).toBe(true);
  return axes;
}

describe('which way the bars run - the orientation classifier', () => {
  // ⚑ FOUR BRANCHES, and every one of them had surviving mutants: the 270° test
  // could be replaced by `true`, by `false`, by `<=`, by `>=`, and by `+270` and the
  // suite noticed none of it. The classifier decides whether a figure's bars are read
  // vertically or horizontally, so getting it wrong does not throw - it silently
  // reads the wrong dimension of every bar.
  //
  // Image y runs DOWN, so a baseline BELOW the top means y decreases upward.
  it.each([
    ['vertical, value increasing upward', [100, 300], [100, 100], 'Y', 'increasing'],
    ['vertical, value increasing downward', [100, 100], [100, 300], 'Y', 'decreasing'],
    ['horizontal, value increasing rightward', [100, 200], [300, 200], 'X', 'increasing'],
    ['horizontal, value increasing leftward', [300, 200], [100, 200], 'X', 'decreasing'],
  ] as const)('reads %s', (_label, p1, p2, axis, direction) => {
    const o = bar([...p1] as [number, number], [...p2] as [number, number]).getOrientation();
    expect(o.axes).toBe(axis);
    expect(o.direction).toBe(direction);
  });

  it('classifies by a 30° TOLERANCE, not by exactness', () => {
    // ⚑ The tolerance is the whole point of the classifier: a scanned or
    // hand-drawn figure is never exactly vertical, and a calibration clicked by hand
    // never is either. A 20° lean must still read as vertical.
    const leaning = bar([100, 300], [100 + 70, 300 - 190]); // ~20° off vertical
    expect(leaning.getOrientation().axes).toBe('Y');
    expect(leaning.getOrientation().direction).toBe('increasing');
  });

  it('matches NO branch at 45°, and keeps the constructed default', () => {
    // Outside every tolerance (45° is 15° beyond the nearest), so the classifier
    // falls through and the object keeps what it was constructed with: axes 'Y',
    // direction 'increasing'. Checked with the chart declared ROTATED, which is the
    // only way to see the raw classification - see the next test for why.
    const diagonal = bar([100, 300], [300, 100], '0', '100', { isRotated: true });
    expect(diagonal.getOrientation().angle).toBeCloseTo(45, 6);
    expect(diagonal.getOrientation().axes).toBe('Y');
    expect(diagonal.getOrientation().direction).toBe('increasing');
  });

  it('⚑ SILENTLY SQUARES an unclassifiable calibration to vertical', () => {
    // ⚑ FOUND BY WRITING THIS TEST - I expected the 45° angle to survive and it did
    // not. On an unrotated chart the fall-through default ('Y') feeds straight into
    // the squaring-up step, so `x2 = x1` is applied and the orientation is then
    // RECOMPUTED as exactly 90°. A calibration too diagonal to classify therefore
    // reports itself as a clean vertical axis, with the evidence of the ambiguity
    // erased.
    //
    // Pinned as the behaviour it is, not endorsed: this is the "we RECORD, we do not
    // interpret" line, and v2.0 owns this model. If the bar model keeps the
    // fall-through it should say so on screen rather than resolve it in silence.
    const diagonal = bar([100, 300], [300, 100]); // 45°, unrotated
    expect(diagonal.getOrientation().angle).toBeCloseTo(90, 6);
    expect(diagonal.getOrientation().axes).toBe('Y');
  });

  it('reports the measured ANGLE alongside the classification', () => {
    expect(bar([100, 300], [100, 100]).getOrientation().angle).toBeCloseTo(90, 6);
    expect(bar([100, 200], [300, 200]).getOrientation().angle).toBeCloseTo(0, 6);
  });
});

describe('squaring up an unrotated chart', () => {
  it('forces a vertical axis to be exactly vertical', () => {
    // ⚑ `this.x2 = this.x1` - and its sibling `this.y2 = this.y1`, whose mutant
    // survived. On a chart declared NOT rotated, the value axis is taken to be truly
    // vertical (or truly horizontal) and the clicked lean is treated as aim error.
    // The observable consequence is that the reading stops depending on the
    // perpendicular coordinate at all.
    const leaning = bar([100, 300], [130, 100]); // clicked 30px off vertical
    // Two pixels at the same height but far apart horizontally must read the SAME
    // value once the axis has been squared up.
    expect(leaning.pixelToData(100, 200)[0]).toBeCloseTo(leaning.pixelToData(900, 200)[0]!, 9);
  });

  it('forces a horizontal axis to be exactly horizontal', () => {
    const leaning = bar([100, 200], [300, 230]); // clicked 30px off horizontal
    expect(leaning.pixelToData(200, 100)[0]).toBeCloseTo(leaning.pixelToData(200, 900)[0]!, 9);
  });

  it('KEEPS the lean when the chart is declared rotated', () => {
    // The other side of the same branch: a genuinely rotated figure must not be
    // squared up, or the rotation it declares is thrown away.
    const rotated = bar([100, 300], [130, 100], '0', '100', { isRotated: true });
    expect(rotated.isRotated()).toBe(true);
    expect(rotated.pixelToData(100, 200)[0]).not.toBeCloseTo(rotated.pixelToData(900, 200)[0]!, 6);
  });
});

describe('reading a bar back', () => {
  it('projects onto the value axis and interpolates between the two references', () => {
    const axes = bar([100, 300], [100, 100]); // 0 at y=300, 100 at y=100
    expect(axes.pixelToData(100, 300)[0]).toBeCloseTo(0, 9);
    expect(axes.pixelToData(100, 100)[0]).toBeCloseTo(100, 9);
    expect(axes.pixelToData(100, 200)[0]).toBeCloseTo(50, 9);
  });

  it('EXTRAPOLATES past the references rather than clamping', () => {
    // A bar can legitimately exceed the tick the user calibrated against, so the
    // mapping must keep going. Clamping would quietly cap the tallest bar.
    const axes = bar([100, 300], [100, 100]);
    expect(axes.pixelToData(100, 400)[0]).toBeCloseTo(-50, 9);
    expect(axes.pixelToData(100, 0)[0]).toBeCloseTo(150, 9);
  });

  it('honours a non-zero baseline value', () => {
    const axes = bar([100, 300], [100, 100], '20', '120');
    expect(axes.pixelToData(100, 200)[0]).toBeCloseTo(70, 9);
  });

  it('reads a LOG axis in decades, not linearly', () => {
    // ⚑ The log branch converts both references to log10 at calibration and raises
    // the result back at read time. Halfway between 1 and 100 is 10, not 50.
    const axes = bar([100, 300], [100, 100], '1', '100', { isLog: true });
    expect(axes.isLog()).toBe(true);
    expect(axes.pixelToData(100, 200)[0]).toBeCloseTo(10, 6);
    expect(axes.pixelToData(100, 300)[0]).toBeCloseTo(1, 6);
    expect(axes.pixelToData(100, 100)[0]).toBeCloseTo(100, 6);
  });

  it('reports NOT log for a linear chart', () => {
    expect(bar([100, 300], [100, 100]).isLog()).toBe(false);
    expect(bar([100, 300], [100, 100]).isRotated()).toBe(false);
  });
});

describe('dataToPixel - v2.0: the exact inverse, restricted to the calibrated line', () => {
  it('inverts a plain vertical calibration', () => {
    const axes = bar([100, 300], [100, 100]); // 0 at y=300, 100 at y=100
    const p = axes.dataToPixel(70);
    expect(p.x).toBeCloseTo(100, 9);
    expect(p.y).toBeCloseTo(160, 9);
    // and the round trip returns the same value
    expect(axes.pixelToData(p.x, p.y)[0]).toBeCloseTo(70, 9);
  });

  it('inverts a horizontal calibration', () => {
    const axes = bar([100, 200], [300, 200]); // 0 at x=100, 100 at x=300
    const p = axes.dataToPixel(25);
    expect(p.x).toBeCloseTo(150, 9);
    expect(p.y).toBeCloseTo(200, 9);
  });

  it('round-trips pixelToData -> dataToPixel -> pixelToData across the whole line, including extrapolated points', () => {
    const axes = bar([100, 300], [100, 100]);
    for (const y of [0, 50, 100, 150, 200, 250, 300, 400]) {
      const value = axes.pixelToData(100, y)[0]!;
      const back = axes.dataToPixel(value);
      expect(axes.pixelToData(back.x, back.y)[0]).toBeCloseTo(value, 6);
    }
  });

  it('inverts a LOG axis in decades, not linearly', () => {
    const axes = bar([100, 300], [100, 100], '1', '100', { isLog: true });
    const p = axes.dataToPixel(10); // halfway in log space, not halfway in value
    expect(p.y).toBeCloseTo(200, 6);
    expect(axes.pixelToData(p.x, p.y)[0]).toBeCloseTo(10, 6);
  });

  // ⚑ {NaN, NaN}, never {0, 0} - {0,0} is both a real image coordinate and the
  // old stub's sentinel, so returning it here would be silently indistinguishable
  // from "cannot invert" (see spider.ts's dataToPixel for the same rule, and the
  // file header for why this matters).
  it('returns NaN, not {0,0}, for a non-positive value on a log axis', () => {
    const axes = bar([100, 300], [100, 100], '1', '100', { isLog: true });
    const p = axes.dataToPixel(0);
    expect(p.x).toBeNaN();
    expect(p.y).toBeNaN();
  });

  it('returns NaN, not {0,0}, before calibration', () => {
    const p = new BarAxes().dataToPixel(50);
    expect(p.x).toBeNaN();
    expect(p.y).toBeNaN();
  });

  it('a same-value calibration is refused by calibrate() itself (v2.0 audit), not merely tolerated by dataToPixel', () => {
    // Was: calibrate() accepted p1===p2 and dataToPixel's own denom===0 guard
    // caught the fallout. barCalibrateGuards.test.ts now covers the refusal;
    // dataToPixel's guard stays as defense-in-depth for any future caller
    // that reaches this state some other way, so it's still exercised via
    // the uncalibrated-axes case above rather than through calibrate().
    const cal = new Calibration(2);
    cal.addPoint(100, 300, '0', '50');
    cal.addPoint(100, 100, '0', '50');
    const axes = new BarAxes();
    expect(axes.calibrate(cal, false, false)).toBe(false);
    expect(axes.isCalibrated()).toBe(false);
  });
});

describe('the declared baseline (v2.0) - a setting, not a calibration value', () => {
  it('defaults to a shared baseline at zero -- the ordinary bar chart, walked past', () => {
    const axes = new BarAxes();
    expect(axes.hasDeclaredBaseline()).toBe(true);
    expect(axes.getBaselineValue()).toBe(0);
  });

  it('is set independently of calibrate() and survives it', () => {
    const axes = bar([100, 300], [100, 100]);
    axes.setBaseline(true, 20);
    expect(axes.hasDeclaredBaseline()).toBe(true);
    expect(axes.getBaselineValue()).toBe(20);
  });

  it('can be declared absent, for a floating/offset series', () => {
    const axes = new BarAxes();
    axes.setBaseline(false, 0);
    expect(axes.hasDeclaredBaseline()).toBe(false);
  });

  it('refuses a non-finite value at the MODEL, not just the interactive door -- falls back to 0', () => {
    // ⚑ A hand-edited project file reaches this directly (BAR_AXES_CONFIG's
    // checkValues only guards the click path); the axes itself must never
    // land in a state where every derived value reads NaN with no visible
    // reason.
    const axes = new BarAxes();
    axes.setBaseline(true, NaN);
    expect(axes.getBaselineValue()).toBe(0);
    axes.setBaseline(true, Infinity);
    expect(axes.getBaselineValue()).toBe(0);
  });
});

describe('what it declares itself to be', () => {
  it('needs two calibration points and is two-dimensional', () => {
    const axes = new BarAxes();
    expect(axes.numCalibrationPointsRequired()).toBe(2);
    expect(axes.getDimensions()).toBe(2);
    expect(axes.isCalibrated()).toBe(false);
  });

  it('labels its columns Category and Y', () => {
    // ⚑ `Category`, not `Label` (WPD's name for it) - renamed on David's call so the
    // table, the Box Plot tuple field and the categorical export all use one word.
    // It is a breaking header change for anything parsing a v1.0-v1.2 Bar export by
    // column NAME, which is why it is pinned rather than left to drift back.
    expect(new BarAxes().getAxesLabels()).toEqual(['Category', 'Y']);
  });

  it('names itself Bar', () => {
    // dataPointsHaveLabels/dataPointsLabelPrefix used to live here too, but
    // described a fallback-naming behaviour ("Bar0"/"Slice0") deliberately
    // deleted in v2.0 (see calibrationSession.ts's own comment on
    // autoLabelTuple) -- removed as vestigial fields nothing read any more,
    // rather than left as a stale trap for a future "Bar<i>" regression.
    expect(new BarAxes().name).toBe('Bar');
  });
});

describe('metadata is COPIED, not aliased', () => {
  it('survives the caller mutating what it passed in or got back', () => {
    const axes = new BarAxes();
    const stored = { orientation: 'vertical' };
    axes.setMetadata(stored);
    stored.orientation = 'changed';
    expect(axes.getMetadata()).toEqual({ orientation: 'vertical' });

    const read = axes.getMetadata() as { orientation: string };
    read.orientation = 'changed too';
    expect(axes.getMetadata()).toEqual({ orientation: 'vertical' });
  });
});

/**
 * A bar's datum is ONE point, its end away from 0 (David, 2026-11-05: "Just use the 0 value where there is a 0 value
 * and that is it"; the bar is drawn down to 0 only to make it easier to read). The 0 on the value axis says which end
 * of a drawn bar is the point; docs/v2.7-workflow-walk.md, "The category axis on two tick marks", the cases.
 * P1 and P2 on the value axis at 40 px per unit when linear; Cat 1 clicked where the walk sends it, on the frame.
 */
function walked(v1: string, v2: string, catPy: number, isLog = false): BarAxes {
  const cal = new Calibration(2);
  cal.addPoint(100, 400, '0', v1);
  cal.addPoint(100, 0, '0', v2);
  cal.addPoint(150, catPy, '0', '0');
  const axes = new BarAxes();
  expect(axes.calibrate(cal, isLog, false)).toBe(true);
  return axes;
}

describe('which end of a bar is its point: the end away from 0', () => {
  it('given negative bars and Cat 1 on the frame below 0, the reference is 0, not the frame', () => {
    expect(walked('-2', '8', 400).getBaselineValue()).toBe(0);
  });
  it('given bars hanging down from 0 at the top of the frame, the reference is 0', () => {
    expect(walked('-10', '-2', 400).getBaselineValue()).toBe(0);
  });
  it('given an ordinary chart with Cat 1 clicked a pixel off the 0 line, the reference is still 0', () => {
    expect(walked('0', '10', 399).getBaselineValue()).toBe(0);
    expect(walked('0', '10', 401).getBaselineValue()).toBe(0);
  });
  it('given a linear axis with no 0 drawn on it (the frame at 50), the reference is the frame', () => {
    expect(walked('50', '100', 400).getBaselineValue()).toBeCloseTo(50, 9);
  });
  it('given a log axis, which has no 0, the reference is the frame', () => {
    expect(walked('10', '1000', 400, true).getBaselineValue()).toBeCloseTo(10, 9);
  });
});
