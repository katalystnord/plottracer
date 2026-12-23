import { describe, expect, it } from 'vitest';
import { BAR_AXES_CONFIG, CalibrationSession, CONTOUR_AXES_CONFIG, XY_AXES_CONFIG, type CalibratedAxes } from '../calibrationSession.js';
import { buildExportJson, buildExportSections, exportHoldsAllWork, type ExportAssemblyInput } from '../exportAssembly.js';
import { getCurveFitState, refreshCurveFit, runCurveFit, setCurveFitState } from '../curveFitPanel.js';
import { renderTable, type TableFormat, type TableSection } from '../tableFormats.js';
import { fitPolynomial, computeFitStats } from '../../algorithms/curveFit.js';
import type { AnyAxes } from '../../core/plotData.js';
import { walkCategoryAxis } from './helpers/categoryWalk.js';

/** The review of 2026-12-23: what a file has to say, and when writing one counts as saving the work. */

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Any = CalibrationSession<any>;
function xyLike(config: unknown): Any {
  const s = new CalibrationSession(config as never) as Any;
  for (const [x, y, v] of [[100, 400, '0'], [500, 400, '10'], [100, 400, '0'], [100, 100, '10']] as [number, number, string][]) {
    s.handleCalibrationClick(x, y);
    s.confirmCalibrationValues([v]);
  }
  expect(s.runCalibration()).toBe(true);
  return s;
}
const input = (s: Any, configId: string, more: Partial<ExportAssemblyInput> = {}): ExportAssemblyInput =>
  ({ session: s as CalibrationSession<CalibratedAxes>, axes: s.getAxes() as CalibratedAxes, configId, scope: 'all', precision: 'auto', measures: [], ...more });

describe('scripts for Python, R and MATLAB', () => {
  const two = (a: string, b: string): TableSection[] => [a, b].map((title, i) => ({ title, header: ['X'], rows: [[i]] }));
  const names = (f: TableFormat, sections: TableSection[]) => [...renderTable(sections, f).matchAll(/^(\w+) (?:=|<-) /gm)].map((m) => m[1]);
  it.each(['python', 'r', 'matlab'] as TableFormat[])('%s: no series writes over another', (f) => {
    expect(names(f, two('Dose +', 'Dose -'))).toEqual(['dose', 'dose_2']);
    expect(names(f, two('Dose 2', 'Dose +'))).toEqual(['dose_2', 'dose']);
    expect(names(f, [...two('Dose', 'Dose 2'), { title: 'dose', header: ['X'], rows: [[1]] }])).toEqual(['dose', 'dose_2', 'dose_3']);
    expect(names(f, two('Data 2', '±'))).toEqual(['data_2', 'data2']);
  });
  it.each(['python', 'r', 'matlab'] as TableFormat[])('%s: a series called For or If is still a script that runs', (f) => {
    expect(names(f, two('For', 'If'))).toEqual(['for_data', 'if_data']);
  });
});

describe('a contour figure as JSON', () => {
  it('carries the measurements, as every other format does', () => {
    const s = xyLike(CONTOUR_AXES_CONFIG);
    s.addDataPoint(200, 200);
    const measures = [{ kind: 'Distance', value: 12, unit: 'px' }] as never;
    expect(JSON.parse(buildExportJson(input(s, 'contour', { measures }))).measurements).toHaveLength(1);
    expect(JSON.parse(buildExportJson(input(s, 'contour')))).not.toHaveProperty('measurements');
  });
});

