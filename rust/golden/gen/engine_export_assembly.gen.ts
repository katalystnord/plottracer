import { test } from 'vitest';
import { buildExportJson, buildExportSections, errorColumnsFor, errorColumnsByTuple, contourSection, exportHoldsAllWork, type ExportAssemblyInput } from '../../../engine/exportAssembly';
import type { CalibrationSession, CalibratedAxes } from '../../../engine/calibrationSession';
import type { Cell, TableSection } from '../../../engine/tableFormats';
import { runCurveFit, setCurveFitState } from '../../../engine/curveFitPanel';
import { setGeometryState } from '../../../engine/geometryPanel';
import { XYAxes } from '../../../core/axes/xy';
import { Calibration } from '../../../core/calibration';
import { Dataset } from '../../../core/dataset';
import { Golden, rng } from './_golden';

type AxesSpec = { calib: [number, number, string, string][]; logX: boolean; logY: boolean };
function axesOf(spec: AxesSpec): XYAxes {
  const cal = new Calibration(2);
  for (const [px, py, dx, dy] of spec.calib) cal.addPoint(px, py, dx, dy);
  const axes = new XYAxes();
  axes.calibrate(cal, spec.logX, spec.logY, false);
  return axes;
}

const tag = (c: Cell) => (typeof c === 'number' ? { n: c } : { s: c });
const tagSection = (s: TableSection) => ({
  ...(s.title === undefined ? {} : { title: s.title }),
  header: s.header.map(tag),
  rows: s.rows.map((row) => row.map(tag)),
});

function num(r: () => number): number {
  const k = r();
  if (k < 0.03) return NaN;
  if (k < 0.05) return Infinity;
  if (k < 0.08) return 0;
  if (k < 0.3) return Math.round((r() - 0.5) * 1000);
  return (r() - 0.5) * 10 ** Math.floor(r() * 10 - 4);
}
const pick = <T>(r: () => number, xs: readonly T[]): T => xs[Math.floor(r() * xs.length)]!;
const optNum = (r: () => number, p = 0.2): number | null => (r() < p ? null : num(r));
const STR = ['a', 'Sample', ' ', ',', '"', '\n', 'é', 'SD', 'upper'];
const str = (r: () => number) => Array.from({ length: Math.floor(r() * 3) }, () => pick(r, STR)).join('');

