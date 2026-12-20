import { describe, it, expect } from 'vitest';
import {
  CalibrationSession,
  BAR_AXES_CONFIG,
  HISTOGRAM_AXES_CONFIG,
  PIE_AXES_CONFIG,
  type CalibratedAxes,
} from '../calibrationSession.js';
import { buildExportJson, buildExportSections, type ExportAssemblyInput } from '../exportAssembly.js';
import { walkCategoryAxis } from './helpers/categoryWalk.js';



/**
 * Export assembly for the two shapes that are NOT a flat series: `bins`
 * (Histogram) and `tuples` (Bar, Box Plot, Pie).
 *
 * ⚑ WHY THIS FILE EXISTS. `exportAssembly.ts` scored 61.21%, and every
 * existing test builds an XY session - so both v2.0 branches of the shape
 * switch were untested, in the file that decides what a v2.0 Bar export
 * actually contains.
 *
 * The switch itself has a documented history worth pinning: it used to read
 * `id === 'histogram'`, so ANY other tuple-shaped type fell through to the
 * flat per-point builder and exported a Pie's raw boundary clicks with no
 * hint they belonged to the same sector and no derived value at all. The fix
 * routes on `getExportShape()`. A test that only ever passes XY cannot tell
 * the fixed switch from the broken one.
 */

/** A calibrated Bar session: 0 at y=500, 10 at y=100, so 40px == 1 unit. */
function barSession(): CalibrationSession<CalibratedAxes> {
  const s = new CalibrationSession(BAR_AXES_CONFIG);
  s.handleCalibrationClick(300, 500);
  s.confirmCalibrationValues(['0']);
  s.handleCalibrationClick(300, 100);
  s.confirmCalibrationValues(['10']);
  walkCategoryAxis(s);
  expect(s.runCalibration()).toBe(true);
  return s as unknown as CalibrationSession<CalibratedAxes>;
}

/** A calibrated Histogram session: X 0..10 over px 100..500, Y 0..10 over 500..100. */
function histogramSession(): CalibrationSession<CalibratedAxes> {
  const s = new CalibrationSession(HISTOGRAM_AXES_CONFIG);
  for (const [px, py, v] of [
    [100, 500, '0'],
    [500, 500, '10'],
    [100, 500, '0'],
    [100, 100, '10'],
  ] as Array<[number, number, string]>) {
    s.handleCalibrationClick(px, py);
    s.confirmCalibrationValues([v]);
  }
  expect(s.runCalibration()).toBe(true);
  return s as unknown as CalibrationSession<CalibratedAxes>;
}

function inputFor(
  session: CalibrationSession<CalibratedAxes>,
  configId: string,
  overrides: Partial<ExportAssemblyInput> = {}
): ExportAssemblyInput {
  return {
    session,
    axes: session.getAxes()!,
    configId,
    scope: 'active',
    precision: 'auto',
    measures: [],
    ...overrides,
  };
}

/** Capture one bar as a drag-box at category x, from the baseline to `py`. */
function captureBar(s: CalibrationSession<CalibratedAxes>, x: number, py: number, name?: string): void {
  s.addDataPoint(x, 500);
  s.addDataPoint(x, py);
  if (name !== undefined) s.setTupleLabel(s.getDataset().getTupleCount() - 1, name);
}

