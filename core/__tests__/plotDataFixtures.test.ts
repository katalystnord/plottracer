import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { PlotData } from '../plotData.js';

/**
 * The v3 and v4 deserializers, against project files WebPlotDigitizer wrote.
 *
 * ⚑ WHY THIS FILE EXISTS. After covering PlotData's relationship layer, 287
 * mutants still survived - almost all of them inside the deserializers
 * themselves, which unit-constructed documents cannot reach. Those paths only
 * run against real files, and we hold four of them: projects written by
 * WebPlotDigitizer's own serializer (v3.12, v4.0 and v4.2), run on our own
 * sample figures and ground truth by tools/make-wpd-fixtures.mjs (see
 * engine/__tests__/fixtures/wpd/PROVENANCE.md).
 *
 * ⚑ every assertion runs TWICE - once on the document as deserialized, and once
 * on `deserialize(serialize(it))`. Reading a file correctly and being able to
 * SAVE what you read are different claims, and only the second one protects a
 * user who opens someone else's project and then presses Save.
 *
 * What we assert is deliberately more than an axes count: wpd3_xy carries four
 * datasets and a measurement, all of which must survive too.
 *
 * `engine/__tests__/wpdImport.test.ts` covers the IMPORT path - enumerating
 * figures, mapping them to our graph types, refusing what it cannot read. This
 * file covers the layer underneath: whether core/plotData.ts reads and rewrites
 * the bytes faithfully.
 */

const FIXTURES = path.join(
  path.dirname(fileURLToPath(import.meta.url)),
  '../../engine/__tests__/fixtures/wpd'
);

/**
 * Load a fixture and return it twice: as deserialized, and after a full
 * serialize/deserialize cycle. Both must satisfy every assertion.
 */
function bothWays(fixture: string): [PlotData, PlotData] {
  const raw = JSON.parse(readFileSync(path.join(FIXTURES, fixture), 'utf8'));

  const loaded = new PlotData();
  expect(loaded.deserialize(raw), `${fixture} should deserialize`).not.toBe(false);

  const roundTripped = new PlotData();
  const rewritten = JSON.parse(JSON.stringify(loaded.serialize()));
  expect(roundTripped.deserialize(rewritten), `${fixture} should survive a re-save`).not.toBe(false);

  return [loaded, roundTripped];
}

/** The six figures of wpd4.json and wpd4_2_with_masks.json, one per axes type, in order. */
const AXES_NAMES = ['Stress-strain', 'Tensile strength', 'Diffusion rate', 'Blend composition', 'Collection sites', 'Marker positions'];

/** Dataset names paired with their point counts, in document order. */
const shape = (pd: PlotData): [string, number][] =>
  pd.getDatasets().map((d) => [d.name, d.getCount()]);

describe('PlotData - pre-v4 projects (the legacy deserializer)', () => {
  it.each(bothWays('wpd3_xy.json').map((pd, i) => [i === 0 ? 'as read' : 're-saved', pd] as const))(
    'reads a v3 XY project with all four series (%s)',
    (_stage, pd) => {
      expect(pd.getAxesCount()).toBe(1);
      expect(pd.getAxesNames()).toEqual(['XY']);
      // An axes count alone would pass a deserializer that dropped a series.
      expect(shape(pd)).toEqual([
        ['Blend A', 9],
        ['Blend B', 9],
        ['Blend C', 9],
        ['Blend D', 9],
      ]);
      expect(pd.getMeasurementColl()).toHaveLength(1);
    }
  );

  it.each(bothWays('wpd3_bar.json').map((pd, i) => [i === 0 ? 'as read' : 're-saved', pd] as const))(
    'reads a v3 BAR project, whose axes type is chosen differently (%s)',
    (_stage, pd) => {
      // The pre-v4 path branches on `axesType`, so bar and xy exercise different
      // construction. Both matter: this is the format real old projects are in.
      expect(pd.getAxesCount()).toBe(1);
      expect(pd.getAxesNames()).toEqual(['Bar']);
      expect(shape(pd)).toEqual([['Default Dataset', 6]]);
    }
  );
});

