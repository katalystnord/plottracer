import { describe, expect, it } from 'vitest';
import {
  BAR_AXES_CONFIG,
  STACKED_AXES_CONFIG,
  CATEGORICAL_LINE_CONFIG,
  BOX_PLOT_AXES_CONFIG,
  HISTOGRAM_AXES_CONFIG,
  CalibrationSession,
} from '../calibrationSession.js';
import { Calibration } from '../../core/calibration.js';
import { BarAxes } from '../../core/axes/bar.js';
import { walkCategoryAxis } from './helpers/categoryWalk.js';

/** The same figure on the STACKED type. ⚑ `isStacked` was a checkbox on Bar
 *  until 2026-09-12; a stacked chart is its own type now, calibrated identically
 *  to a Bar - which is the point of it. */
function calibratedStacked(options: Record<string, string> = {}): CalibrationSession<BarAxes> {
  const s = new CalibrationSession<BarAxes>(STACKED_AXES_CONFIG);
  for (const [key, value] of Object.entries(options)) s.setOption(key, value);
  s.handleCalibrationClick(300, 500);
  s.confirmCalibrationValues(['0']);
  s.handleCalibrationClick(300, 100);
  s.confirmCalibrationValues(['10']);
  walkCategoryAxis(s);
  expect(s.runCalibration()).toBe(true);
  return s;
}

/**
 * A bar's VALUE - the sign convention - and the file-load door that refuses a
 * calibration which cannot produce one.
 *
 * ⚑ WHY THIS FILE EXISTS. Two of the hottest unnoticed lines in
 * `calibrationSession.ts` live here: `barCalibrationValueCheck` (15 mutants,
 * the most of any single line in the file) and Histogram's own
 * `derivedTupleValue` (10). Both were added or last touched in the v2.0 work,
 * and both decide a NUMBER that reaches the export.
 *
 * `barCalibrationValueCheck` is the mirror of the refusal
 * `BarAxes.calibrate()` performs - declared on the config so a LOADED FILE
 * meets it too, because `plotData.deserialize` calls `calibrate()` directly
 * and never inspects its return value. The axes-level half was pinned when it
 * was written; this is the config-level half, on all three types that share
 * it.
 */

/** A Calibration carrying two bar reference values (both in `dy`). */
function barCal(v1: string, v2: string): Calibration {
  const cal = new Calibration(2);
  cal.addPoint(300, 500, '0', v1);
  cal.addPoint(300, 100, '0', v2);
  return cal;
}

