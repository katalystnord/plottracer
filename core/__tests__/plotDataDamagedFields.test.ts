import { describe, expect, it } from 'vitest';
import { PlotData } from '../plotData.js';

// Damaged project files must still open and save: a malformed field is carried
// through or replaced by the default, never allowed to crash serialize.
describe('damaged fields in a version 4 project file', () => {
  for (const type of ['Distance', 'Angle', 'Area'] as const) {
    it(`${type}: a connection that is not an array is written back unchanged`, () => {
      const plot = new PlotData();
      const file = { version: [4, 2], measurementColl: [{ type, name: type, data: [1, [0, 0, 3, 4], 'x'] }] };
      expect(plot.deserialize(file as never)).toEqual({});
      const out = JSON.parse(JSON.stringify(plot.serialize()));
      expect(out.measurementColl[0].data).toEqual([1, [0, 0, 3, 4], 'x']);
    });
  }

  for (const colorRGB of [1, 'red', { r: 1 }, [], [5], ['200', '0', '0', 255], [null, 0, 0], [0, 0, Infinity]]) {
    it(`a colorRGB of ${JSON.stringify(colorRGB)} keeps the default color`, () => {
      const plot = new PlotData();
      const file = { version: [4, 2], datasetColl: [{ name: 'd', axesName: '', colorRGB, data: [] }] };
      expect(plot.deserialize(file as never)).toEqual({});
      expect(plot.serialize().datasetColl[0]!.colorRGB).toEqual([200, 0, 0, 255]);
    });
  }

  it('an actual colorRGB array is still applied, alpha forced to 255', () => {
    const plot = new PlotData();
    plot.deserialize({ version: [4, 2], datasetColl: [{ name: 'd', axesName: '', colorRGB: [1, 2, 3, 4], data: [] }] } as never);
    expect(plot.serialize().datasetColl[0]!.colorRGB).toEqual([1, 2, 3, 255]);
  });
});

describe('a colorRGB array holding NaN', () => {
  // JSON cannot carry NaN, so this reaches the loader only from an in-memory object.
  it('keeps the default color', () => {
    const plot = new PlotData();
    plot.deserialize({ version: [4, 2], datasetColl: [{ name: 'd', axesName: '', colorRGB: [NaN, 1, 2], data: [] }] } as never);
    expect(plot.serialize().datasetColl[0]!.colorRGB).toEqual([200, 0, 0, 255]);
  });
});
