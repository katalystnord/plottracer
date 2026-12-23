import { test } from 'vitest';
import * as X from '../../../engine/csvExport';
import type { ExportRow, SeriesErrorColumns, HeatmapExportCell, HeatmapKeyExport, MeasurementCsvRow, SeriesForCSV, CurveFitExport } from '../../../engine/csvExport';
import type { TupleRow } from '../../../engine/calibrationSession';
import type { Cell, TableSection } from '../../../engine/tableFormats';
import type { HistogramBin } from '../../../algorithms/histogram';
import type { GeometryResult } from '../../../algorithms/geometry';
import { makeRounder, FULL_PRECISION_ROUNDER, type ValueRounder } from '../../../core/exportPrecision';
import { XYAxes } from '../../../core/axes/xy';
import { Calibration } from '../../../core/calibration';
import { Golden, rng } from './_golden';

/** A rounder as plain data: 'full', or an XY calibration the Rust rebuilds (auto precision). */
export type RounderSpec = 'full' | { calib: [number, number, string, string][]; logX: boolean; logY: boolean };

export function rounderOf(spec: RounderSpec): ValueRounder {
  if (spec === 'full') return FULL_PRECISION_ROUNDER;
  const cal = new Calibration(2);
  for (const [px, py, dx, dy] of spec.calib) cal.addPoint(px, py, dx, dy);
  const axes = new XYAxes();
  axes.calibrate(cal, spec.logX, spec.logY, false);
  return makeRounder(axes, 'auto');
}

export function randomRounder(r: () => number): RounderSpec {
  if (r() < 0.3) return 'full';
  const logX = r() < 0.15;
  const logY = r() < 0.15;
  const tilt = r() < 0.2 ? (r() - 0.5) * 10 : 0;
  const scale = 10 ** Math.floor(r() * 8 - 4);
  const x1 = logX ? 1 : Math.round((r() - 0.5) * 10) * scale;
  const x2 = logX ? 1000 : x1 + (1 + Math.round(r() * 100)) * scale;
  const y1 = logY ? 0.1 : Math.round((r() - 0.5) * 10) * scale;
  const y2 = logY ? 100 : y1 + (1 + Math.round(r() * 50)) * scale;
  return {
    logX,
    logY,
    calib: [
      [100, 400 + tilt, String(x1), '0'],
      [500, 400 - tilt, String(x2), '0'],
      [100 + tilt, 400, '0', String(y1)],
      [100 - tilt, 50, '0', String(y2)],
    ],
  };
}

/** Cells tagged by kind, since "NaN" the text and NaN the number encode alike. */
export const tag = (c: Cell) => (typeof c === 'number' ? { n: c } : { s: c });
export const tagSection = (s: TableSection) => ({
  ...(s.title === undefined ? {} : { title: s.title }),
  header: s.header.map(tag),
  rows: s.rows.map((row) => row.map(tag)),
});

const PIECES = ['a', 'Sample', ' ', ',', ';', '"', "'", '\n', '\r', '\t', 'é', 'µm', '😀', '#', '=', '-', '1', '0.5', 'upper', ' upper', 'SD', 'Lower', 'x', 'Y', '\\'];
export function str(r: () => number, max = 4): string {
  const n = Math.floor(r() * max);
  let s = '';
  for (let i = 0; i < n; i++) s += PIECES[Math.floor(r() * PIECES.length)];
  return s;
}
export function num(r: () => number): number {
  const k = r();
  if (k < 0.03) return NaN;
  if (k < 0.05) return Infinity;
  if (k < 0.06) return -Infinity;
  if (k < 0.09) return 0;
  if (k < 0.1) return -0;
  if (k < 0.13) return 1e21 * (1 + r());
  if (k < 0.16) return 1e-7 * r();
  if (k < 0.35) return Math.round((r() - 0.5) * 1000);
  return (r() - 0.5) * 10 ** Math.floor(r() * 10 - 4);
}
const pick = <T>(r: () => number, xs: readonly T[]): T => xs[Math.floor(r() * xs.length)]!;
const optNum = (r: () => number, p = 0.2): number | null => (r() < p ? null : num(r));