describe('a bar chart whose values run to 1000', () => {
  it('tells how wide the bars are, to what the CATEGORY axis resolves', () => {
    const s = new CalibrationSession(BAR_AXES_CONFIG) as Any;
    for (const [y, v] of [[500, '0'], [200, '1000']] as [number, string][]) {
      s.handleCalibrationClick(300, y);
      s.confirmCalibrationValues([v]);
    }
    walkCategoryAxis(s); // four categories over x = 100 to 500: 100 pixels each
    expect(s.runCalibration()).toBe(true);
    s.addDataPoint(210, 500);
    s.addDataPoint(290, 300);
    const section = buildExportSections(input(s, 'bar'))[0]!;
    const at = (h: string) => section.rows[0]![section.header.indexOf(h)];
    expect([at('Position min'), at('Position max')]).toEqual([1.6, 2.4]);
    const t = JSON.parse(buildExportJson(input(s, 'bar'))).series[0].tuples[0];
    expect([t.positionMin, t.positionMax]).toEqual([1.6, 2.4]);
  });
});

describe('a curve fit after its points changed', () => {
  function fitted(): { s: Any; axes: AnyAxes } {
    const s = xyLike(XY_AXES_CONFIG);
    for (const [x, y] of [[100, 400], [200, 325], [300, 250]] as [number, number][]) s.addDataPoint(x, y);
    const axes = s.getAxes() as unknown as AnyAxes;
    const r = runCurveFit(s.getDataset(), axes, { degree: 1, restrict: false });
    if ('error' in r) throw new Error(r.error);
    setCurveFitState(s.getDataset(), r.curveFit);
    return { s, axes };
  }
  it('is the fit of the points as they are', () => {
    const { s, axes } = fitted();
    expect(getCurveFitState(s.getDataset())!.coefficients[1]).toBeCloseTo(1, 9);
    s.updateDataPointPixel(2, 300, 100);
    expect(refreshCurveFit(s.getDataset(), axes)).toBeNull();
    expect(getCurveFitState(s.getDataset())!.coefficients[1]).toBeCloseTo(2, 9);
  });
  it('is left exactly as it was where nothing changed', () => {
    const { s, axes } = fitted();
    const before = JSON.stringify(getCurveFitState(s.getDataset()));
    refreshCurveFit(s.getDataset(), axes);
    expect(JSON.stringify(getCurveFitState(s.getDataset()))).toBe(before);
  });
  it('goes, with the reason, where too few points are left', () => {
    const { s, axes } = fitted();
    s.removeDataPoints([1, 2]);
    expect(refreshCurveFit(s.getDataset(), axes)).toMatch(/Not enough points/);
    expect(getCurveFitState(s.getDataset())).toBeNull();
  });
});

describe('a polynomial fit does not depend on the size of x', () => {
  const span = (from: number, to: number) => Array.from({ length: 11 }, (_, i) => from + ((to - from) * i) / 10);
  it.each([[0, 1e-6, 1], [0, 1e-6, 2], [0, 0.01, 3], [0, 0.05, 3], [1980, 2020, 3], [0, 1e6, 3]])('x from %d to %d, degree %d', (from, to, degree) => {
    const u = (x: number) => (x - from) / (to - from);
    const pts = span(from, to).map((x) => ({ x, y: 1 + 2 * u(x) - (degree > 1 ? 3 * u(x) ** 2 : 0) + (degree > 2 ? 4 * u(x) ** 3 : 0) }));
    const stats = computeFitStats(pts, fitPolynomial(pts, degree));
    expect(stats.rSquared).toBeGreaterThan(1 - 1e-9);
  });
});

describe('when an export counts as saving the work', () => {
  it('only when nothing recorded is left out of the file', () => {
    const s = xyLike(XY_AXES_CONFIG);
    s.addDataPoint(200, 200);
    const session = s as CalibrationSession<CalibratedAxes>;
    expect(exportHoldsAllWork(session, 'active', 1)).toBe(true);
    s.addDataset('empty');
    s.setActiveDataset(0);
    expect(exportHoldsAllWork(session, 'active', 1)).toBe(true);
    s.setActiveDataset(1);
    expect(exportHoldsAllWork(session, 'active', 1)).toBe(false);
    s.addDataPoint(300, 300);
    expect(exportHoldsAllWork(session, 'active', 1)).toBe(false);
    expect(exportHoldsAllWork(session, 'all', 1)).toBe(true);
    expect(exportHoldsAllWork(session, 'all', 2)).toBe(false);
  });
});