describe('barCalibrationValueCheck - the refusal a LOADED file must also meet', () => {
  // All three types share BarAxes and therefore share this check.
  const sharing = [
    ['Bar', BAR_AXES_CONFIG],
    ['Line (categorical)', CATEGORICAL_LINE_CONFIG],
    ['Box Plot', BOX_PLOT_AXES_CONFIG],
  ] as const;

  for (const [name, config] of sharing) {
    it(`${name}: refuses two reference points with the SAME value`, () => {
      // A zero-scale calibration: every bar afterwards reads back that one
      // constant, whatever its height. Silently plausible, never right.
      const refusal = config.checkValues!(barCal('5', '5'), {}, {});
      expect(refusal).toBeTruthy();
      expect(refusal).toMatch(/same value/i);
    });

    it(`${name}: refuses a non-positive endpoint on a LOG value scale`, () => {
      const zero = config.checkValues!(barCal('0', '100'), { isLog: 'true' }, {});
      expect(zero).toBeTruthy();
      expect(zero).toMatch(/log/i);
      expect(config.checkValues!(barCal('-1', '100'), { isLog: 'true' }, {})).toBeTruthy();
    });

    it(`${name}: ACCEPTS the same non-positive values when the scale is linear`, () => {
      // ⚑ The log guard must be conditional on the option. Mutated to
      // unconditional it would refuse an ordinary bar chart whose baseline is
      // zero -- which is the most natural calibration there is.
      expect(config.checkValues!(barCal('0', '100'), { isLog: 'false' }, {})).toBeNull();
      expect(config.checkValues!(barCal('-50', '50'), {}, {})).toBeNull();
    });

    it(`${name}: accepts an ordinary healthy calibration`, () => {
      expect(config.checkValues!(barCal('0', '10'), {}, {})).toBeNull();
      expect(config.checkValues!(barCal('1', '1000'), { isLog: 'true' }, {})).toBeNull();
    });
  }

  it('stays silent about values it cannot parse, leaving those to the parser', () => {
    // Non-numeric input is BarAxes.calibrate's refusal (routed through
    // InputParser), not this one's -- the `Number.isFinite` gate is what keeps
    // the two from reporting the same fault twice with different words.
    expect(BAR_AXES_CONFIG.checkValues!(barCal('abc', '10'), {}, {})).toBeNull();
  });

  it('⚑⚑ there is no baseline value to refuse any more - it is MEASURED (v2.5)', () => {
    // ⚠️ THIS USED TO ASSERT A REFUSAL for a non-numeric `Baseline value`, and
    // the field it guarded is gone. David: *"We set the calibration on the value
    // axis (y-axis), and THEN! we also set the x-axis with a value. baseline
    // value == x axis position."* The walk's third click - `Cat 1` - is a point
    // ON the line the bars stand on, and the value axis says what value that
    // line has, so the origin is read off the calibration the session already
    // holds. Nothing is typed, so nothing can be mistyped.
    expect(BAR_AXES_CONFIG.options?.map((o) => o.key)).not.toContain('baselineValue');
    expect(BAR_AXES_CONFIG.checkValues!(barCal('0', '10'), {}, {})).toBeNull();
  });
});

/**
 * A calibrated Bar session whose CATEGORY AXIS - and so whose origin - sits at
 * `axisPy`, on the same value scale (py 500 -> 0, py 100 -> 10).
 *
 * ⚑ v2.5: a figure's origin is not typed, it is the line the bars stand on, so a
 * fixture that wants a non-zero origin draws the figure that has one.
 */
function calibratedBarWithAxisAt(axisPy: number): CalibrationSession<BarAxes> {
  const s = new CalibrationSession<BarAxes>(BAR_AXES_CONFIG);
  s.handleCalibrationClick(300, 500);
  s.confirmCalibrationValues(['0']);
  s.handleCalibrationClick(300, 100);
  s.confirmCalibrationValues(['10']);
  walkCategoryAxis(s, { from: { x: 100, y: axisPy }, to: { x: 500, y: axisPy } });
  expect(s.runCalibration()).toBe(true);
  return s;
}

/** A calibrated Bar session: P1=0 @ y=500, P2=10 @ y=100, so 40px == 1 unit. */
function calibratedBar(options: Record<string, string> = {}): CalibrationSession<BarAxes> {
  const s = new CalibrationSession<BarAxes>(BAR_AXES_CONFIG);
  // ⚑ Options are DECLARED before the walk, exactly as the card asks them: they
  // reach `buildAxes`, so setting one afterwards would not be the same session.
  for (const [key, value] of Object.entries(options)) s.setOption(key, value);
  s.handleCalibrationClick(300, 500);
  s.confirmCalibrationValues(['0']);
  s.handleCalibrationClick(300, 100);
  s.confirmCalibrationValues(['10']);
  walkCategoryAxis(s);
  expect(s.runCalibration()).toBe(true);
  return s;
}

/** The derived value of the tuple just captured by a drag from y0 to y1. */
function barValue(s: CalibrationSession<BarAxes>, x: number, y0: number, y1: number): number | null {
  s.addDataPoint(x, y0);
  s.addDataPoint(x, y1);
  const rows = s.getTupleRows();
  return rows[rows.length - 1]!.derived;
}