describe('a Bar export takes the TUPLE shape, not the flat one', () => {
  it('⚑ writes one row per bar with its derived VALUE, not two loose clicks', () => {
    // The defect this branch exists to prevent: routed flat, a bar's two
    // corners export as unrelated points with no value anywhere.
    const s = barSession();
    captureBar(s, 150, 300, 'Flax'); // 5
    captureBar(s, 250, 100, 'Hemp'); // 10

    const sections = (buildExportSections(inputFor(s, 'bar')));
    expect(sections).toHaveLength(1);
    const table = sections[0]!;
    // A category column, the slot columns, and the derived value.
    expect(table.header).toContain('Value');
    expect(table.rows).toHaveLength(2);
    expect(table.rows[0]![table.header.indexOf('category')]).toBe('Flax');
    expect(Number(table.rows[0]![table.header.indexOf('Value')])).toBeCloseTo(5, 6);
    expect(Number(table.rows[1]![table.header.indexOf('Value')])).toBeCloseTo(10, 6);
  });

  it('⚑ names the derived column from the TYPE, so Bar says "Value"', () => {
    // The label comes from the config's own derivedTupleValue, not a constant
    // here - Histogram says "Height", Pie says "Value".
    const s = barSession();
    captureBar(s, 150, 300, 'Flax');
    expect(buildExportSections(inputFor(s, 'bar'))[0]!.header).toContain('Value');
  });

  it('carries the same numbers into JSON, keyed by category', () => {
    const s = barSession();
    captureBar(s, 150, 300, 'Flax');
    captureBar(s, 250, 100, 'Hemp');

    const doc = JSON.parse(buildExportJson(inputFor(s, 'bar')));
    expect(doc.series).toHaveLength(1);
    expect(doc.series[0].tuples).toHaveLength(2);
    expect(doc.series[0].tuples[0].category).toBe('Flax');
    expect(doc.series[0].tuples[0].Value).toBeCloseTo(5, 6);
  });

  it('leaves a half-captured bar’s value blank rather than guessing it', () => {
    const s = barSession();
    captureBar(s, 150, 300, 'Flax');
    s.addDataPoint(250, 500); // one corner only
    const table = buildExportSections(inputFor(s, 'bar'))[0]!;
    expect(table.rows).toHaveLength(2);
    expect(table.rows[1]![table.header.indexOf('Value')]).toBe('');
  });

  it('⚑ takes the series name from the ACTIVE dataset, whatever it was renamed to', () => {
    // The v2.0 audit replaced a hardcoded 'Series 1' fallback here with '' -
    // the same invented-name defect as Bar0/Slice0. The constant is gone, so
    // renaming the series must change the export; a surviving constant would
    // keep saying "Series 1".
    const s = barSession();
    captureBar(s, 150, 300, 'Flax');
    s.renameDataset(0, 'Flax batch B');
    expect(JSON.parse(buildExportJson(inputFor(s, 'bar'))).series[0].name).toBe('Flax batch B');
  });

  it('follows the ACTIVE series when there is more than one', () => {
    // A tuple export only ever emits the active series, so which one that is
    // has to be read rather than assumed to be index 0.
    const s = barSession();
    captureBar(s, 150, 300, 'Flax');
    s.addDataset('Second');
    captureBar(s, 250, 200, 'Hemp');
    expect(JSON.parse(buildExportJson(inputFor(s, 'bar'))).series[0].name).toBe('Second');
  });
});

describe('a Histogram export takes the BIN shape', () => {
  function twoBins(s: CalibrationSession<CalibratedAxes>): void {
    // Both corners of a bin are its TOP edge, so the height is one reading.
    s.addDataPoint(150, 300); // value 5
    s.addDataPoint(250, 300);
    s.addDataPoint(300, 200); // value 7.5
    s.addDataPoint(400, 200);
  }

  it('⚑ writes bin start / bin end / value, not a flat point list', () => {
    const s = histogramSession();
    twoBins(s);
    const sections = (buildExportSections(inputFor(s, 'histogram')));
    expect(sections).toHaveLength(1);
    expect(sections[0]!.header.slice(0, 3)).toEqual(['bin start', 'bin end', 'value']);
    expect(sections[0]!.rows).toHaveLength(2);
    expect(Number(sections[0]!.rows[0]![2])).toBeCloseTo(5, 6);
    expect(Number(sections[0]!.rows[1]![2])).toBeCloseTo(7.5, 6);
  });

  it('emits the same bins in JSON under a `bins` key', () => {
    const s = histogramSession();
    twoBins(s);
    const doc = JSON.parse(buildExportJson(inputFor(s, 'histogram')));
    expect(doc.series[0].bins).toHaveLength(2);
    expect(doc.series[0].bins[0].value).toBeCloseTo(5, 6);
    expect(doc.series[0].bins[0]).not.toHaveProperty('valueErr');
  });

  it('skips a half-placed bin in both formats, rather than exporting half of one', () => {
    const s = histogramSession();
    twoBins(s);
    s.addDataPoint(450, 250); // one corner only
    expect(buildExportSections(inputFor(s, 'histogram'))[0]!.rows).toHaveLength(2);
    expect(JSON.parse(buildExportJson(inputFor(s, 'histogram'))).series[0].bins).toHaveLength(2);
  });
});

describe('a Pie export takes the tuple shape with its OWN derived label', () => {
  it('routes through the tuple builder rather than the flat one', () => {
    // Pie is the type the `id === 'histogram'` bug actually broke: routed
    // flat, its two boundary angles exported as unrelated points.
    const s = new CalibrationSession(PIE_AXES_CONFIG) as unknown as CalibrationSession<CalibratedAxes>;
    expect(s.getExportShape()).toBe('tuples');
    expect(s.getConfig().derivedTupleValue?.label).toBeTruthy();
  });
});