const FIELD_SETS = [['X', 'Y'], ['Label', 'Value'], ['Time', 'Y'], ['X', 'Y', 'Z'], ['Value'], ['A', 'B', 'C', 'D'], ['0', 'x'], ['X', 'X'], []];
const ROLES = ['anchor', 'interpolated', 'bridged', 'shared'] as const;

function exportValue(r: () => number): string | number | null {
  const k = r();
  if (k < 0.1) return null;
  if (k < 0.2) return str(r);
  return num(r);
}
const tagValue = (v: string | number | null) => (v === null ? null : typeof v === 'number' ? { n: v } : { s: v });

function exportRows(r: () => number, width: number, withRoles: boolean, withSupplied: boolean): ExportRow[] {
  const n = Math.floor(r() * 7);
  return Array.from({ length: n }, () => {
    const row: ExportRow = {
      px: num(r),
      py: num(r),
      values: Array.from({ length: r() < 0.1 ? Math.floor(r() * (width + 1)) : width }, () => exportValue(r)),
    };
    if (withRoles && r() < 0.5) row.role = pick(r, ROLES);
    if (withSupplied && r() < 0.5) row.supplied = Array.from({ length: Math.floor(r() * 3) }, () => Math.floor(r() * (width + 2)));
    return row;
  });
}
const tagRows = (rows: ExportRow[]) =>
  rows.map((row) => ({
    px: row.px,
    py: row.py,
    values: row.values.map(tagValue),
    ...(row.role === undefined ? {} : { role: row.role }),
    ...(row.supplied === undefined ? {} : { supplied: row.supplied }),
  }));

function errorColumns(r: () => number, nrows: number): SeriesErrorColumns | undefined {
  if (r() < 0.5) return undefined;
  const labels = ['SD upper', 'SD lower', 'SE left', 'CI right'].slice(0, Math.floor(r() * 4));
  const rowsLen = r() < 0.2 ? Math.floor(r() * nrows) : nrows;
  const mk = () => Array.from({ length: rowsLen }, () => Array.from({ length: r() < 0.1 ? 1 : labels.length }, () => optNum(r, 0.3)));
  return { labels, values: mk(), deltas: mk() };
}

function dataPoint(r: () => number) {
  if (r() < 0.15) return null;
  return { px: num(r), py: num(r), data: r() < 0.15 ? null : [num(r), num(r)] };
}
const FRAMES = ['declared', 'measured', 'in-series', 'index'] as const;
function tupleRows(r: () => number, nslots: number): TupleRow[] {
  const n = Math.floor(r() * 6);
  const withPosition = r() < 0.5;
  const withSpan = r() < 0.4;
  const withDerived = r() < 0.6;
  return Array.from({ length: n }, (_, i) => ({
    tupleIndex: i,
    label: str(r),
    points: Array.from({ length: r() < 0.2 ? Math.floor(r() * (nslots + 2)) : nslots }, () => dataPoint(r)),
    derived: withDerived && r() < 0.8 ? num(r) : null,
    cells: Array.from({ length: Math.floor(r() * 4) }, () => optNum(r)),
    interval: r() < 0.3 ? { min: num(r), max: num(r) } : null,
    position: withPosition && r() < 0.8 ? 1 + Math.floor(r() * 5) + (r() < 0.2 ? r() : 0) : null,
    positionFrame: pick(r, FRAMES),
    positionSpan: withSpan && r() < 0.8 ? ([num(r), num(r)] as const) : null,
    ...(r() < 0.8 ? { positionHalfStep: r() < 0.1 ? null : pick(r, [0.5, 0.004, 0.02]) } : {}),
  }));
}

function bins(r: () => number): (HistogramBin | null)[] {
  const withErr = r() < 0.4;
  return Array.from({ length: Math.floor(r() * 6) }, () => {
    if (r() < 0.2) return null;
    const binStart = num(r);
    const b: HistogramBin = { binStart, binEnd: binStart + Math.abs(num(r)), value: num(r) };
    if (withErr && r() < 0.6) b.valueErr = Math.abs(num(r));
    return b;
  });
}

