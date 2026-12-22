import { test } from 'vitest';
import {
  buildSpreadsheetSeries, spreadsheetMaxRows, showsCategoryColumn, isDerivedAt, isCellEditable, editsValuesInTable,
} from '../../../engine/spreadsheetModel';
import { CalibrationSession, XY_AXES_CONFIG, type CalibratedAxes, type DatasetInfo, type DatasetPointsView } from '../../../engine/calibrationSession';
import { XYAxes } from '../../../core/axes/xy';
import { Calibration } from '../../../core/calibration';
import { Golden, rng } from './_golden';

type Calib = { calib: [number, number, string, string][]; logX: boolean; logY: boolean } | null;

function axesOf(spec: Calib): XYAxes | null {
  if (!spec) return null;
  const cal = new Calibration(2);
  for (const [px, py, dx, dy] of spec.calib) cal.addPoint(px, py, dx, dy);
  const axes = new XYAxes();
  axes.calibrate(cal, spec.logX, spec.logY, false);
  return axes;
}

/** Everything the spreadsheet asks the session, per dataset index, as plain data. */
interface Answers {
  axes: Calib;
  pixelIndices: number[][];
  errorColumns: { role: string; valueIndex: number; label: string }[][];
  errorRows: (number | null)[][][];
  roles: (string | null)[][];
  supplied: number[][][];
  labels: string[][];
  deltas: (number | null)[][];
}

function fakeSession(a: Answers): CalibrationSession<CalibratedAxes> {
  const axes = axesOf(a.axes);
  return {
    getAxes: () => axes,
    getDatumPixelIndices: (i: number) => a.pixelIndices[i]!,
    getErrorColumns: (i: number) => a.errorColumns[i]!,
    getErrorRows: (i: number) => a.errorRows[i]!,
    getDataPointRolesFor: (i: number) => a.roles[i]!,
    getSuppliedDimsFor: (i: number) => a.supplied[i]!,
    getPointLabels: (i: number) => a.labels[i]!,
    getErrorCapDeltas: (i: number) => a.deltas[i]!,
  } as unknown as CalibrationSession<CalibratedAxes>;
}

function num(r: () => number): number {
  const k = r();
  if (k < 0.04) return NaN;
  if (k < 0.06) return Infinity;
  if (k < 0.1) return 0;
  if (k < 0.3) return Math.round((r() - 0.5) * 1000);
  return (r() - 0.5) * 10 ** Math.floor(r() * 10 - 4);
}
const pick = <T>(r: () => number, xs: readonly T[]): T => xs[Math.floor(r() * xs.length)]!;
const ROLES = [null, 'anchor', 'interpolated', 'bridged', 'shared'] as const;

function randomCase(r: () => number) {
  const n = Math.floor(r() * 4);
  const axes: Calib =
    r() < 0.15
      ? null
      : {
          logX: r() < 0.15,
          logY: r() < 0.15,
          calib: [
            [100, 400, '1', '0'],
            [500, 400, String(pick(r, [10, 1000, 0.01, 7.5])), '0'],
            [100, 400, '0', '1'],
            [100, 50, '0', String(pick(r, [10, 100, 0.002, 3]))],
          ],
        };
  const data: DatasetPointsView[] = [];
  const infos: DatasetInfo[] = [];
  const a: Answers = { axes, pixelIndices: [], errorColumns: [], errorRows: [], roles: [], supplied: [], labels: [], deltas: [] };
  for (let i = 0; i < n; i++) {
    const np = Math.floor(r() * 6);
    const points = Array.from({ length: np }, () => ({
      px: 100 + r() * 400,
      py: 50 + r() * 350,
      data: r() < 0.1 ? null : r() < 0.05 ? [] : Array.from({ length: r() < 0.1 ? 3 : 2 }, () => num(r)),
    }));
    const color: [number, number, number] = [Math.floor(r() * 256), Math.floor(r() * 256), Math.floor(r() * 256)];
    data.push({ index: i, color, active: r() < 0.5, points, roles: points.map(() => pick(r, ROLES)) as never });
    if (r() < 0.9) infos.push({ index: i, name: `Series ${i + 1}`, color, pointCount: np, active: false });
    const rows = r() < 0.7 ? Array.from({ length: np }, (_, k) => k) : Array.from({ length: Math.floor(r() * (np + 2)) }, () => Math.floor(r() * (np + 2)));
    a.pixelIndices.push(rows);
    const cols = ['upper', 'lower', 'left', 'right'].slice(0, r() < 0.5 ? 0 : 1 + Math.floor(r() * 3)).map((role, k) => ({ role, valueIndex: k % 2, label: `SD ${role}` }));
    a.errorColumns.push(cols);
    a.errorRows.push(Array.from({ length: Math.floor(r() * (rows.length + 1)) }, () => cols.map(() => (r() < 0.3 ? null : num(r)))));
    a.roles.push(Array.from({ length: Math.floor(r() * (np + 1)) }, () => pick(r, ROLES)));
    a.supplied.push(Array.from({ length: Math.floor(r() * (np + 1)) }, () => (r() < 0.6 ? [] : [Math.floor(r() * 2)])));
    a.labels.push(Array.from({ length: Math.floor(r() * (np + 1)) }, () => pick(r, ['', 'A', 'Bar 2'])));
    a.deltas.push(r() < 0.6 ? [] : Array.from({ length: np }, () => (r() < 0.3 ? null : num(r))));
  }
  return { data, infos, a };
}

