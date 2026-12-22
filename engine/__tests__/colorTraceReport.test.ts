import { describe, it, expect, vi } from 'vitest';
import {
  colorTraceRefusal,
  formatCount,
  overBroadNote,
  spiderTraceReport,
  barTraceReport,
  blobTraceReport,
  curveTraceReport,
  type ReportedReading,
  type RefusalInput, swatchHoldBackOffer } from '../colorTraceReport.js';

const reading = (
  index: number,
  name: string,
  hasPoint: boolean,
  reason: ReportedReading['reason']
): ReportedReading => ({ index, name, point: hasPoint ? { x: 1, y: 1 } : null, reason });

const refusal = (over: Partial<RefusalInput> = {}) =>
  colorTraceRefusal({ isCalibrated: true, autoExtractKind: 'curve', hasSlots: false, hasImage: true, ...over });

const spider = (readings: ReportedReading[], placed: number, matched = 1000) =>
  spiderTraceReport({ readings, placed, matched, width: 1000, height: 1000 });

describe('what the trace refuses, and in what order', () => {
  it('asks for a calibration first - traced points need a coordinate system', () => {
    expect(refusal({ isCalibrated: false })).toBe('Calibrate the axes first - traced points need a coordinate system.');
  });

  it('outranks the other refusals with the calibration one', () => {
    // Nothing else is worth saying to someone who has not calibrated yet.
    expect(refusal({ isCalibrated: false, hasImage: false, autoExtractKind: 'none' })).toContain('Calibrate the axes first');
  });

  it('refuses a type that declares no auto-extract at all', () => {
    expect(refusal({ autoExtractKind: 'none' })).toBe(
      'Auto-extract adds ordinary points; it does not apply to a Box Plot / Error Bar series.'
    );
  });

  it('⚑ refuses a SLOTTED series on a curve type - the check is the series, not the graph type', () => {
    // Box Plot is reachable as a toggle on a Bar session, so a bar-shaped type
    // can be carrying a slotted series that must not receive ordinary points.
    expect(refusal({ hasSlots: true, autoExtractKind: 'curve' })).toContain('does not apply to a Box Plot');
    expect(refusal({ hasSlots: true, autoExtractKind: undefined })).toContain('does not apply to a Box Plot');
  });

  it('lets the two slot-aware kinds through even with slots', () => {
    // Spider fills one slot per ray; Bar files a box per shape. Both know what
    // a slotted series is, so neither is the case this guard exists for.
    expect(refusal({ hasSlots: true, autoExtractKind: 'along-axes' })).toBeNull();
    expect(refusal({ hasSlots: true, autoExtractKind: 'bounding-box' })).toBeNull();
  });

  it('reports a missing image last, and lets a ready trace through', () => {
    expect(refusal({ hasImage: false })).toBe('No image loaded.');
    expect(refusal()).toBeNull();
  });
});

describe('the over-broad warning', () => {
  it('fires only ABOVE a quarter of the image', () => {
    expect(overBroadNote(250_000, 1000, 1000).warn).toBe('');
    expect(overBroadNote(250_001, 1000, 1000).warn).not.toBe('');
  });

  it('names the likely cause and both remedies', () => {
    const { warn } = overBroadNote(900_000, 1000, 1000);
    expect(warn).toContain('grabbed the grid/axes');
    expect(warn).toContain('lower the tolerance');
    expect(warn).toContain('Grid Removal');
  });

  it('reports the percentage of the whole image, not of the matched region', () => {
    expect(overBroadNote(100, 100, 10).pct).toBeCloseTo(10);
  });
});