function heatmapCells(r: () => number): HeatmapExportCell[] {
  const cols = Math.floor(r() * 5);
  const rows = Math.floor(r() * 4);
  const xEdges = [Math.round(r() * 10)];
  for (let i = 0; i < cols; i++) xEdges.push(xEdges[i]! + (r() < 0.5 ? 1 : Math.round(r() * 30) / 10 + 0.1));
  const yEdges = [Math.round(r() * 10) * 0.3];
  for (let i = 0; i < rows; i++) yEdges.push(yEdges[i]! + (r() < 0.5 ? 2 : r() * 3 + 0.01));
  const xNamed = r() < 0.4;
  const yNamed = r() < 0.4;
  const xCat = r() < 0.3;
  const yCat = r() < 0.3;
  const gap = r() < 0.15;
  const out: HeatmapExportCell[] = [];
  for (let row = 0; row < rows; row++) {
    for (let col = 0; col < cols; col++) {
      if (r() < 0.08) continue;
      const xMin = xEdges[col]! + (gap && col % 2 ? 0.25 : 0);
      const xMax = xEdges[col + 1]!;
      const yMin = yEdges[row]!;
      const yMax = yEdges[row + 1]!;
      const c: HeatmapExportCell = {
        col,
        row,
        xMin,
        xMax,
        yMin,
        yMax,
        xCentre: (xMin + xMax) / 2,
        yCentre: (yMin + yMax) / 2,
        value: r() < 0.15 ? null : num(r),
        uniformity: r(),
      };
      if (r() < 0.5) c.source = pick(r, ['colour', 'user', 'ocr'] as const);
      if (xNamed && r() < 0.85) c.xLabel = r() < 0.1 ? '' : `g${col}${str(r, 2)}`;
      if (yNamed && r() < 0.85) c.yLabel = r() < 0.1 ? '' : `t${row}`;
      if (xCat) c.xIsCategory = r() < 0.9;
      if (yCat) c.yIsCategory = r() < 0.9;
      out.push(c);
    }
  }
  // a duplicate centre now and then: the pivot keeps the later cell
  if (out.length && r() < 0.1) out.push({ ...out[0]!, value: 7 });
  return out;
}

function key(r: () => number): HeatmapKeyExport | undefined {
  if (r() < 0.3) return undefined;
  const k: HeatmapKeyExport = { from: num(r), to: num(r), log: r() < 0.3 };
  if (r() < 0.6) k.halfStep = pick(r, [0.5, 0.05, 0.0013, 2, 0, -1, NaN, 1e-15]);
  return k;
}

function measures(r: () => number): MeasurementCsvRow[] {
  const withColour = r() < 0.3;
  return Array.from({ length: Math.floor(r() * 4) }, () => {
    const m: MeasurementCsvRow = { tool: pick(r, ['distance', 'angle', 'area', 'slope', 'colour']), value: optNum(r), unit: pick(r, ['', 'px', '°', 'mm²']) };
    if (withColour && r() < 0.6) m.colour = pick(r, ['#ff0000', '#00aa11', '']);
    return m;
  });
}

function geometry(r: () => number): GeometryResult {
  const n = 2 + Math.floor(r() * 4);
  return {
    arcLength: num(r),
    area: num(r),
    areaLabel: pick(r, ['Enclosed area', 'Area under curve']),
    maxCurvature: { value: num(r), index: Math.floor(r() * n) },
    perPoint: Array.from({ length: n }, () => ({ x: num(r), y: num(r), cumulativeLength: num(r), curvature: num(r) })),
  } as GeometryResult;
}

function fit(r: () => number, series: string): CurveFitExport {
  const f: CurveFitExport = {
    series,
    degree: Math.floor(r() * 5),
    equation: `y = ${str(r)}`,
    coefficients: Array.from({ length: Math.floor(r() * 4) }, () => num(r)),
    rms: num(r),
    n: Math.floor(r() * 20),
    samples: Array.from({ length: Math.floor(r() * 4) }, () => ({ x: num(r), y: num(r) })),
  };
  if (r() < 0.7) f.model = pick(r, ['polynomial', 'exponential', 'gaussian', '']);
  if (r() < 0.8) f.rSquared = num(r);
  if (r() < 0.5) f.converged = r() < 0.5;
  return f;
}