describe('the shape switch is driven by the SESSION, not by configId', () => {
  it('a Bar session reports the tuple shape and a Histogram the bin shape', () => {
    // configId is a separate argument (it gates geometry). If the switch read
    // it instead of getExportShape(), passing the wrong one would change the
    // export - these assert it does not.
    expect(barSession().getExportShape()).toBe('tuples');
    expect(histogramSession().getExportShape()).toBe('bins');
  });

  it('⚑ exports a Bar as tuples even when configId says otherwise', () => {
    const s = barSession();
    captureBar(s, 150, 300, 'Flax');
    const asXy = buildExportSections(inputFor(s, 'xy'));
    expect(asXy[0]!.header).toContain('Value');
    expect(asXy[0]!.rows[0]![asXy[0]!.header.indexOf('category')]).toBe('Flax');
  });
});

describe('measurements ride alongside every shape', () => {
  const measures = [{ tool: 'Distance', value: 3.5, unit: 'mm' }];

  it('appends a Measurements block to a bin export', () => {
    const s = histogramSession();
    s.addDataPoint(150, 300);
    s.addDataPoint(250, 300);
    const sections = (buildExportSections(inputFor(s, 'histogram', { measures })));
    expect(sections.map((x) => x.title)).toContain('Measurements');
  });

  it('appends it to a tuple export too, and to its JSON', () => {
    const s = barSession();
    captureBar(s, 150, 300, 'Flax');
    expect(buildExportSections(inputFor(s, 'bar', { measures })).map((x) => x.title)).toContain(
      'Measurements'
    );
    const doc = JSON.parse(buildExportJson(inputFor(s, 'bar', { measures })));
    expect(doc.measurements).toEqual([{ tool: 'Distance', value: 3.5, unit: 'mm' }]);
  });

  it('adds nothing when nothing was measured', () => {
    const s = barSession();
    captureBar(s, 150, 300, 'Flax');
    expect(buildExportSections(inputFor(s, 'bar')).map((x) => x.title)).not.toContain('Measurements');
    expect(JSON.parse(buildExportJson(inputFor(s, 'bar')))).not.toHaveProperty('measurements');
  });
});

describe('precision reaches the tuple and bin builders', () => {
  it('⚑ "full" and "auto" differ for a histogram, so the rounder is really wired', () => {
    // A rounder that never reached these branches would make the two
    // identical, and every existing precision test uses an XY session.
    const s = histogramSession();
    s.addDataPoint(137, 293);
    s.addDataPoint(241, 293);
    const auto = buildExportSections(inputFor(s, 'histogram', { precision: 'auto' }))[0]!;
    const full = buildExportSections(inputFor(s, 'histogram', { precision: 'full' }))[0]!;
    expect(JSON.stringify(full.rows)).not.toBe(JSON.stringify(auto.rows));
  });
});

/**
 * ⚑⚑ A MULTI-SERIES BAR CHART EXPORTS EVERY SERIES - round-2 audit.
 *
 * `getTupleRows()` read the ACTIVE dataset only, and both the tuple section
 * builder and the tuple JSON builder were fed it directly - so a grouped or
 * stacked Bar chart, v2.0's headline, exported ONE series to all nine formats
 * while the shared table on screen showed them all. The Active/All toggle was
 * hidden for tuple shapes, so nothing on screen offered a way to get the rest.
 *
 * `AxesTypeConfig.exportShape`'s own doc records this exact behaviour as the
 * v1.4 spider export DEFECT; v2.0 moved Bar into the same branch.
 */
describe('a grouped Bar chart exports all of its series', () => {
  function twoSeriesBar(): CalibrationSession<CalibratedAxes> {
    const s = barSession();
    captureBar(s, 150, 300, 'Flax'); // series 1: 5
    s.addDataset('Series 2');
    captureBar(s, 160, 100, 'Flax'); // series 2: 10
    return s;
  }

  it('⚑ writes one titled block per series in the section export', () => {
    const sections = (buildExportSections(inputFor(twoSeriesBar(), 'bar', { scope: 'all' })));
    expect(sections).toHaveLength(2);
    expect(sections.map((x) => x.title)).toEqual(['Series 1', 'Series 2']);
    const values = sections.map((x) => Number(x.rows[0]![x.header.indexOf('Value')]));
    expect(values[0]).toBeCloseTo(5, 6);
    expect(values[1]).toBeCloseTo(10, 6);
  });

  it('⚑ writes one JSON series entry per series, each with its own name', () => {
    const doc = JSON.parse(buildExportJson(inputFor(twoSeriesBar(), 'bar', { scope: 'all' })));
    expect(doc.series).toHaveLength(2);
    expect(doc.series.map((x: { name: string }) => x.name)).toEqual(['Series 1', 'Series 2']);
    expect(doc.series[0].tuples[0].Value).toBeCloseTo(5, 6);
    expect(doc.series[1].tuples[0].Value).toBeCloseTo(10, 6);
  });

  it('scope "active" still exports only the active series, untitled', () => {
    // The old behaviour is still available and still the default for a
    // single-series figure - this is a widening, not a change of meaning.
    const sections = (buildExportSections(inputFor(twoSeriesBar(), 'bar', { scope: 'active' })));
    expect(sections).toHaveLength(1);
    expect(sections[0]!.title).toBeUndefined();
    expect(Number(sections[0]!.rows[0]![sections[0]!.header.indexOf('Value')])).toBeCloseTo(10, 6);
  });

  it('a single-series figure is byte-identical to before - no title appears', () => {
    const s = barSession();
    captureBar(s, 150, 300, 'Flax');
    const sections = (buildExportSections(inputFor(s, 'bar', { scope: 'all' })));
    expect(sections).toHaveLength(1);
    expect(sections[0]!.title).toBeUndefined();
  });
});