describe('the spider report - the refusals ARE the worklist', () => {
  it('leads with how many of how many, agreeing with itself on plurals', () => {
    expect(spider([reading(0, 'A', true, null)], 1)).toContain('Read 1 of 1 axis.');
    expect(spider([reading(0, 'A', true, null), reading(1, 'B', true, null)], 2)).toContain('Read 2 of 2 axes.');
  });

  it('⚑ names an AMBIGUOUS ray and tells the user to place it', () => {
    // Declining rather than picking one is the whole design; a bare count would
    // leave the reader hunting the table for which rows are still empty.
    const out = spider([reading(0, 'Speed', false, 'ambiguous'), reading(1, 'Power', true, null)], 1);
    expect(out).toContain('Speed: the colour crosses that ray more than once');
    expect(out).toContain('place it yourself');
    expect(out).not.toContain('Power:');
  });

  it('⚑ distinguishes CLIPPED from nothing-found, and says what to check', () => {
    // Clipped means the colour was still there when the search stopped - the
    // crossing is past the axis's labelled range, usually because the known
    // point was calibrated on an inner ring. Reporting it as "nothing found"
    // would send the user looking for missing ink that is plainly there.
    const clipped = spider([reading(0, 'Speed', false, 'clipped')], 0);
    expect(clipped).toContain('the colour runs past the end of that axis');
    expect(clipped).toContain("check the axis's known point");
    expect(clipped).not.toContain('Nothing of that colour crosses');

    const none = spider([reading(0, 'Speed', false, 'none-found')], 0);
    expect(none).toBe(
      'Read 0 of 1 axis. Nothing of that colour crosses Speed. 1,000 matching pixels (0.1% of the image).'
    );
  });

  it('falls back to the axis POSITION when the figure never named it', () => {
    expect(spider([reading(0, '', false, 'none-found'), reading(4, '', false, 'none-found')], 0)).toContain(
      'crosses Axis 1, Axis 5'
    );
  });

  it('pluralises each clause independently - both clauses, both ways', () => {
    // ⚑ Ambiguous and clipped each carry their OWN "place it/them yourself",
    // so testing one plural proves nothing about the other.
    expect(spider([reading(0, 'A', false, 'ambiguous'), reading(1, 'B', false, 'ambiguous')], 0)).toContain(
      'place them yourself'
    );
    expect(spider([reading(0, 'A', false, 'ambiguous')], 0)).toContain('place it yourself');
    expect(spider([reading(0, 'A', false, 'clipped'), reading(1, 'B', false, 'clipped')], 0)).toContain(
      'place them yourself'
    );
    expect(spider([reading(0, 'A', false, 'clipped')], 0)).toContain('place it yourself');
  });

  it('⚑ reports rays that were OFFERED but not taken - a filled axis is left alone', () => {
    // `placed` comes from the session, which refuses to overwrite an axis that
    // already has a point. Silently offering 3 and placing 1 would read as a
    // failed trace.
    const readings = [reading(0, 'A', true, null), reading(1, 'B', true, null), reading(2, 'C', true, null)];
    expect(spider(readings, 1)).toContain('2 axes already had a point and were left alone.');
    expect(spider(readings, 2)).toContain('1 axis already had a point and was left alone.');
    expect(spider(readings, 3)).not.toContain('left alone');
  });

  it('says nothing about clauses that do not apply', () => {
    const clean = spider([reading(0, 'A', true, null)], 1);
    expect(clean).not.toContain('yourself');
    expect(clean).not.toContain('Nothing of that colour');
    expect(clean).not.toContain('left alone');
  });

  it('carries the match count and the warning on the end', () => {
    expect(spider([reading(0, 'A', true, null)], 1, 900_000)).toContain('90.0% of the image');
    expect(spider([reading(0, 'A', true, null)], 1, 900_000)).toContain('grabbed the grid/axes');
  });

  it('builds one sentence per applicable clause, in a fixed order', () => {
    const mixed = [
      reading(0, 'A', false, 'ambiguous'),
      reading(1, 'B', false, 'none-found'),
      reading(2, 'C', false, 'clipped'),
      reading(3, 'D', true, null),
    ];
    const out = spider(mixed, 0);
    const order = ['Read 0 of 4 axes.', 'A: the colour crosses', 'Nothing of that colour crosses B.', 'C: the colour runs past', 'already had a point'];
    let cursor = -1;
    for (const fragment of order) {
      const at = out.indexOf(fragment);
      expect(at, fragment).toBeGreaterThan(cursor);
      cursor = at;
    }
  });
});