/** Everything an export asks the session, as plain data; per-precision answers sit under `auto` and `full`. */
function randomSession(r: () => number) {
  const n = 1 + Math.floor(r() * 3);
  const shape = pick(r, ['flat', 'flat', 'tuples', 'bins', 'heatmap', 'contour'] as const);
  const fields = pick(r, [['X', 'Y'], ['Label', 'Value'], ['X', 'Y', 'Z']]);
  const slotSets = [['Value'], ['Start', 'End'], ['Min', 'Q1', 'Median', 'Q3', 'Max']];
  const axes: AxesSpec = {
    logX: r() < 0.15,
    logY: r() < 0.15,
    calib: [
      [100, 400, '1', '0'],
      [500, 400, String(pick(r, [10, 1000, 0.01])), '0'],
      [100, 400, '0', '1'],
      [100, 50, '0', String(pick(r, [10, 100, 0.002]))],
    ],
  };
  const per = <T>(f: (i: number) => T) => Array.from({ length: n }, (_, i) => f(i));
  const byPrecision = <T>(f: (i: number) => T) => ({ auto: per(f), full: per(f) });
  const rowsOf = () =>
    Array.from({ length: Math.floor(r() * 5) }, () => {
      const row: Record<string, unknown> = { px: num(r), py: num(r), values: fields.map(() => (r() < 0.1 ? null : r() < 0.1 ? str(r) : num(r))) };
      if (r() < 0.2) row.role = pick(r, ['anchor', 'interpolated', 'bridged', 'shared']);
      if (r() < 0.15) row.supplied = [Math.floor(r() * 2)];
      return row;
    });
  const errLabels = per(() => (r() < 0.5 ? [] : ['SD upper', 'SD lower'].slice(0, 1 + Math.floor(r() * 2))));
  const errRows = (i: number) => Array.from({ length: Math.floor(r() * 4) }, () => errLabels[i]!.map(() => optNum(r, 0.3)));
  const errRowsByTuple = (i: number) => Array.from({ length: Math.floor(r() * 4) }, () => (r() < 0.3 ? null : errLabels[i]!.map(() => optNum(r, 0.3))));
  const tupleRows = (nslots: number) =>
    Array.from({ length: Math.floor(r() * 4) }, (_, t) => ({
      tupleIndex: t,
      label: str(r),
      points: Array.from({ length: nslots }, () => (r() < 0.15 ? null : { px: num(r), py: num(r), data: [num(r), num(r)] })),
      derived: r() < 0.5 ? num(r) : null,
      cells: Array.from({ length: Math.floor(r() * 3) }, () => optNum(r)),
      interval: null,
      position: r() < 0.5 ? 1 + t : null,
      positionFrame: pick(r, ['declared', 'measured', 'in-series', 'index']),
      positionSpan: r() < 0.3 ? [t + 0.6123, t + 1.4456] : null,
      ...(r() < 0.8 ? { positionHalfStep: r() < 0.1 ? null : 0.004 } : {}),
    }));
  const slots = per(() => pick(r, slotSets));
  const activeSlots = pick(r, slotSets);
  const activeIndex = Math.floor(r() * n);
  const s = {
    shape,
    fields,
    activeIndex,
    axes,
    infos: per((i) => ({ index: i, name: r() < 0.9 ? `Series ${i + 1}` : str(r), color: [1, 2, 3], pointCount: 0, active: i === activeIndex })),
    relations: per(() => (r() < 0.25 ? { role: pick(r, ['upper', 'lower', 'left', 'right']), of: 'Series 1' } : null)),
    exportRows: byPrecision(() => rowsOf()),
    capDeltas: byPrecision(() => Array.from({ length: Math.floor(r() * 4) }, () => optNum(r))),
    bins: Array.from({ length: Math.floor(r() * 4) }, () => (r() < 0.2 ? null : { binStart: num(r), binEnd: num(r), value: num(r), ...(r() < 0.3 ? { valueErr: num(r) } : {}) })),
    tupleRows: per((i) => tupleRows(slots[i]!.length)),
    activeTupleRows: tupleRows(activeSlots.length),
    slots,
    activeSlots,
    valueColumns: per(() => pick(r, [['Value'], ['Base', 'Value'], ['Min', 'Max']])),
    activeValueColumns: pick(r, [['Value'], ['Base', 'Value'], []]),
    derivedLabel: r() < 0.5 ? pick(r, ['Value', 'Proportion']) : null,
    intervalSlots: r() < 0.2 ? ['Min', 'Max'] : null,
    mfo: r() < 0.2,
    errorColumns: per((i) => errLabels[i]!.map((label, k) => ({ role: k ? 'lower' : 'upper', valueIndex: 1, label }))),
    errorRows: byPrecision(errRows),
    errorDeltaRows: byPrecision(errRows),
    errorRowsByTuple: byPrecision(errRowsByTuple),
    errorDeltaRowsByTuple: byPrecision(errRowsByTuple),
    contourLevels: per(() => (r() < 0.3 ? null : { value: num(r), source: pick(r, ['typed', 'label', 'key', 'interpolated']) })),
    datasets: [] as { pixels: [number, number][]; meta: Record<string, unknown> }[],
  };
  // Real datasets for the fit and geometry blocks: pixels on a curve, a stored fit and geometry sometimes.
  const xy = axesOf(axes);
  for (let i = 0; i < n; i++) {
    const ds = new Dataset();
    const pixels: [number, number][] = Array.from({ length: Math.floor(r() * 8) }, (_, k) => [110 + k * 40 + r() * 5, 380 - k * k * 4 - r() * 5]);
    for (const [x, y] of pixels) ds.addPixel(x, y);
    if (r() < 0.5) {
      const fit = runCurveFit(ds, xy, { degree: 1 + Math.floor(r() * 3), restrict: false, ...(r() < 0.3 ? { model: pick(r, ['exponential', 'gaussian', 'logistic']) } : {}) } as never);
      if ('curveFit' in fit) setCurveFitState(ds, fit.curveFit);
    }
    if (r() < 0.5) setGeometryState(ds, { closed: r() < 0.5 });
    s.datasets.push({ pixels, meta: JSON.parse(JSON.stringify(ds.getMetadata() ?? {})) });
  }
  return s;
}
type Spec = ReturnType<typeof randomSession>;

