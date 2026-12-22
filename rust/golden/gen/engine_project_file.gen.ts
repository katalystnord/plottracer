import { test, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import {
  serializeProject,
  deserializeProject,
  serializeMultiFigureProject,
  deserializeMultiFigureProject,
  isMultiFigureProject,
  type DeserializedProject,
} from '../../../engine/projectFile';
import { Golden, rng } from './_golden';

/**
 * engine/projectFile.ts. Every read records what the loader decided (config id, notices, the measurement, scale,
 * provenance and stamp layers) and the project written back from it through serializeProject, compared byte for
 * byte, so the model that was read is checked through the writer. Inputs: seeded version 4 plot data under
 * declared graph types (bars that float or sit on a declared baseline, candlestick and box plot slots, orphaned
 * marks, interpolated points with and without anchors, series bound to other axes), seeded measurement, scale,
 * provenance and stamp layers both valid and damaged, envelope refusals, and multi-figure projects. Run with TZ=UTC.
 */
const NOW = Date.UTC(2024, 2, 5, 12);

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Raw = any;

function sessionOf(p: { axes: unknown; categoryAxis: unknown; heatmapLayer: unknown; notDataRegions: unknown; dataArea: unknown; datasets: unknown } | null): never {
  return {
    getAxes: () => (p ? p.axes : null),
    getCategoryAxis: () => p!.categoryAxis,
    getHeatmapLayer: () => p!.heatmapLayer,
    getNotDataRegions: () => p!.notDataRegions,
    getDataArea: () => p!.dataArea,
    getDatasets: () => p!.datasets,
  } as never;
}

function writtenBack(res: DeserializedProject): unknown {
  const out = serializeProject(
    sessionOf(res),
    res.imageDataURL,
    res.imageFileName,
    { measurements: res.measurements, scale: res.measureScale },
    res.provenance,
    undefined,
    { appVersion: res.appVersion, savedAt: res.savedAt }
  );
  return 'error' in out ? out : JSON.stringify(out);
}

function describe(res: ReturnType<typeof deserializeProject>): unknown {
  if ('error' in res) return res;
  return {
    configId: res.configId,
    notice: res.notice ?? null,
    datasets: res.datasets.length,
    imageDataURL: res.imageDataURL,
    imageFileName: res.imageFileName ?? null,
    measurements: res.measurements,
    measureScale: res.measureScale,
    provenance: res.provenance,
    appVersion: res.appVersion ?? null,
    savedAt: res.savedAt ?? null,
    text: writtenBack(res),
  };
}

function describeMulti(res: ReturnType<typeof deserializeMultiFigureProject>): unknown {
  if ('error' in res) return res;
  return {
    figures: res.figures.map((f) => ({ name: f.name, figure: describe(f) })),
    activeFigure: res.activeFigure,
    appVersion: res.appVersion ?? null,
    savedAt: res.savedAt ?? null,
  };
}

test('golden: engine/project_file', () => {
  if (process.env.TZ !== 'UTC') throw new Error('run with TZ=UTC');
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  try {
    const g = new Golden('engine_project_file');
    const r = rng(2505);
    const int = (n: number) => Math.floor(r() * n);
    const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;
    const chance = (p: number) => r() < p;
    const GRAPH_TYPES = ['bar', 'span', 'stacked', 'candlestick', 'boxplot', 'histogram', 'categorical', 'heatmap', 'contour', 'xy', 'polar', 'pie', 'nope', ''];

    const axesEntry = (type: string, name: string): Raw => {
      const e: Raw = { name, type };
      const pts: unknown[] = [];
      const P = (px: number, py: number, dx: unknown, dy: unknown, dz: unknown = null) => pts.push({ px, py, dx, dy, dz });
      switch (type) {
        case 'XYAxes':
          P(100, 500, '0', ''); P(500, 500, String(20 + int(50)), ''); P(100, 500, '', '0'); P(100, 200, '', String(1 + int(9)));
          break;
        case 'BarAxes':
          P(100, 500, 0, '0'); P(100, 200, 0, '100');
          if (chance(0.7)) e.hasBaseline = true;
          if (chance(0.7)) e.baselineValue = pick([0, 0, 10]);
          if (chance(0.25)) e.isStacked = true;
          if (chance(0.2)) e.isRotated = true;
          break;
        case 'PolarAxes':
          P(300, 300, 0, 0); P(420, 300, 10, 0); P(300, 220, 5, 90); e.isDegrees = true;
          break;
        case 'TernaryAxes':
          P(100, 500, 0, 0, 'Sand'); P(500, 500, 0, 0); P(300, 154, 0, 0);
          break;
        case 'MapAxes':
          P(100, 500, 0, 0); P(300, 500, 0, 0); e.scaleLength = 200; e.unitString = 'km';
          break;
        case 'SpiderAxes':
          P(300, 300, '', '');
          for (let k = 0; k < 4; k++) P(300 + 200 * Math.cos((Math.PI * k) / 2), 300 - 200 * Math.sin((Math.PI * k) / 2), String(10 + k), '0', `S${k}`);
          break;
        case 'PieAxes':
          for (let k = 0; k < 4; k++) P(300 + 150 * Math.cos(k * 1.3), 300 + 150 * Math.sin(k * 1.3), '', '');
          break;
        case 'CircularChartRecorderAxes':
          P(200, 200, '2024/01/01 00:00', '1'); P(400, 200, '', ''); P(300, 100, '', '10'); P(200, 400, '', ''); P(400, 400, '', '');
          e.startTime = '2024/01/01 00:00'; e.rotationTime = 'week'; e.rotationDirection = 'clockwise';
          break;
      }
      if (type !== 'ImageAxes') e.calibrationPoints = pts;
      if (chance(0.75)) e.metadata = { graphType: pick(GRAPH_TYPES), ...(chance(0.3) ? { note: 'n' } : {}) };
      else if (chance(0.2)) e.metadata = { graphType: pick<unknown>([7, null]) };
      return e;
    };

    const SLOTS: string[][] = [
      ['Min', 'Max'], ['Value', 'Upper', 'Lower'], ['Low', 'Open', 'Close', 'High'], [' low', 'OPEN', 'close ', 'High'],
      ['Whisker Lo', 'Q1', 'Median', 'Q3', 'Whisker Hi'], ['Low', 'Open', 'Close'], ['Value'],
    ];
    const datasetEntry = (axesName: unknown, bar: boolean): Raw => {
      const e: Raw = { name: pick(['Series 1', 'stress', 'é ü']) };
      if (axesName !== undefined) e.axesName = axesName;
      e.colorRGB = [200, 0, 0, 255];
      const slots = chance(bar ? 0.85 : 0.4) ? pick(bar ? [SLOTS[0]!, SLOTS[0]!, SLOTS[1]!, SLOTS[2]!, SLOTS[4]!] : SLOTS) : null;
      if (slots) e.groupNames = slots;
      if (chance(0.3)) e.metadataKeys = ['label', 'role'];
      const data: Raw[] = [];
      const roleMix = chance(0.3);
      if (slots) {
        const tuples = int(5);
        const floating = chance(0.6);
        for (let t = 0; t < tuples; t++) {
          for (let s = 0; s < slots.length; s++) {
            if (chance(0.1)) continue;
            const onBase = !floating && s === 0 && chance(0.7);
            const py = onBase ? 500 : 480 - int(250);
            data.push({ x: 120 + 60 * t, y: py, tuple: t, group: s });
          }
        }
        if (chance(0.25)) data.push({ x: 50, y: 50 }); // a mark filed under no datum
      } else {
        const n = int(7);
        for (let i = 0; i < n; i++) {
          const p: Raw = { x: Math.round(r() * 8000) / 10, y: Math.round(r() * 6000) / 10 };
          if (roleMix) p.metadata = pick<unknown>([{ role: 'anchor' }, { role: 'interpolated' }, { role: 'interpolated', label: 'L' }, { label: 'x' }]);
          data.push(p);
        }
      }
      e.data = data;
      return e;
    };

    const MEASUREMENTS: unknown[] = [
      { id: 'm1', tool: 'distance', points: [{ x: 1, y: 2 }, { x: 30, y: 40 }], label: '5 mm', labelAt: { x: 10, y: 10 } },
      { id: 'm2', tool: 'angle', points: [{ x: 1, y: 2 }, { x: 3, y: 4 }, { x: 5, y: 1 }], label: '30°', labelAt: { x: 3, y: 3 }, rgb: [10, 20, 30] },
      { id: 'm3', tool: 'area', points: [{ x: 1, y: 2 }, { x: 3, y: 4 }, { x: 5, y: 1 }], closed: true, rgb: [10, 256, 30], extra: { k: 1 } },
      { id: 'm4', tool: 'slope', points: [{ x: 1, y: 2 }, { x: 3, y: 4 }], labelAt: null, label: 7 },
      { id: 'm5', tool: 'colour', points: [{ x: 1, y: 2 }], rgb: [1, 2], z: 1, '3': 'n', a: 0 },
      { id: 'm6', tool: 'volume', points: [{ x: 1, y: 2 }] },
      { id: '', tool: 'distance', points: [{ x: 1, y: 2 }] },
      { id: 'm8', tool: 'distance', points: [] },
      { id: 'm9', tool: 'distance', points: [{ x: 1, y: '2' }] },
      { tool: 'distance', points: [{ x: 1, y: 2 }] },
      { id: 'm11', tool: 'distance', points: [{ x: 1, y: 2 }, null] },
      { id: 'm12', tool: 'area', points: [{ x: -1, y: 2.5 }, { x: 3, y: 4 }], labelAt: { x: 'a', y: 1 }, rgb: [0, 0, 255] },
      null, 'm', 5, [1],
    ];
    const SCALES: unknown[] = [undefined, null, { unitPerPx: 0.5, unit: 'mm' }, { unitPerPx: 2 }, { unitPerPx: 0, unit: 'mm' }, { unitPerPx: -1 }, { unitPerPx: '1', unit: 'mm' }, { unitPerPx: 1e-3, unit: 7 }, 'x'];
    const PROVENANCES: unknown[] = [
      undefined, null, 'p', [],
      { source: { name: 'paper.pdf', page: 3, pageTransform: [1, 0, 0, 1, 10, 20] } },
      { source: { name: 'a.png' } },
      { source: { page: 2, pageTransform: [1, 0, 0, 1] } },
      { source: { pageTransform: [1, 0, 0, 1, 0, 0] } },
      { source: { name: 5, page: '2' }, edits: [] },
      { edits: [{ kind: 'crop', fromWidth: 800, fromHeight: 600, rect: { x: 10, y: 20, width: 300, height: 200 }, note: 'kept' }, { kind: 'rotate-cw', fromWidth: 300, fromHeight: 200 }, { kind: 'rotate', fromWidth: 300, fromHeight: 200, deg: 2.5 }, { kind: 'rotate', fromWidth: 300, fromHeight: 200 }, { kind: 'flip-h', fromWidth: 1 }, { kind: 'shear' }, null, { kind: 'crop', fromWidth: 8, fromHeight: 6, rect: { x: 1, y: 2, width: 3 } }] },
      { crops: [{ fromWidth: 800, fromHeight: 600, rect: { x: 10, y: 20, width: 300, height: 200, z: 1 }, extra: 1 }, { fromWidth: 'a', fromHeight: 1, rect: {} }] },
      { crops: [{ fromWidth: 8, fromHeight: 6, rect: [1, 2, 3, 4] }] },
      { edits: 'none', crops: [{ fromWidth: 8, fromHeight: 6, rect: { x: 0, y: 0, width: 1, height: 1 } }] },
      { source: { name: 'doc.pdf', page: 1 }, edits: [{ kind: 'flip-v', fromWidth: 10, fromHeight: 20 }] },
    ];

    const plotDataOf = (): { plotData: Raw; types: string[] } => {
      const type = pick(['XYAxes', 'BarAxes', 'BarAxes', 'BarAxes', 'PolarAxes', 'TernaryAxes', 'MapAxes', 'SpiderAxes', 'PieAxes', 'CircularChartRecorderAxes']);
      const axes = [axesEntry(type, 'Main')];
      if (chance(0.15)) axes.push(axesEntry(pick(['XYAxes', 'BarAxes']), 'Other'));
      const bar = type === 'BarAxes';
      const datasets = Array.from({ length: chance(0.05) ? 0 : 1 + int(3) }, () =>
        datasetEntry(axes.length > 1 && chance(0.4) ? 'Other' : chance(0.9) ? 'Main' : undefined, bar)
      );
      const pd: Raw = { version: [4, 2], axesColl: axes, datasetColl: datasets, measurementColl: [] };
      if (chance(0.2)) pd.categoryAxisColl = [{ name: 'Category', categories: ['A', 'B'], geometry: { edges: [{ x: 100, y: 500 }, { x: 500, y: 500 }] } }];
      if (chance(0.15)) pd.notDataRegions = [{ x: 1, y: 2, width: 30, height: 40, kind: 'legend' }];
      if (chance(0.15)) pd.dataArea = { x: 10, y: 20, width: 300, height: 200 };
      return { plotData: pd, types: axes.map((a) => a.type) };
    };

    const projectOf = (): Raw => {
      const p: Raw = { plotTracerProject: 1, image: { dataURL: pick(['data:image/png;base64,iVBORw0KGgo=', 'data:image/jpeg;base64,/9j/4AAQ']) }, plotData: plotDataOf().plotData };
      if (chance(0.4)) p.image.fileName = pick(['fig.png', '', 'Ω.jpg']);
      if (chance(0.5)) p.measurements = Array.from({ length: int(5) }, () => pick(MEASUREMENTS));
      else if (chance(0.1)) p.measurements = pick<unknown>([null, 'm', {}]);
      const scale = pick(SCALES);
      if (scale !== undefined) p.measureScale = scale;
      const prov = pick(PROVENANCES);
      if (prov !== undefined) p.provenance = prov;
      if (chance(0.4)) p.appVersion = pick<unknown>(['2.9.0', '', 3]);
      if (chance(0.4)) p.savedAt = pick<unknown>(['2026-12-21T10:00:00.000Z', '', null]);
      if (chance(0.1)) p.extra = { kept: true };
      return p;
    };

    const fixtures: Raw[] = [
      null, 5, 'x', [], {},
      { plotTracerProject: 2, image: { dataURL: 'd' }, plotData: {} },
      { plotTracerProject: 1, image: { dataURL: '' }, plotData: {} },
      { plotTracerProject: 1, image: {}, plotData: {} },
      { plotTracerProject: 1, image: { dataURL: 'd' }, plotData: 0 },
      { plotTracerProject: 1, image: { dataURL: 'd' }, plotData: {} },
      { plotTracerProject: 1, image: { dataURL: 'd' }, plotData: 'abc' },
      { plotTracerProject: 1, image: { dataURL: 'd' }, plotData: { axesColl: [] } },
      { plotTracerProject: 1, image: { dataURL: 'd' }, plotData: { axesColl: [{ type: 'ImageAxes' }] } },
      { plotTracerProject: 1, image: { dataURL: 'd' }, plotData: { axesColl: [{ type: 7 }] } },
      { plotTracerProject: 1, image: { dataURL: 'd' }, plotData: { axesColl: [{ type: '' }] } },
      { plotTracerProject: 1, image: { dataURL: 'd' }, plotData: { axesColl: { '0': { type: 'LineAxes' } } } },
      { plotTracerProject: 1, image: { dataURL: 'd' }, plotData: { axesColl: [{ type: 'XYAxes' }] } },
      { plotTracerProject: 1, image: { dataURL: 'd' }, plotData: { version: [3, 0], axesColl: [{ type: 'XYAxes' }] } },
      { plotTracerProject: 1, image: { dataURL: 'd' }, plotData: { version: [4, 2], axesColl: [axesEntry('XYAxes', 'A')], datasetColl: [] } },
    ];
    for (const raw of fixtures) {
      g.add('deserializeProject', [raw, NOW], () => describe(deserializeProject(raw)));
      g.add('isMultiFigureProject', [raw], () => isMultiFigureProject(raw));
    }
    const real = JSON.parse(readFileSync('core/__tests__/fixtures/real-project.json', 'utf8'));
    const wrapped = { plotTracerProject: 1, image: { dataURL: 'data:image/png;base64,AA==' }, plotData: real };
    g.add('deserializeProject', [wrapped, NOW], () => describe(deserializeProject(wrapped)));

    for (let i = 0; i < 400; i++) {
      const raw = projectOf();
      g.add('deserializeProject', [raw, NOW], () => describe(deserializeProject(raw)));
    }

    // serializeProject with layers and stamps the loader would not produce
    for (let i = 0; i < 60; i++) {
      const raw = projectOf();
      const base = deserializeProject(raw);
      if ('error' in base) continue;
      const measures = chance(0.8) ? { measurements: chance(0.3) ? [] : base.measurements.length ? base.measurements : [MEASUREMENTS[0]], scale: chance(0.5) ? { unitPerPx: 0.25, unit: 'µm' } : null } : undefined;
      const provenance = chance(0.7) ? pick<unknown>([{}, { source: {} }, { source: { name: 'x.pdf' } }, { source: { page: 0 } }, { edits: [] }, { edits: [{ kind: 'flip-h', fromWidth: 1, fromHeight: 2 }] }, { source: {}, edits: [{ kind: 'rotate', fromWidth: 1, fromHeight: 2, deg: 90 }] }]) : undefined;
      const stamp = chance(0.7) ? pick<unknown>([{}, { appVersion: '3.0.0' }, { savedAt: '2026-12-22T00:00:00.000Z' }, { appVersion: '', savedAt: '' }, { appVersion: '1', savedAt: '2' }]) : undefined;
      const fileName = pick<unknown>([undefined, '', 'f.png']);
      const uncalibrated = chance(0.08);
      const input = [raw, NOW, fileName ?? null, measures ?? null, provenance ?? null, stamp ?? null, uncalibrated];
      g.add('serializeProject', input, () => {
        const out = serializeProject(sessionOf(uncalibrated ? null : base), 'data:image/png;base64,QQ==', fileName as string | undefined, measures as never, provenance as never, undefined, stamp as never);
        return 'error' in out ? out : JSON.stringify(out);
      });
    }

    // multi-figure
    const multiFixtures: Raw[] = [
      null, {}, { plotTracerProject: 1, figures: [] }, { plotTracerProject: 1, figures: 'x' }, { plotTracerProject: 2, figures: [{}] },
      { plotTracerProject: 1, figures: [{ name: 'Bad', image: { dataURL: 'd' }, plotData: {} }] },
      { plotTracerProject: 1, figures: [{ image: { dataURL: 'd' }, plotData: { axesColl: [{ type: 'Nope' }] } }] },
    ];
    for (let i = 0; i < 80; i++) {
      const n = 1 + int(3);
      const figures = Array.from({ length: n }, () => {
        const p = projectOf();
        const f: Raw = { image: p.image, plotData: p.plotData };
        if (chance(0.8)) f.name = pick<unknown>(['Figure 2', '', 'Fig. 3b', 4]);
        for (const k of ['measurements', 'measureScale', 'provenance']) if (k in p) f[k] = p[k];
        return f;
      });
      const m: Raw = { plotTracerProject: 1, figures, activeFigure: pick<unknown>([0, 1, 2, -1, 5, '1', null, undefined]) };
      if (m.activeFigure === undefined) delete m.activeFigure;
      if (chance(0.3)) m.appVersion = '2.9.1';
      if (chance(0.3)) m.savedAt = pick(['2026-12-21T10:00:00.000Z', '']);
      multiFixtures.push(m);
    }
    for (const raw of multiFixtures) {
      g.add('isMultiFigureProject', [raw], () => isMultiFigureProject(raw));
      g.add('deserializeMultiFigureProject', [raw, NOW], () => describeMulti(deserializeMultiFigureProject(raw)));
      const res = raw ? deserializeMultiFigureProject(raw) : { error: '' };
      if ('error' in res) continue;
      const active = pick([0, 1, 2, -1, 9]);
      const stamp = pick<unknown>([undefined, { appVersion: '3.0' }, { savedAt: 'now', appVersion: '' }]);
      const unc = res.figures.length > 1 && chance(0.15);
      g.add('serializeMultiFigureProject', [raw, NOW, active, stamp ?? null, unc], () => {
        const out = serializeMultiFigureProject(
          res.figures.map((f, i) => ({
            name: f.name,
            session: sessionOf(unc && i === 1 ? null : f),
            imageDataURL: f.imageDataURL,
            imageFileName: f.imageFileName,
            measures: { measurements: f.measurements, scale: f.measureScale },
            provenance: f.provenance,
          })),
          active,
          undefined,
          stamp as never
        );
        return 'error' in out ? out : JSON.stringify(out);
      });
    }
    g.add('serializeMultiFigureProject', [{ figures: [] }, NOW, 0, null, false], () => serializeMultiFigureProject([], 0));
    g.write();
  } finally {
    vi.useRealTimers();
  }
});
