import { test } from 'vitest';
import { Calibration } from '../../../core/calibration';
import {
  buildCanvasMarkers,
  buildSeriesLines,
  dataPointMarkerId,
  dotRadius,
  radialLabelCentre,
  readingOrdinals,
  runsForPoints,
  SELECTED_DOT_RADIUS,
  type CanvasMarkerInput,
  type OverlaySeries,
  type OverlaySeriesInfo,
} from '../../../engine/canvasOverlays';
import { ALL_AXES_TYPE_CONFIGS, PIE_AXES_CONFIG, SPIDER_AXES_CONFIG, type CalibStepInfo } from '../../../engine/axesTypeConfigs';
import type { CapHandle, PlacedCalibPoint, PointRole } from '../../../engine/calibrationSession';
import { Golden, rng } from './_golden';

/**
 * The canvas overlay's marker and line lists, for seeded session states covering every boolean the hit-testing
 * rules decide (calibrate vs other modes, the ring's closing dot, error-cap linking, dense vs sparse series, roles,
 * shared calibration pixels, dz slots). The state is plain data, so the Rust is fed the same record.
 */
test('golden: engine/canvas_overlays', () => {
  const g = new Golden('engine_canvas_overlays');
  const r = rng(678);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: readonly T[]): T => xs[int(xs.length)]!;

  g.add('SELECTED_DOT_RADIUS', {}, () => SELECTED_DOT_RADIUS);
  for (const role of [null, undefined, 'anchor', 'interpolated', 'bridged', 'shared', 'other']) {
    for (const plainDense of [true, false]) g.add('dotRadius', { role: role ?? null, plainDense }, () => dotRadius(role, plainDense));
  }
  for (const i of [0, 1, 7, 18, 123]) g.add('dataPointMarkerId', { i }, () => dataPointMarkerId(i));

  const capOf = (): CapHandle | null =>
    r() < 0.6
      ? null
      : { role: pick(['upper', 'lower', 'left', 'right'] as const), line: r() < 0.5 ? null : { origin: { x: r() * 100, y: r() * 100 }, direction: { x: 0, y: pick([1, -1]) } } };
  for (let k = 0; k < 60; k++) {
    const caps = r() < 0.15 ? undefined : Array.from({ length: int(12) }, capOf);
    g.add('readingOrdinals', { caps: caps ?? null }, () => {
      const f = readingOrdinals(caps);
      return Array.from({ length: (caps?.length ?? 0) + 3 }, (_, i) => f(i));
    });
  }

  const series = (n: number, denseRun: boolean): { px: number; py: number }[] => {
    const out: { px: number; py: number }[] = [];
    let x = r() * 50, y = r() * 300;
    for (let i = 0; i < n; i++) {
      if (denseRun) {
        x += r() < 0.08 ? 30 + r() * 40 : 1 + r() * 2; // occasional real gap
        y += (r() - 0.5) * 2;
      } else {
        x = r() * 600;
        y = r() * 400;
      }
      out.push({ px: Math.round(x * 4) / 4, py: Math.round(y * 4) / 4 });
    }
    return out;
  };
  for (let k = 0; k < 40; k++) {
    const pts = series(int(30), r() < 0.6);
    g.add('runsForPoints', { pts }, () => runsForPoints(pts));
  }

  // steps to draw: real ones and synthetic ones with slot-three fields
  const realSteps: CalibStepInfo[][] = ALL_AXES_TYPE_CONFIGS.map((c) => [...c.fixedSteps]);
  realSteps.push([
    { key: 'x2', label: 'Cn', color: '#e0a458', prompt: 'p', valueFields: [{ key: 'a', label: 'X', field: 'dx' }, { key: 'b', label: 'C', field: 'dz' }] },
    { key: 'y2', label: 'Rn', color: '#5fb4e0', prompt: 'p', valueFields: [{ key: 'c', label: 'R', field: 'dz' }], labelBelow: true },
    { key: 'spoke1', label: 'Axis 1', color: '#e0a458', prompt: 'p', valueFields: [{ key: 'v', label: 'V', field: 'dx' }, { key: 'n', label: 'N', field: 'dz' }] },
  ]);
  const roleOf = (): PointRole | null => (r() < 0.7 ? null : pick(['anchor', 'interpolated', 'bridged', 'shared'] as const));
  const rgb = (): [number, number, number] => [int(256), int(256), int(256)];

  for (let k = 0; k < 400; k++) {
    const steps = pick(realSteps);
    const placedPoints: Record<string, PlacedCalibPoint> = {};
    const pixels: [number, number][] = [];
    for (const st of steps) {
      if (r() < 0.25) continue;
      const shared = pixels.length > 0 && r() < 0.25;
      const [px, py] = shared ? pick(pixels) : [Math.round(r() * 600), Math.round(r() * 400 * 2) / 2];
      pixels.push([px, py]);
      const nvals = r() < 0.15 ? int(4) : st.valueFields.length;
      placedPoints[st.key] = { px, py, values: Array.from({ length: nvals }, () => pick(['0', '10', '', '2.5', 'Speed', '1e3'])) };
    }
    const nSeries = int(4);
    const activeIndex = nSeries === 0 ? -1 : r() < 0.85 ? int(nSeries) : -1;
    const allDatasetsData: OverlaySeries[] = [];
    const datasetInfos: OverlaySeriesInfo[] = [];
    for (let s = 0; s < nSeries; s++) {
      const color = rgb();
      const pts = series(int(25), r() < 0.5);
      const roles = r() < 0.4 ? pts.map(() => (r() < 0.2 ? undefined : roleOf())) : undefined;
      allDatasetsData.push({ index: s, color, active: s === activeIndex, points: pts, ...(roles ? { roles } : {}) });
      datasetInfos.push({ active: s === activeIndex, color });
    }
    const dataPoints = series(int(25), r() < 0.5);
    const capRoles = r() < 0.4 ? dataPoints.map(capOf) : r() < 0.5 ? undefined : [];
    const input: CanvasMarkerInput = {
      steps,
      placedPoints,
      pendingPixel: r() < 0.3 ? { px: r() * 600, py: r() * 400 } : null,
      pendingPixelColor: pick(['#ff00c8', '#e0a458']),
      dataPoints,
      dataPointRoles: dataPoints.map(roleOf),
      ...(capRoles === undefined ? {} : { capRoles }),
      allDatasetsData,
      datasetInfos,
      fallbackColor: '#ff0000',
      axesKind: pick(['xy', 'bar', 'spider', 'pie', 'polar']),
      isCalibrated: r() < 0.6,
      calibrationCardOpen: r() < 0.5,
      labelAway: r() < 0.3 ? { x: 300, y: 200 } : undefined,
      ringClosingIndex: r() < 0.25 && dataPoints.length ? int(dataPoints.length) : null,
      mode: pick(['calibrate', 'select', 'eraser', 'pan', 'measure', 'error-bars', 'add', 'auto']),
      activeHandleKey: r() < 0.4 && steps.length ? pick(steps).key : null,
      activePointIndex: r() < 0.5 && dataPoints.length ? int(dataPoints.length + 1) : null,
      selectedPointIndices: dataPoints.map((_, i) => i).filter(() => r() < 0.2),
      activeDatasetIndex: activeIndex,
      errorTargetIndex: pick([activeIndex, 0, 1, -1]),
    };
    g.add('buildCanvasMarkers', { ...input, labelAway: input.labelAway ?? null, capRoles: capRoles ?? null }, () => buildCanvasMarkers(input));
    const hasSlots = r() < 0.2;
    g.add('buildSeriesLines', { hasSlots, allDatasetsData, dataPoints, datasetInfos, fallbackColor: '#ff0000' }, () =>
      buildSeriesLines({ hasSlots, allDatasetsData, dataPoints, datasetInfos, fallbackColor: '#ff0000' })
    );
  }

  // radialLabelCentre on real pie and spider axes, and the kinds that have none
  for (let k = 0; k < 20; k++) {
    const cx = 200 + r() * 200, cy = 150 + r() * 200;
    const pie = new Calibration(2);
    const piePts: [number, number][] = [0, 2, 4].map((a) => [cx + 100 * Math.cos(a), cy + 100 * Math.sin(a)]);
    for (const [x, y] of piePts) pie.addPoint(x, y, '', '');
    const pieAxes = PIE_AXES_CONFIG.buildAxes(pie, { options: {}, globalValues: { total: '100', sweep: '360' }, imageHeight: 0 });
    const spider = new Calibration(3);
    const spiderPts: [number, number, string, string, string][] = [[cx, cy, '', '0', ''], [cx, cy - 100, '10', '', 'A'], [cx + 90, cy + 50, '10', '', 'B'], [cx - 90, cy + 50, '10', '', 'C']];
    for (const [x, y, dx, dy, dz] of spiderPts) spider.addPoint(x, y, dx, dy, dz);
    const spiderAxes = SPIDER_AXES_CONFIG.buildAxes(spider, { options: {}, globalValues: {}, imageHeight: 0 });
    if ('error' in pieAxes || 'error' in spiderAxes) throw new Error('fixture did not calibrate');
    for (const kind of ['pie', 'spider', 'xy']) {
      for (const which of ['pie', 'spider', 'none']) {
        const axes = which === 'pie' ? pieAxes.axes : which === 'spider' ? spiderAxes.axes : null;
        g.add('radialLabelCentre', { kind, which, piePts, spiderPts }, () => radialLabelCentre(kind, axes));
      }
    }
  }
  g.write();
});