describe("a bar's value - the sign convention", () => {
  it('measures from the declared BASELINE to the far end, not between the corners', () => {
    // Default: baseline shared at 0. A bar drawn from the baseline up to 5
    // reads 5 whichever end was dragged first.
    const up = calibratedBar();
    expect(barValue(up, 150, 500, 300)).toBeCloseTo(5, 6);

    const down = calibratedBar();
    expect(barValue(down, 150, 300, 500)).toBeCloseTo(5, 6);
  });

  it('⚑ reads a bar BELOW the baseline as negative, from its VALUE not its pixel', () => {
    // The documented trap: a pixel-position rule ("smaller y is the far end")
    // is exactly backwards for a bar below baseline. pixelToData already
    // encodes orientation and log scale, so comparing VALUES needs no
    // reversal -- and that is what these two cases together pin.
    const s = new CalibrationSession<BarAxes>(BAR_AXES_CONFIG);
    s.handleCalibrationClick(300, 300); // 0 at the MIDDLE of the image
    s.confirmCalibrationValues(['0']);
    s.handleCalibrationClick(300, 100); // 10 above it
    s.confirmCalibrationValues(['10']);
    // ⚑ THE CATEGORY AXIS IS THE ORIGIN (v2.5), so the fixture has to place it
    // where this figure's bars stand - at py 300, the zero it just calibrated.
    // It used to take the helper's default (py 500) because the origin was a
    // typed number and where the axis ran did not affect the reading.
    walkCategoryAxis(s, { from: { x: 100, y: 300 }, to: { x: 500, y: 300 } });
    expect(s.runCalibration()).toBe(true);

    expect(barValue(s, 150, 300, 200)).toBeCloseTo(5, 6); // above the baseline
    expect(barValue(s, 200, 300, 400)).toBeCloseTo(-5, 6); // below it
  });

  it('measures from a NON-ZERO origin - a truncated axis, MEASURED not typed', () => {
    // ⚑⚑ THE ORIGIN IS WHERE THE CATEGORY AXIS WAS CLICKED (v2.5). This used to
    // type `baselineValue: 2`; now the fixture draws the figure it means - a
    // chart whose x-axis is at 2 rather than at 0, which is what a truncated
    // bar chart looks like. The value axis maps py 500 -> 0 and py 100 -> 10,
    // so py 420 IS the value 2.
    const s = calibratedBarWithAxisAt(420);
    // ⚑ Its top is at 5, so it reads 5 - the point's own value, whatever the
    // axis happens to start at. (It reported its LENGTH, 3, until v2.5.)
    expect(barValue(s, 150, 420, 300)).toBeCloseTo(5, 6);
  });

  it('⚑⚑ and a bar that does NOT start at that baseline is STILL measured from it', () => {
    // ⚑⚑ REWRITTEN THREE TIMES, AND THE HISTORY IS THE POINT.
    //   v2.3: the far end was reported relative to a DECLARED baseline whether
    //         or not the bar reached it - which made one column hold a minimum
    //         on some rows and a maximum on others.
    //   then: the near end had to SIT on the baseline or nothing was reported -
    //         correct about the ambiguity, and it made a steady hand a
    //         precondition for getting a number at all.
    //   v2.5: the origin is a property of the FIGURE, so the far end is measured
    //         from it, full stop, and the fact that this bar does not reach it
    //         is REPORTED beside the number instead of replacing it.
    //
    // ▶ The v2.3 ambiguity is dissolved rather than gated: what made a column
    // meaningless was mixing minima and maxima, and "the end farther from the
    // origin, minus the origin" is one rule that never flips.
    //
    // This bar runs 0..5 on a chart whose x-axis - and so whose origin - is at
    // 2. Its far end is at 5, so it reads 5.
    const s = calibratedBarWithAxisAt(420);
    expect(barValue(s, 150, 500, 300)).toBeCloseTo(5, 6);
    expect(
      s.getTupleRows()[0]!.interval,
      'a Bar has no interval to fall back on any more - that is a Span'
    ).toBeNull();
  });

  it('⚑⚑ and the answer never depends on the HAND - the same bar, dragged either way', () => {
    // ⚑ REWRITTEN THREE TIMES, and the invariant is what survives every rewrite.
    // Until 2026-08-03 this was named "takes its direction from the drag order"
    // and asserted -5 for the reversed drag: a defect asserted as its own
    // premise. Then an unsigned SPAN, which fixed the sign and answered the
    // wrong question. Then v2.3's interval, which left with floating in v2.5.
    // ▶ What has been true throughout: two people capturing the identical bar
    // must get the identical number, whichever corner their hand started at.
    const up = calibratedBar();
    const down = calibratedBar();
    expect(barValue(up, 150, 400, 200)).toBe(barValue(down, 150, 200, 400));
    // And it is the far corner's reading: 400 -> 2.5, 200 -> 7.5, origin 0.
    expect(barValue(up, 150, 400, 200)).toBeCloseTo(7.5, 6);
  });

  it('⚑ a STACKED segment reads as an unsigned SPAN, bypassing the baseline entirely', () => {
    // A stacked segment's near end is never the chart's baseline -- not even
    // the bottommost layer -- so its value is its own contribution, and a
    // contribution to a stack is never negative.
    // ⚑ Declared on the AXES since v2.3 (`Stacked bars`, beside `Horizontal
    // bars` on the calibration card), not as a per-series free-text tag.
    const s = calibratedStacked();
    expect(barValue(s, 150, 400, 200)).toBeCloseTo(5, 6);
    expect(barValue(s, 200, 200, 400)).toBeCloseTo(5, 6); // same span, drag reversed
  });

  it('has NO value for a half-dragged bar, rather than guessing one', () => {
    const s = calibratedBar();
    s.addDataPoint(150, 500); // one corner only
    expect(s.getTupleRows()[0]!.derived).toBeNull();
  });
});