describe('PlotData - a v4 project with all six axes types', () => {
  it.each(bothWays('wpd4.json').map((pd, i) => [i === 0 ? 'as read' : 're-saved', pd] as const))(
    'keeps every axes, dataset and binding (%s)',
    (_stage, pd) => {
      expect(pd.getAxesCount()).toBe(6);
      expect(pd.getAxesNames()).toEqual(AXES_NAMES);
      expect(shape(pd)).toEqual([
        ['stress', 61],
        ['tensile strength', 6],
        ['diffusion', 24],
        ['blends', 6],
        ['sites', 0], // a dataset with NO points is still a dataset
        ['markers', 26],
      ]);
      expect(pd.getMeasurementColl()).toHaveLength(2);
    }
  );

  it('binds each dataset to its OWN axes, not all of them to the first', () => {
    // Six datasets across six different axes types is the case that catches a
    // deserializer collapsing the object→axes map. Asserted on the re-saved
    // copy specifically: the map is rebuilt from indices on the way out and
    // back, which is where it would go wrong.
    const [, resaved] = bothWays('wpd4.json');
    const bound = resaved.getDatasets().map((ds) => resaved.getAxesForDataset(ds)?.name ?? null);
    expect(bound).toEqual(AXES_NAMES);
  });
});

describe('PlotData - v4.2, with masks and measurements', () => {
  it.each(
    bothWays('wpd4_2_with_masks.json').map((pd, i) => [i === 0 ? 'as read' : 're-saved', pd] as const)
  )('keeps the document (%s)', (_stage, pd) => {
    expect(pd.getAxesCount()).toBe(6);
    expect(shape(pd)).toEqual([
      // ⚑ The two detected datasets: 89 points from WPD's averaging window
      // along the masked curve (61 placed by hand in wpd4.json), 26 blobs from
      // its blob detector on the masked markers. Exact counts, because a
      // deserializer that dropped or duplicated points would still look
      // plausible.
      ['stress', 89],
      ['tensile strength', 6],
      ['diffusion', 24],
      ['blends', 6],
      ['sites', 0],
      ['markers', 26],
    ]);
    expect(pd.getMeasurementColl()).toHaveLength(3);
  });

  it.each(
    bothWays('wpd4_2_with_masks.json').map((pd, i) => [i === 0 ? 'as read' : 're-saved', pd] as const)
  )('keeps the auto-detection masks, on exactly the two datasets that have them (%s)', (_stage, pd) => {
    // The masks are what make this fixture worth having: they are the only
    // per-dataset side-channel in the format, and the only thing carried through
    // serialize by a separate map rather than alongside the dataset.
    //
    // ⚑ We store the mask RUN-LENGTH ENCODED - an array of [start, length]
    // pairs - where WebPlotDigitizer expands it into a Set of pixel indices. So
    // the two codebases hold the same mask in different shapes. The EXPANDED
    // counts (19640 and 16531) are what the current WebPlotDigitizer (v5.5.1)
    // reports for this very file through its own deserializer
    // (tools/make-wpd-fixtures.mjs prints them). Summing our runs and checking
    // against those numbers is therefore a cross-check against the other tool,
    // not merely a self-consistent snapshot: it would catch a decoder that
    // dropped or doubled a run while still producing a plausible-looking array.
    const masks = pd.getDatasets().map((ds) => {
      const detection = pd.getAutoDetectionDataForDataset(ds) as
        | { mask?: [number, number][] }
        | undefined;
      const runs = detection?.mask;
      if (!runs) return null;
      return { runs: runs.length, pixels: runs.reduce((sum, [, len]) => sum + len, 0) };
    });

    expect(masks).toEqual([
      { runs: 556, pixels: 19640 },
      null,
      null,
      null,
      null,
      { runs: 707, pixels: 16531 },
    ]);
  });

  it('keeps all three measurement kinds through a re-save', () => {
    const [loaded, resaved] = bothWays('wpd4_2_with_masks.json');
    const kinds = (pd: PlotData) =>
      pd
        .getMeasurementColl()
        .map((m) => m.constructor.name)
        .sort();
    expect(kinds(loaded)).toEqual(['AngleMeasurement', 'AreaMeasurement', 'DistanceMeasurement']);
    expect(kinds(resaved)).toEqual(kinds(loaded));
    // And each keeps its connection rather than arriving empty.
    for (const m of resaved.getMeasurementColl()) {
      expect((m as { connectionCount(): number }).connectionCount()).toBe(1);
    }
  });
});