/**
 * ⚑⚑ A DOCUMENT WHOSE SERIES DO NOT ALL HAVE THE SAME SHAPE.
 *
 * The rows a tuple export writes are asked for PER SERIES; the names beside
 * them were asked for ONCE, from whichever series happened to be selected. On a
 * file holding a box plot and a plain bar that put the numbers and the words in
 * different series, and the JSON branch did not merely mislabel: a five-slot
 * reading arrived under a one-column name list and FOUR OF THE FIVE MEASURED
 * VALUES WERE DROPPED FROM THE FILE, with the fifth replaced by a derived
 * number nobody measured. Which of the two series lost its data depended on
 * what was selected when Export was pressed.
 *
 * ⚠️ The sections path immediately below the JSON branch already asks per
 * series, under a comment recording this exact defect being fixed THERE. The
 * JSON sibling kept the hoist, under a comment asserting the hoist was safe.
 * One bug, two siblings, fixed in one of them - which is why the case is
 * asserted for BOTH formats here rather than only the one that was broken.
 *
 * Reachable through the load door: a reshaped series is a legitimate record
 * (`boxPlotSlotNotice` says so deliberately), so a saved file carries it back.
 */
describe('a file whose series have DIFFERENT shapes', () => {
  /** A Bar-axes session holding a five-slot series and a plain one-slot bar. */
  function mixedSession(): CalibrationSession<CalibratedAxes> {
    const s = barSession();
    // Series 1 reshaped to a box plot's five named values, measured 1/3/5/7/9.
    s.getDataset().setSlotNames(['Whisker Lo', 'Q1', 'Median', 'Q3', 'Whisker Hi']);
    for (const v of [1, 3, 5, 7, 9]) s.addDataPoint(150, 500 - v * 40);
    s.setTupleLabel(0, 'Spread');
    // Series 2 keeps the bar shape, one bar worth 5.
    s.addDataset('Bars');
    captureBar(s, 250, 300, 'Plain');
    return s;
  }

  it('⚑⚑ keeps every measured value when the ACTIVE series has fewer slots (JSON)', () => {
    const s = mixedSession();
    // Select the ONE-SLOT bar series (index 1), then export everything. That is
    // the half that lost data: the five-slot series read through one name.
    s.setActiveDataset(1);
    const doc = JSON.parse(buildExportJson(inputFor(s, 'bar', { scope: 'all' })));
    const spread = doc.series.find((x: { name: string }) => x.name === 'Series 1');
    expect(spread, 'the reshaped series is in the file').toBeTruthy();
    // The five it measured, under its OWN names - not one column named by a
    // neighbour that happens to be selected.
    const tuple = spread.tuples[0];
    for (const [name, value] of [['Whisker Lo', 1], ['Q1', 3], ['Median', 5], ['Q3', 7], ['Whisker Hi', 9]] as const) {
      expect(Number(tuple[name]), `${name} survives the export`).toBeCloseTo(value, 6);
    }
  });

  it('⚑ and the sections path answers identically, so the two formats cannot drift', () => {
    const s = mixedSession();
    s.setActiveDataset(1);
    const sections = buildExportSections(inputFor(s, 'bar', { scope: 'all' }));
    const spread = sections.find((x) => x.title === 'Series 1');
    expect(spread, 'the reshaped series has its own block').toBeTruthy();
    for (const name of ['Whisker Lo', 'Q1', 'Median', 'Q3', 'Whisker Hi']) {
      expect(spread!.header, `${name} is a column`).toContain(name);
    }
  });
});