function fakeSession(s: Spec): CalibrationSession<CalibratedAxes> {
  const p = (m: string | undefined) => (m === 'full' ? 'full' : 'auto');
  const datasets = s.datasets.map((d) => {
    const ds = new Dataset();
    for (const [x, y] of d.pixels) ds.addPixel(x, y);
    ds.setMetadata(JSON.parse(JSON.stringify(d.meta)));
    return ds;
  });
  return {
    getExportFields: () => s.fields,
    getExportRows: (i: number, m?: string) => s.exportRows[p(m)][i],
    getActiveDatasetIndex: () => s.activeIndex,
    getDatasetInfos: () => s.infos,
    getDatasets: () => datasets,
    getErrorRelation: (i: number) => s.relations[i],
    getErrorCapDeltas: (i: number, m?: string) => s.capDeltas[p(m)][i],
    getExportShape: () => s.shape,
    getHistogramBins: () => s.bins,
    getTupleRows: (i?: number) => (i === undefined ? s.activeTupleRows : s.tupleRows[i]),
    getSlotNames: (i?: number) => (i === undefined ? s.activeSlots : s.slots[i]),
    getValueColumns: (i?: number) => (i === undefined ? s.activeValueColumns : s.valueColumns[i]),
    getConfig: () => ({
      ...(s.derivedLabel ? { derivedTupleValue: { label: s.derivedLabel } } : {}),
      ...(s.intervalSlots ? { intervalSlots: s.intervalSlots } : {}),
      ...(s.mfo ? { measuredFromFigureOrigin: true } : {}),
    }),
    getErrorColumns: (i: number) => s.errorColumns[i],
    getErrorRows: (i: number, m?: string) => s.errorRows[p(m)][i],
    getErrorDeltaRows: (i: number, m?: string) => s.errorDeltaRows[p(m)][i],
    getErrorRowsByTuple: (i: number, m?: string) => s.errorRowsByTuple[p(m)][i],
    getErrorDeltaRowsByTuple: (i: number, m?: string) => s.errorDeltaRowsByTuple[p(m)][i],
    getContourLevel: (i: number) => s.contourLevels[i],
  } as unknown as CalibrationSession<CalibratedAxes>;
}

function heatmapCells(r: () => number) {
  const out: Record<string, unknown>[] = [];
  const cols = Math.floor(r() * 4);
  const rows = Math.floor(r() * 3);
  for (let row = 0; row < rows; row++)
    for (let col = 0; col < cols; col++)
      out.push({
        col, row, xMin: col, xMax: col + 1, yMin: row * 2, yMax: row * 2 + 2, xCentre: col + 0.5, yCentre: row * 2 + 1,
        value: r() < 0.15 ? null : num(r), uniformity: r(), ...(r() < 0.3 ? { xLabel: `g${col}` } : {}),
      });
  return out;
}

test('golden: engine/export_assembly', () => {
  const g = new Golden('engine_export_assembly');
  const r = rng(2503);
  for (let i = 0; i < 230; i++) {
    const spec = randomSession(r);
    const precision = r() < 0.5 ? 'auto' : 'full';
    const scope = r() < 0.5 ? 'active' : 'all';
    const configId = r() < 0.75 ? 'xy' : r() < 0.5 ? 'bar' : 'polar';
    const measures = r() < 0.3 ? [{ tool: 'distance', value: num(r), unit: 'px' }, { tool: 'colour', value: null, unit: '', colour: '#00ff00' }] : [];
    const cells = spec.shape === 'heatmap' && r() < 0.85 ? heatmapCells(r) : undefined;
    const key = spec.shape === 'heatmap' && r() < 0.6 ? { from: 0, to: 100, log: false, ...(r() < 0.5 ? { halfStep: 0.05 } : {}) } : undefined;
    const opts = { precision, scope, configId, measures, heatmapCells: cells ?? null, heatmapKey: key ?? null };
    const input = (): ExportAssemblyInput => ({
      session: fakeSession(spec),
      axes: axesOf(spec.axes) as unknown as CalibratedAxes,
      configId,
      scope,
      precision,
      measures,
      ...(cells ? { heatmapCells: cells as never } : {}),
      ...(key ? { heatmapKey: key } : {}),
    });
    g.add('buildExport', [spec, opts], () => ({ sections: buildExportSections(input()).map(tagSection), json: buildExportJson(input()) }));
    for (const figures of [1, 2]) g.add('exportHoldsAllWork', [spec, scope, figures], () => exportHoldsAllWork(fakeSession(spec), scope, figures));
    if (i % 3 === 0) {
      const idx = Math.floor(r() * spec.infos.length);
      g.add('errorColumnsFor', [spec, idx, precision], () => errorColumnsFor(fakeSession(spec), idx, precision).error ?? null);
      g.add('errorColumnsByTuple', [spec, idx, precision], () => errorColumnsByTuple(fakeSession(spec), idx, precision).error ?? null);
      g.add('contourSection', [spec, scope, precision], () => tagSection(contourSection(fakeSession(spec), scope, precision)));
    }
  }
  g.write();
});