describe('the bounding-box, blob and curve reports', () => {
  it('names whichever shape the active type actually captures', () => {
    expect(barTraceReport(3, 'bar', 100, 1000, 1000)).toContain('Placed 3 bars (one box per detected bar)');
    expect(barTraceReport(1, 'bin', 100, 1000, 1000)).toContain('Placed 1 bin (one box per detected bin)');
  });

  it('pluralises on the count, including zero', () => {
    expect(barTraceReport(0, 'bar', 100, 1000, 1000)).toContain('Placed 0 bars');
    expect(blobTraceReport(1, 100, 1000, 1000)).toContain('Placed 1 point (one per marker)');
    expect(blobTraceReport(2, 100, 1000, 1000)).toContain('Placed 2 points (one per marker)');
  });

  it('says how many points a curve trace produced', () => {
    expect(curveTraceReport(412, 100, 1000, 1000)).toContain('Traced 412 points');
  });

  it('every report carries the same match tail, warning included', () => {
    for (const out of [
      barTraceReport(1, 'bar', 900_000, 1000, 1000),
      blobTraceReport(1, 900_000, 1000, 1000),
      curveTraceReport(1, 900_000, 1000, 1000),
      spider([reading(0, 'A', true, null)], 1, 900_000),
    ]) {
      expect(out).toContain('matching pixels (90.0% of the image).');
      expect(out).toContain('lower the tolerance');
    }
  });
});

describe('the held-back swatch offer', () => {
  it('says nothing when nothing was held back', () => {
    expect(swatchHoldBackOffer(0)).toBeNull();
    expect(swatchHoldBackOffer(-1)).toBeNull();
  });

  it('⚑ names what was MEASURED and never calls the shape a swatch', () => {
    // Whether it IS a legend swatch is a reading of the figure that only the
    // person looking at it can take. The sentence reports the two measurements
    // that put it in question and says what that usually means.
    const one = swatchHoldBackOffer(1)!;
    expect(one.sentence).toContain('One shape was held back');
    expect(one.sentence).toContain('does not reach the baseline');
    expect(one.sentence).toContain('much smaller than the bars that do');
    expect(one.sentence).toContain('what a legend swatch looks like');
    expect(one.sentence).not.toMatch(/is a legend swatch/);
  });

  it('counts, and agrees with itself about the plural', () => {
    const many = swatchHoldBackOffer(3)!;
    expect(many.sentence).toContain('3 shapes were held back');
    expect(many.sentence).toContain('they do not reach');
    expect(many.sentence).toContain('legend swatches look like');
  });

  it('⚠️ does NOT restate the count of bars placed - the trace line already does', () => {
    // Two sentences reporting one arithmetic is the heatmap card's "says one
    // thing three times" defect arriving through a new door.
    expect(swatchHoldBackOffer(2)!.sentence).not.toMatch(/placed/i);
    expect(swatchHoldBackOffer(2)!.sentence).not.toMatch(/\bbars?\b(?!\s+that\s+do)/i);
  });

  it('⚑⚑ the button and the sentence agree about the NUMBER', () => {
    // Caught by reading a screenshot cold: "One shape was held back" beside a
    // button saying "Add them anyway".
    expect(swatchHoldBackOffer(1)!.action).toBe('Add it anyway');
    expect(swatchHoldBackOffer(4)!.action).toBe('Add them anyway');
  });
});

/**
 * v2.9.1: a count reads the same on every computer. `toLocaleString()` followed the system's locale, so a Swedish
 * system printed "1 234 567 matching pixels" inside the app's English text (found by the Rust port, 2026-12-22).
 * The test makes an unspecified locale Swedish, so it fails under any LANG while the count still asks for one.
 */
describe('a count in the app text does not follow the system locale', () => {
  it('prints 1,234,567 on a Swedish system too', () => {
    const original = Number.prototype.toLocaleString;
    const spy = vi.spyOn(Number.prototype, 'toLocaleString').mockImplementation(function (this: number, locales?: Intl.LocalesArgument, options?: Intl.NumberFormatOptions) {
      return original.call(this, locales ?? 'sv-SE', options);
    });
    try {
      expect(formatCount(1234567)).toBe('1,234,567');
      expect(blobTraceReport(3, 1234567, 2000, 2000)).toContain('1,234,567 matching pixels');
    } finally {
      spy.mockRestore();
    }
  });
});