function series(r: () => number, width: number): SeriesForCSV[] {
  return Array.from({ length: Math.floor(r() * 4) }, (_, i) => {
    const rows = exportRows(r, width, r() < 0.4, r() < 0.3);
    const s: SeriesForCSV = { name: r() < 0.7 ? `Series ${i + 1}` : pick(r, ['SD upper', ' SD  ', 'Upper', 'lower', 'Err left', str(r)]), rows };
    if (r() < 0.35) s.relation = { role: pick(r, ['upper', 'lower', 'left', 'right'] as const), of: 'Series 1' };
    if (r() < 0.3) s.deltas = Array.from({ length: Math.floor(r() * (rows.length + 2)) }, () => optNum(r));
    const e = errorColumns(r, rows.length);
    if (e) s.error = e;
    if (r() < 0.25) s.fit = fit(r, s.name);
    if (r() < 0.2) s.geometry = geometry(r);
    return s;
  });
}
const tagSeries = (ss: SeriesForCSV[]) => ss.map((s) => ({ ...s, rows: tagRows(s.rows as ExportRow[]) }));

test('golden: engine/csv_export', () => {
  const g = new Golden('engine_csv_export');
  const r = rng(2501);
  const N = 110;

  for (let i = 0; i < N; i++) {
    const fields = pick(r, FIELD_SETS);
    const rows = exportRows(r, fields.length, r() < 0.4, r() < 0.4);
    const err = errorColumns(r, rows.length);
    g.add('flatDataSection', [tagRows(rows), fields, err ?? null], () => tagSection(X.flatDataSection(rows, fields, err)));
    const sep = r() < 0.5 ? ',' : '\t';
    g.add('buildFlatDataCSV', [tagRows(rows), fields, sep], () => X.buildFlatDataCSV(rows, fields, sep));
  }

  const SLOTS = [['Value'], ['Start', 'End'], ['Min', 'Q1', 'Median', 'Q3', 'Max'], ['Open', 'High', 'Low', 'Close'], []];
  for (let i = 0; i < N * 2; i++) {
    const names = pick(r, SLOTS);
    const rows = tupleRows(r, names.length);
    const rs = randomRounder(r);
    const derivedLabel = r() < 0.6 ? pick(r, ['Value', 'Proportion', '']) : undefined;
    const err = errorColumns(r, rows.length);
    const interval = r() < 0.25 ? (['Min', 'Max'] as const) : undefined;
    const mfo = r() < 0.2 ? true : r() < 0.2 ? false : undefined;
    const vc = r() < 0.35 ? pick(r, [['Base', 'Value'], ['Value'], ['Min', 'Max'], ['A', 'B', 'C']]) : undefined;
    const opts = { derivedLabel: derivedLabel ?? null, error: err ?? null, intervalSlots: interval ?? null, mfo: mfo ?? null, valueColumns: vc ?? null };
    g.add('tupleDataSection', [names, rows, rs, opts], () =>
      tagSection(X.tupleDataSection(names, rows, rounderOf(rs), derivedLabel, err, interval, mfo, vc))
    );
    if (i % 4 === 0) {
      const sep = r() < 0.5 ? ',' : '\t';
      g.add('buildTupleDataCSV', [names, rows, rs, sep, derivedLabel ?? null], () => X.buildTupleDataCSV(names, rows, rounderOf(rs), sep, derivedLabel));
    }
    // the JSON twin, several series with their own words sometimes
    const ss = Array.from({ length: 1 + Math.floor(r() * 3) }, (_, k) => {
      const own = k === 0 ? rows : tupleRows(r, names.length);
      const e: Record<string, unknown> = { name: `S${k}`, rows: own };
      const ee = k === 0 ? err : errorColumns(r, own.length);
      if (ee) e.error = ee;
      if (r() < 0.3) e.slots = pick(r, SLOTS);
      if (r() < 0.3) e.valueColumns = pick(r, [['Base', 'Value'], ['Value'], ['P', 'Q', 'R']]);
      return e as { name: string; rows: TupleRow[] };
    });
    const ms = r() < 0.3 ? measures(r) : [];
    g.add('buildTupleSeriesJSON', [ss, names, rs, opts, ms], () =>
      X.buildTupleSeriesJSON(ss, names, rounderOf(rs), derivedLabel, ms, interval, mfo, vc)
    );
  }

  for (let i = 0; i < N; i++) {
    const bs = bins(r);
    const rs = randomRounder(r);
    const err = errorColumns(r, bs.length);
    g.add('histogramSection', [bs, rs, err ?? null], () => tagSection(X.histogramSection(bs, rounderOf(rs), err)));
    const ms = r() < 0.3 ? measures(r) : [];
    const name = 'Bins ' + str(r);
    g.add('buildHistogramJSON', [name, bs, rs, ms, err ?? null], () => X.buildHistogramJSON(name, bs, rounderOf(rs), ms, err));
  }

  for (let i = 0; i < N; i++) {
    const cells = heatmapCells(r);
    const rs = randomRounder(r);
    const k = key(r);
    const full = r() < 0.3;
    const input = [cells, rs, k ?? null, full];
    const kr = X.keyValueRounder(k, full);
    g.add('heatmapCellsSection', input, () => tagSection(X.heatmapCellsSection(cells, rounderOf(rs), kr)));
    g.add('heatmapMatrixSection', input, () => tagSection(X.heatmapMatrixSection(cells, rounderOf(rs), kr)));
    g.add('heatmapMatrixAxesSection', input, () => tagSection(X.heatmapMatrixAxesSection(cells, rounderOf(rs))));
    if (k) g.add('heatmapKeySection', input, () => tagSection(X.heatmapKeySection(k, kr)));
    const ms = r() < 0.3 ? measures(r) : [];
    g.add('buildHeatmapJSON', [...input, ms], () => X.buildHeatmapJSON(cells, ms, k, rounderOf(rs), kr));
  }
  // the defaults
  g.add('heatmapDefaults', [heatmapCells(rng(7))], () => {
    const cells = heatmapCells(rng(7));
    return [tagSection(X.heatmapCellsSection(cells, FULL_PRECISION_ROUNDER)), tagSection(X.heatmapMatrixSection(cells)), tagSection(X.heatmapMatrixAxesSection(cells)), X.buildHeatmapJSON(cells)];
  });

  for (let i = 0; i < 60; i++) {
    const ms = measures(r);
    g.add('measurementsSection', [ms], () => tagSection(X.measurementsSection(ms)));
    g.add('measurementsJson', [ms], () => JSON.stringify(X.measurementsJson(ms)));
  }

  for (let i = 0; i < N; i++) {
    const fields = pick(r, FIELD_SETS);
    const ss = series(r, fields.length);
    const ms = r() < 0.3 ? measures(r) : [];
    g.add('allSeriesSection', [tagSeries(ss), fields], () => tagSection(X.allSeriesSection(ss, fields)));
    g.add('buildSeriesJSON', [tagSeries(ss), fields, ms], () => X.buildSeriesJSON(ss, fields, ms));
  }

  for (let i = 0; i < 60; i++) {
    const fits = Array.from({ length: Math.floor(r() * 4) }, (_, k) => fit(r, `S${k}`));
    g.add('curveFitSummarySection', [fits], () => tagSection(X.curveFitSummarySection(fits)));
    const labels = pick(r, [['X', 'Y'], ['T'], [], ['a', 'b', 'c']]);
    for (const f of fits) g.add('fittedCurveSection', [f, labels], () => tagSection(X.fittedCurveSection(f, labels)));
    if (fits[0]) g.add('fittedCurveSectionDefault', [fits[0]], () => tagSection(X.fittedCurveSection(fits[0]!)));
    const geos = Array.from({ length: Math.floor(r() * 3) }, (_, k) => ({ series: `G${k}`, result: geometry(r) }));
    g.add('geometrySummarySection', [geos], () => tagSection(X.geometrySummarySection(geos)));
    for (const ge of geos) {
      g.add('geometryTableSection', [ge.series, ge.result, labels], () => tagSection(X.geometryTableSection(ge.series, ge.result, labels)));
      g.add('geometryTableSectionDefault', [ge.series, ge.result], () => tagSection(X.geometryTableSection(ge.series, ge.result)));
    }
  }
  g.write();
});
