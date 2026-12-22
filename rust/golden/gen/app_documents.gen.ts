import { test, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { CalibrationSession } from '../../../engine/calibrationSession';
import { ALL_AXES_TYPE_CONFIGS } from '../../../engine/axesTypeConfigs';
import { deserializeProject, serializeProject } from '../../../engine/projectFile';
import { Golden } from './_golden';

/**
 * Open a project and save it again, as `loadCalibratedFigure` and `saveProject` in ui/src/Workspace.tsx do it: the
 * file is read, put into a fresh session, and the session is written. Inputs are engine_project_file's readable
 * projects. A measurement's label goes out as it came in (`toSerializedMeasurements`), although the app derives what
 * it shows and never reads the stored one.
 */
test('app_documents', () => {
  vi.useFakeTimers();
  vi.setSystemTime(Date.UTC(2024, 2, 5, 12, 30, 17));
  const from = JSON.parse(readFileSync(path.resolve(__dirname, '../data/engine_project_file.json'), 'utf8'));
  const g = new Golden('app_documents');
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  for (const c of from.cases as any[]) {
    if (c.fn !== 'deserializeProject' || c.output?.text === undefined) continue;
    const p = deserializeProject(c.input[0]);
    if ('error' in p) continue;
    const s = new CalibrationSession(ALL_AXES_TYPE_CONFIGS.find((k) => k.id === p.configId)!);
    s.loadCalibrated(p.axes, p.datasets, p.categoryAxis, p.heatmapLayer, p.notDataRegions, p.dataArea);
    const measurements = p.measurements.map((m) => ({
      id: m.id,
      tool: m.tool,
      points: m.points,
      closed: m.closed,
      label: m.label,
      labelAt: m.labelAt,
      ...(m.rgb ? { rgb: m.rgb } : {}),
    }));
    g.add('openAndSave', [c.input[0]], () => {
      const out = serializeProject(s, p.imageDataURL, p.imageFileName, { measurements, scale: p.measureScale }, p.provenance);
      return 'error' in out ? out : JSON.stringify(out);
    });
  }
  g.write();
  vi.useRealTimers();
});