test('golden: engine/spreadsheet_model', () => {
  const g = new Golden('engine_spreadsheet_model');
  const r = rng(2502);
  for (let i = 0; i < 250; i++) {
    const { data, infos, a } = randomCase(r);
    g.add('buildSpreadsheetSeries', [data, infos, a], () => {
      const series = buildSpreadsheetSeries(data, infos, fakeSession(a));
      return { series, maxRows: spreadsheetMaxRows(series) };
    });
  }
  // the unit tests' real session: three ragged XY series
  {
    const s = new CalibrationSession(XY_AXES_CONFIG);
    for (const [px, py, value] of [[100, 250, '0'], [400, 250, '10'], [100, 250, '0'], [100, 100, '10']] as const) {
      s.handleCalibrationClick(px, py);
      s.confirmCalibrationValues([value]);
    }
    s.runCalibration();
    [2, 5, 3].forEach((n, si) => {
      if (si > 0) s.addDataset(`Series ${si + 1}`);
      s.setActiveDataset(si);
      for (let k = 0; k < n; k++) s.addDataPoint(100 + k * 30 + 0.37 * k, 250 - k * 15);
    });
    const sess = s as unknown as CalibrationSession<CalibratedAxes>;
    const data = s.getAllDatasetsData();
    const infos = s.getDatasetInfos();
    const a: Answers = {
      axes: { logX: false, logY: false, calib: [[100, 250, '0', '0'], [400, 250, '10', '0'], [100, 250, '0', '0'], [100, 100, '0', '10']] },
      pixelIndices: data.map((d) => sess.getDatumPixelIndices(d.index)),
      errorColumns: data.map((d) => sess.getErrorColumns(d.index)),
      errorRows: data.map((d) => sess.getErrorRows(d.index)),
      roles: data.map((d) => sess.getDataPointRolesFor(d.index)),
      supplied: data.map((d) => sess.getSuppliedDimsFor(d.index)),
      labels: data.map((d) => sess.getPointLabels(d.index)),
      deltas: data.map((d) => sess.getErrorCapDeltas(d.index)),
    };
    g.add('buildSpreadsheetSeries', [data, infos, a], () => {
      const series = buildSpreadsheetSeries(data, infos, sess);
      return { series, maxRows: spreadsheetMaxRows(series) };
    });
  }

  const KINDS = ['xy', 'bar', 'polar', 'ternary', 'map', 'image', ''];
  const PANELS = [undefined, 'bins', 'heatmap', ''];
  for (const kind of KINDS) {
    for (const slots of [false, true]) {
      g.add('showsCategoryColumn', [kind, slots], () => showsCategoryColumn(kind, slots));
      for (const panel of PANELS) {
        g.add('editsValuesInTable', [kind, panel ?? null, slots], () => editsValuesInTable(kind, panel, slots));
        for (const active of [false, true]) {
          for (const derived of [false, true]) {
            g.add('isCellEditable', [kind, panel ?? null, active, derived, slots], () => isCellEditable(kind, panel, active, derived, slots));
          }
        }
      }
    }
    g.add('editsValuesInTableDefault', [kind, null], () => editsValuesInTable(kind, undefined));
  }
  const roles = ['anchor', 'interpolated', null, 'bridged', 'interpolated'] as never;
  for (let row = 0; row < 7; row++) g.add('isDerivedAt', [roles, row], () => isDerivedAt(roles, row));
  g.write();
});