describe("a histogram bin's value", () => {
  it('reads the bin HEIGHT, averaging the two top corners', () => {
    // ⚑ Histogram's derivedTupleValue is its OWN (10 unnoticed mutants): a
    // bin's two slots are its TOP corners, so the value is their averaged
    // height -- NOT the opposite-corner extent a bar uses. Feeding it true
    // opposite corners would average the top edge with the baseline and
    // silently halve every reading.
    const s = new CalibrationSession(HISTOGRAM_AXES_CONFIG);
    s.handleCalibrationClick(100, 500);
    s.confirmCalibrationValues(['0']);
    s.handleCalibrationClick(500, 500);
    s.confirmCalibrationValues(['10']);
    s.handleCalibrationClick(100, 500);
    s.confirmCalibrationValues(['0']);
    s.handleCalibrationClick(100, 100);
    s.confirmCalibrationValues(['10']);
    walkCategoryAxis(s);
    expect(s.runCalibration()).toBe(true);

    // Both corners at y=300 -> exactly halfway up a 0..10 scale.
    s.addDataPoint(150, 300);
    s.addDataPoint(250, 300);
    expect(s.getTupleRows()[0]!.derived).toBeCloseTo(5, 6);
  });

  it('averages two corners at DIFFERENT heights rather than taking either', () => {
    // The average is what halves a hand-click error; taking one corner would
    // pass a same-height fixture and fail here.
    const s = new CalibrationSession(HISTOGRAM_AXES_CONFIG);
    s.handleCalibrationClick(100, 500);
    s.confirmCalibrationValues(['0']);
    s.handleCalibrationClick(500, 500);
    s.confirmCalibrationValues(['10']);
    s.handleCalibrationClick(100, 500);
    s.confirmCalibrationValues(['0']);
    s.handleCalibrationClick(100, 100);
    s.confirmCalibrationValues(['10']);
    walkCategoryAxis(s);
    expect(s.runCalibration()).toBe(true);

    s.addDataPoint(150, 340); // value 4
    s.addDataPoint(250, 260); // value 6
    expect(s.getTupleRows()[0]!.derived).toBeCloseTo(5, 6);
  });

  it('has no height for a bin with only one corner placed', () => {
    const s = new CalibrationSession(HISTOGRAM_AXES_CONFIG);
    s.handleCalibrationClick(100, 500);
    s.confirmCalibrationValues(['0']);
    s.handleCalibrationClick(500, 500);
    s.confirmCalibrationValues(['10']);
    s.handleCalibrationClick(100, 500);
    s.confirmCalibrationValues(['0']);
    s.handleCalibrationClick(100, 100);
    s.confirmCalibrationValues(['10']);
    walkCategoryAxis(s);
    expect(s.runCalibration()).toBe(true);
    s.addDataPoint(150, 300);
    expect(s.getTupleRows()[0]!.derived).toBeNull();
  });
});

