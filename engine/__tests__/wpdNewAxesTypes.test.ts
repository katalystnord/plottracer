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
      ['xy axes', 'XYAxes'],
      ['Bar', 'BarAxes'],
      ['Polar', 'PolarAxes'],
      ['Ternary', 'TernaryAxes'],
      ['Map', 'MapAxes'],
      ['Image', 'ImageAxes'],
    ]);
  });

  it('opens the XY figure after it, with its own datasets', () => {
    const { plotData, figures } = ok(listWpdFigures(file()));
    const xy = figures.find((f) => f.axesType === 'XYAxes')!;
    expect(xy.datasetNames).toEqual(['xy data']);
    const opened = ok(importWpdFigure(plotData, figures, xy.index));
    expect(opened.configId).toBe('xy');
    expect(opened.datasets.map((d) => d.name)).toEqual(['xy data']);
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
    expect(figures[0]).toMatchObject({ name: 'xy axes', axesType: 'XYAxes', configId: null });
    expect(figures[0]!.unsupportedReason).toMatch(/axis breaks/i);
  });

  it('an empty list of breaks opens as plain XY, as WebPlotDigitizer itself reads it', () => {
    const { figures } = ok(listWpdFigures(withBreaks({ x: [], y: [] })));
    expect(figures[0]!.configId).toBe('xy');
  });
});
