import { describe, it, expect } from 'vitest';
import fs from 'node:fs';
import path from 'node:path';
import { listWpdFigures, importWpdFigure } from '../wpdImport.js';

/**
 * ⚑⚑ WEBPLOTDIGITIZER 5.5 SAVES AXES TYPES WE DO NOT READ, without bumping its format version (still [4, 2]):
 * RadarAxes (upstream #412, 2026-12-16), and XY axes carrying `breaks` (#413). A file holding them must list every
 * figure it holds, each under its own type, and refuse only what cannot be read faithfully.
 *
 * Before: `PlotData.deserialize` drops an axes type it does not know, and the lister then looked up each loaded
 * axes's type in the file BY ITS POSITION among the loaded ones. With [RadarAxes, XYAxes] the XY figure was listed
 * under the radar's type and refused, and the radar disappeared. An XY figure with breaks opened as plain XY, so
 * every point past a break read on the wrong scale with nothing on screen to say so.
 */
const REPO = path.resolve(__dirname, '../..');
const wpd4 = (): { axesColl: Record<string, unknown>[]; datasetColl: Record<string, unknown>[] } =>
  JSON.parse(fs.readFileSync(path.join(REPO, 'engine/__tests__/fixtures/wpd/wpd4.json'), 'utf8'));

const radar = {
  name: 'Radar',
  type: 'RadarAxes',
  spokes: 5,
  calibrationPoints: [
    { px: 300, py: 300, dx: '0', dy: '0', dz: null },
    { px: 300, py: 100, dx: '10', dy: '10', dz: null },
  ],
};

function ok<T>(r: T | { error: string }): T {
  if (r !== null && typeof r === 'object' && 'error' in r) throw new Error((r as { error: string }).error);
  return r as T;
}

describe('a WebPlotDigitizer project holding a radar figure', () => {
  const file = () => {
    const d = wpd4();
    d.axesColl.unshift(radar);
    return d;
  };

  it('lists the radar figure, under its own name and type, as not supported yet', () => {
    const { figures } = ok(listWpdFigures(file()));
    expect(figures[0]).toMatchObject({ name: 'Radar', axesType: 'RadarAxes', configId: null });
    expect(figures[0]!.unsupportedReason).toMatch(/RadarAxes isn't supported yet/);
  });

  it('lists every other figure under its own type, as before', () => {
    const { figures } = ok(listWpdFigures(file()));
    expect(figures.map((f) => [f.name, f.axesType])).toEqual([
      ['Radar', 'RadarAxes'],
      ['Stress-strain', 'XYAxes'],
      ['Tensile strength', 'BarAxes'],
      ['Diffusion rate', 'PolarAxes'],
      ['Blend composition', 'TernaryAxes'],
      ['Collection sites', 'MapAxes'],
      ['Marker positions', 'ImageAxes'],
    ]);
  });

  it('opens the XY figure after it, with its own datasets', () => {
    const { plotData, figures } = ok(listWpdFigures(file()));
    const xy = figures.find((f) => f.axesType === 'XYAxes')!;
    expect(xy.datasetNames).toEqual(['stress']);
    const opened = ok(importWpdFigure(plotData, figures, xy.index));
    expect(opened.configId).toBe('xy');
    expect(opened.datasets.map((d) => d.name)).toEqual(['stress']);
  });

  it('refuses the radar figure by name when asked to open it', () => {
    const { plotData, figures } = ok(listWpdFigures(file()));
    const r = importWpdFigure(plotData, figures, figures[0]!.index);
    expect('error' in r && r.error).toMatch(/Can't open "Radar"/);
  });
});

describe('a WebPlotDigitizer XY figure with axis breaks', () => {
  const withBreaks = (breaks: unknown) => {
    const d = wpd4();
    d.axesColl[0]!.breaks = breaks;
    return d;
  };

  it('is listed as not supported yet, rather than opened on one scale', () => {
    const { figures } = ok(listWpdFigures(withBreaks({ x: [{ px1: 300, px2: 320 }], y: [] })));
    expect(figures[0]).toMatchObject({ name: 'Stress-strain', axesType: 'XYAxes', configId: null });
    expect(figures[0]!.unsupportedReason).toMatch(/axis breaks/i);
  });

  it('an empty list of breaks opens as plain XY, as WebPlotDigitizer itself reads it', () => {
    const { figures } = ok(listWpdFigures(withBreaks({ x: [], y: [] })));
    expect(figures[0]!.configId).toBe('xy');
  });
});

/**
 * ⚑⚑ AN IMAGE EDITED IN WEBPLOTDIGITIZER 5.5 (upstream imageEditing.js, `misc.imageEdits[file][page].ops`: crop,
 * rotate, flip, perspective, resample) moves every point and calibration click into the EDITED image's coordinates,
 * while the project keeps the ORIGINAL image (#459). Opened over the original, the calibration would sit off the
 * picture, so such a figure is refused by name until the edits are replayed. Edits that only change pixels
 * (`adjust`, `grid`) move nothing and open.
 */
describe('a WebPlotDigitizer figure whose image was cropped or rotated there', () => {
  const withEdits = (edits: unknown) => {
    const d = wpd4() as ReturnType<typeof wpd4> & { misc?: unknown };
    d.misc = { imageEdits: edits };
    return d;
  };

  it('is listed as not supported yet, rather than opened off its picture', () => {
    const { figures } = ok(listWpdFigures(withEdits({ 0: { 1: { ops: [{ type: 'crop', x: 10, y: 10, w: 400, h: 300 }], grid: null, adjust: null } } })));
    expect(figures.every((f) => f.configId === null)).toBe(true);
    expect(figures[0]!.unsupportedReason).toMatch(/cropped, rotated or otherwise reshaped in WebPlotDigitizer/);
  });

  it('opens when the edits only changed its pixels (brightness, grid removal)', () => {
    const { figures } = ok(listWpdFigures(withEdits({ 0: { 1: { ops: [], grid: { lines: [] }, adjust: { brightness: 0.2 } } } })));
    expect(figures[0]!.configId).toBe('xy');
  });

  it('opens when the edits belong to another image of the project', () => {
    const { figures } = ok(listWpdFigures(withEdits({ 3: { 1: { ops: [{ type: 'rotate', angle: 90 }], grid: null, adjust: null } } })));
    expect(figures[0]!.configId).toBe('xy');
  });
});

/**
 * ⚑ WPD 5.5's PieAxes (upstream #406) shares our class's NAME and nothing else: two clicks (center, start) with
 * `isClockwise`, `ratio`, `tilt`, `inner`, and wedge boundaries as its points, where ours fits an outline of three
 * or more clicks with `pieTotal` and `pieSweep`. Mapping it straight onto our class would read their numbers through
 * our model, so it stays refused until it is translated at the boundary.
 */
describe('a WebPlotDigitizer 5.5 pie figure', () => {
  it('is listed as not supported yet, never opened through our own pie model', () => {
    const d = wpd4();
    d.axesColl.unshift({
      name: 'Pie',
      type: 'PieAxes',
      isClockwise: true,
      ratio: 1,
      tilt: 0,
      inner: 0,
      calibrationPoints: [
        { px: 300, py: 300, dx: '0', dy: '0', dz: null },
        { px: 300, py: 100, dx: '0', dy: '0', dz: null },
      ],
    });
    const { figures } = ok(listWpdFigures(d));
    expect(figures[0]).toMatchObject({ name: 'Pie', axesType: 'PieAxes', configId: null });
    expect(figures[1]).toMatchObject({ axesType: 'XYAxes', configId: 'xy' });
  });
});