describe('a log-scale bar reads its value through the log axis', () => {
  it('spans a decade correctly rather than linearly', () => {
    const s = new CalibrationSession<BarAxes>(BAR_AXES_CONFIG);
    s.setOption('isLog', 'true');
    s.handleCalibrationClick(300, 500);
    s.confirmCalibrationValues(['1']);
    s.handleCalibrationClick(300, 100);
    s.confirmCalibrationValues(['1000']);
    walkCategoryAxis(s);
    expect(s.runCalibration()).toBe(true);

    // Halfway up three decades is 10^1.5, about 31.6 - and that is simply what
    // the top of the bar reads, because `pixelToData` has already done the log.
    // A linear read would give ~500, which is what this test exists to rule out.
    // ⚑ It expected 30.6 until v2.5, when the value stopped having the axis
    // origin subtracted from it: on a log scale that difference is neither the
    // value nor the length, and on any scale it is not what the point says.
    //
    // ⚑⚑ ASSERTED AT THE FIGURE'S OWN RESOLUTION, not to three decimals. The
    // value is rounded at the far end's own pixel, and on a LOG axis one pixel
    // high in a decade spans a great deal of data - so 31.6 is the honest
    // reading and 31.622776601683793 was never something these pixels could
    // support. The log-versus-linear distinction is 470 units wide and survives
    // any rounding.
    const v = barValue(s, 150, 500, 300)!;
    expect(v).toBeCloseTo(Math.pow(10, 1.5), 0);
    expect(v).toBeLessThan(100); // a linear read would be ~500
  });
});

describe('a count of bands is refused when the axis has fewer pixels than bands', () => {
  /** A bar calibration whose category axis runs 200 px, declaring `count` categories. */
  const withCount = (count: string): Calibration => {
    const cal = new Calibration(3);
    cal.addPoint(300, 500, '', '0', '');
    cal.addPoint(300, 100, '', '10', '');
    cal.addPoint(100, 520, '', '', '');
    cal.addPoint(300, 520, '', '', count);
    return cal;
  };

  for (const config of [BAR_AXES_CONFIG, STACKED_AXES_CONFIG, CATEGORICAL_LINE_CONFIG, BOX_PLOT_AXES_CONFIG]) {
    it(`${config.id}: names the pixels there are and the count that was typed`, () => {
      expect(config.checkValues!(withCount('10000000000'), {}, {})).toBe(
        'There are only 200 pixels between the first and last category, so there cannot be 10000000000 categories. Check the number.'
      );
      expect(config.checkValues!(withCount('202'), {}, {})).toMatch(/only 200 pixels/);
    });

    it(`${config.id}: accepts every count the pixels can hold`, () => {
      // Two centers 200 px apart have 200 bands of one pixel between them: 201 categories.
      for (const n of ['1', '7', '200', '201']) expect(config.checkValues!(withCount(n), {}, {})).toBeNull();
    });
  }

  it('is refused at the click, and correcting the number finishes the walk', () => {
    const s = new CalibrationSession<BarAxes>(BAR_AXES_CONFIG);
    s.handleCalibrationClick(300, 500);
    s.confirmCalibrationValues(['0']);
    s.handleCalibrationClick(300, 100);
    s.confirmCalibrationValues(['10']);
    s.handleCalibrationClick(100, 520);
    s.handleCalibrationClick(300, 520);
    expect(s.confirmCalibrationValues(['70000'])).toBe(false);
    expect(s.getCalibrationError()).toMatch(/cannot be 70000 categories/);
    expect(s.confirmCalibrationValues(['7'])).toBe(true);
    expect(s.runCalibration()).toBe(true);
    expect(s.getCategoryAxis().getCategoryCount()).toBe(7);
  });
});
