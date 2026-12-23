import { describe, expect, it } from 'vitest';
import { reportErrorBarFind, type SeriesErrorFind } from '../errorBarFindReport.js';

const absent = (side: 'upper' | 'lower', n: number, why: 'no-stem' | 'runs-on' = 'no-stem') =>
  Array.from({ length: n }, (_, i) => ({ at: { x: i, y: 5 }, side, why }));
const series = (over: Partial<SeriesErrorFind>): SeriesErrorFind => ({
  index: 0,
  name: 'Control',
  found: 0,
  kept: 0,
  absent: [],
  refusal: null,
  ...over,
});

describe('what Find error bars says', () => {
  it('given a figure without error bars, one sentence and nothing to check', () => {
    const none = series({ absent: [...absent('upper', 4), ...absent('lower', 4)] });
    expect(reportErrorBarFind([none, { ...none, name: 'Treatment' }], false)).toEqual({
      said: [
        { text: 'No error bars found on this figure. If it has some, drag from a data point out to its error cap.', warns: false },
      ],
      places: [],
    });
  });

  it('given only upper halves drawn, the lower ones are said once and not listed', () => {
    const r = reportErrorBarFind([series({ found: 7, absent: absent('lower', 7) })], true);
    expect(r).toEqual({ said: [{ text: 'Control: 7 error bar ends found; no lower ones on any point.', warns: false }], places: [] });
  });

  it('given only upper halves drawn and one of those missing, that one is listed', () => {
    const r = reportErrorBarFind([series({ found: 6, absent: [...absent('lower', 7), ...absent('upper', 1)] })], true);
    expect(r.said[0]).toEqual({
      text: 'Control: 6 error bar ends found; no lower ones on any point; 1 could not be detected, listed in Places to check.',
      warns: true,
    });
    expect(r.places.map((p) => p.text)).toEqual([expect.stringMatching(/the upper error bar here could not be detected/)]);
  });

  it('given one point without the bar the others have, that point is a place to check', () => {
    const r = reportErrorBarFind([series({ found: 13, absent: absent('upper', 1) })], true);
    expect(r.said).toEqual([{ text: 'Control: 13 error bar ends found; 1 could not be detected, listed in Places to check.', warns: true }]);
    expect(r.places).toHaveLength(1);
  });

  it('given another series with error bars, a series with none has all its points listed', () => {
    const r = reportErrorBarFind(
      [series({ absent: [...absent('upper', 2), ...absent('lower', 2)] }), series({ name: 'Treated', found: 4 })],
      true
    );
    expect(r.said.map((s) => s.warns)).toEqual([true, false]);
    expect(r.said[0]!.text).toBe('Control: no error bar ends found; 4 could not be detected, listed in Places to check.');
    expect(r.places).toHaveLength(4);
  });

  it('a bar that runs on into other ink is listed even where nothing else was found', () => {
    const r = reportErrorBarFind([series({ absent: [...absent('upper', 1, 'runs-on'), ...absent('lower', 1)] })], false);
    expect(r.places.map((p) => p.text)).toEqual([expect.stringMatching(/runs on into other ink/)]);
    expect(r.said[0]!.warns).toBe(true);
  });
});
