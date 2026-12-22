import { test, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import { PlotData, type AnyAxes, type AnyMeasurement, type DocumentMetadata } from '../../../core/plotData';
import { axesFlags, axesTypeName, calibrationPointsOf, axesFromEntry } from '../../../core/plotDataAxes';
import { readHeatmapLayer, readNotDataRegions, readDataArea } from '../../../core/plotDataLayers';
import { DistanceMeasurement, AngleMeasurement, AreaMeasurement } from '../../../core/connectedPoints';
import type { SerializedAxesData } from '../../../core/plotDataFormat';
import { Golden, rng } from './_golden';

/**
 * The project file: PlotData.deserialize (the version 3 and version 4 readers), PlotData.serialize (the writer)
 * and the relationship layer, which together are core/plotData.ts, plotDataWrite.ts, plotDataReadV3.ts and
 * plotDataReadV4.ts. Every case records the model as read (a summary of everything observable through the
 * accessors), the written text (`JSON.stringify(serialize(doc))`, compared byte for byte), and the same again
 * after reading that text back, so a round trip is checked too.
 *
 * Inputs: the repository's project fixtures (WebPlotDigitizer 3.x and 4.x files), seeded version 4 and version 3
 * projects with damaged fields, envelope edge cases, and seeded edit sequences (deletes, rebinds, measurements that
 * auto-attach, layers) applied to a read project before it is written with a seeded document metadata.
 *
 * Damaged-file cases the Rust model types cannot hold (a non-text name, category, slot name or metadata key, a
 * non-list connection, scalar point metadata, non-object dataset metadata) are not generated; the Rust modules list
 * them as deviations. Run with TZ=UTC: bare-time calibration values land on NOW's date.
 */
const NOW = Date.UTC(2024, 2, 5, 12);
const PROBES: [number, number][] = [[0, 0], [123.5, 456.25], [400, 300]];

const roundTrip = (v: unknown): unknown => (v === undefined ? undefined : JSON.parse(JSON.stringify(v)));

function axesSummary(ax: AnyAxes): unknown {
  return {
    type: axesTypeName(ax),
    name: ax.name,
    flags: axesFlags(ax),
    cal: calibrationPointsOf(ax),
    metadata: ax.getMetadata(),
    calibrated: ax.isCalibrated(),
    probes: PROBES.map(([x, y]) => ax.pixelToData(x, y)),
  };
}

function kindOf(m: AnyMeasurement): string {
  return m instanceof DistanceMeasurement ? 'Distance' : m instanceof AngleMeasurement ? 'Angle' : 'Area';
}

function summarize(pd: PlotData, result: unknown): unknown {
  const axes = pd.getAxesColl();
  const dss = pd.getDatasets();
  const mss = pd.getMeasurementColl();
  const cats = pd.getCategoryAxisColl();
  const ref = <T,>(list: T[], x: T | null | undefined) => (x === undefined ? undefined : x === null ? null : list.indexOf(x));
  const member = (x: unknown) => {
    const a = axes.indexOf(x as AnyAxes);
    if (a >= 0) return ['axes', a];
    const d = dss.indexOf(x as never);
    if (d >= 0) return ['dataset', d];
    return ['measurement', mss.indexOf(x as AnyMeasurement)];
  };
  const docSummary = (doc: DocumentMetadata) => {
    const out: Record<string, unknown> = {};
    for (const where of ['file', 'page'] as const) {
      const g = doc[where];
      if (!g) continue;
      const gs: Record<string, unknown> = {};
      for (const group of ['axes', 'datasets', 'measurements'] as const) {
        const lists = g[group];
        if (!lists) continue;
        gs[group] = Object.fromEntries(Object.entries(lists).map(([k, v]) => [k, v.map(member)]));
      }
      out[where] = gs;
    }
    if ('misc' in doc) out['misc'] = doc.misc;
    return out;
  };
  return {
    result: result === false || result === true ? result : docSummary(result as DocumentMetadata),
    axes: axes.map(axesSummary),
    datasets: dss.map((ds) => ({
      name: ds.name,
      color: ds.colorRGB.serialize(),
      keys: ds.getMetadataKeys(),
      pixels: ds.getAllPixels().map((p) => ({ x: p.x, y: p.y, metadata: roundTrip(p.metadata) })),
      slots: ds.getSlotNames(),
      tuples: roundTrip(ds.getAllTuples()),
      metadata: ds.getMetadata(),
      axes: ref(axes, pd.getAxesForDataset(ds)),
      category: ref(cats, pd.getCategoryAxisForDataset(ds)),
      auto: pd.getAutoDetectionDataForDataset(ds),
    })),
    measurements: mss.map((m) => ({
      kind: kindOf(m),
      data: roundTrip(Array.from({ length: m.connectionCount() }, (_, i) => m.getConnectionAt(i))),
      axes: ref(axes, pd.getAxesForMeasurement(m)),
    })),
    categoryAxes: cats.map((c) => ({
      name: c.name,
      categories: c.getCategories(),
      edges: c.getAxisEdges(),
      convention: c.getConvention(),
      clicked: c.getClicked(),
      ticks: c.getTickParams(),
      adjusted: c.hasAdjustments(),
      countDeclared: c.hasDeclaredCount(),
      marked: c.categoriesMarked(),
    })),
    heatmap: pd.getHeatmapLayer(),
    regions: pd.getNotDataRegions(),
    area: pd.getDataArea(),
  };
}

function written(pd: PlotData, doc?: unknown): unknown {
  try {
    return JSON.stringify(pd.serialize(doc as DocumentMetadata));
  } catch (e) {
    return { __throws__: e instanceof Error ? e.message : String(e) };
  }
}

/** Read, summarize, write; then read the written text back and do it again. */
function readAndWrite(project: unknown): unknown {
  const pd = new PlotData();
  const result = pd.deserialize(project as never);
  const first = { model: summarize(pd, result), text: written(pd) };
  if (typeof first.text !== 'string') return { first };
  const again = new PlotData();
  const result2 = again.deserialize(JSON.parse(first.text));
  return { first, again: { model: summarize(again, result2), text: written(again) } };
}

test('golden: model/plot_data', () => {
  if (process.env.TZ !== 'UTC') throw new Error('run with TZ=UTC');
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  try {
    const g = new Golden('plot_data');
    for (const f of [
      'core/__tests__/fixtures/real-project.json',
      'engine/__tests__/fixtures/wpd/wpd4.json',
      'engine/__tests__/fixtures/wpd/wpd4_2_with_masks.json',
      'engine/__tests__/fixtures/wpd/wpd3_xy.json',
      'engine/__tests__/fixtures/wpd/wpd3_bar.json',
    ]) {
      const project = JSON.parse(readFileSync(f, 'utf8'));
      g.add('read', { project, now: NOW, path: f }, () => readAndWrite(project));
    }

    const r = rng(31337);
    const int = (n: number) => Math.floor(r() * n);
    const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;
    const chance = (p: number) => r() < p;
    const maybe = (o: Record<string, unknown>, k: string, v: () => unknown, p = 0.85) => {
      if (r() < p) o[k] = v();
    };
    const anyJson = (): unknown =>
      pick<unknown>([null, 0, 7, -1.5, '', 'x', true, false, [], [1, 'a'], {}, { z: 1, a: 2 }, { '10': 'b', '2': 'a', k: [null] }]);
    const AXES_NAMES = ['Axes A', 'Axes B', 'XY', 'Ω', ''];

    const axesEntry = (): Record<string, unknown> => {
      const type = chance(0.04) ? pick<unknown>(['LineAxes', 7]) : pick(['XYAxes', 'XYAxes', 'BarAxes', 'BarAxes', 'PolarAxes', 'TernaryAxes', 'MapAxes', 'MapAxes', 'SpiderAxes', 'PieAxes', 'ImageAxes', 'ImageAxes', 'CircularChartRecorderAxes']);
      const e: Record<string, unknown> = { name: pick(AXES_NAMES), type };
      const pts: unknown[] = [];
      const P = (px: number, py: number, dx: unknown, dy: unknown, dz: unknown = null) => pts.push({ px, py, dx, dy, dz });
      const x0 = 50 + int(100), y0 = 400 + int(100);
      switch (type) {
        case 'XYAxes':
          P(x0, y0, String(int(10)), ''); P(x0 + 300, y0, String(20 + int(50)), ''); P(x0, y0, '', '0'); P(x0, y0 - 300, '', String(1 + int(9)));
          maybe(e, 'isLogX', () => chance(0.2)); maybe(e, 'isLogY', () => chance(0.2)); maybe(e, 'noRotation', () => chance(0.5));
          break;
        case 'BarAxes':
          P(x0, y0, 0, '0'); P(x0, y0 - 300, 0, String(10 + int(90)));
          maybe(e, 'isLog', () => false); maybe(e, 'isRotated', () => chance(0.3));
          maybe(e, 'hasBaseline', () => pick<unknown>([true, false, null]), 0.5); maybe(e, 'baselineValue', () => pick<unknown>([0, 5, '2']), 0.5);
          maybe(e, 'isStacked', () => chance(0.5), 0.5); maybe(e, 'candlesFlipped', () => chance(0.5), 0.5);
          break;
        case 'PolarAxes':
          P(300, 300, 0, 0); P(420, 300, 10, 0); P(300, 220, 5, 90);
          maybe(e, 'isDegrees', () => chance(0.7)); maybe(e, 'isClockwise', () => chance(0.3)); maybe(e, 'isCircular', () => chance(0.5), 0.4);
          break;
        case 'TernaryAxes':
          P(100, 500, 0, 0, 'Sand'); P(500, 500, 0, 0); P(300, 154, 0, 0);
          maybe(e, 'isRange100', () => chance(0.5));
          break;
        case 'MapAxes':
          P(x0, y0, 0, 0); P(x0 + 200, y0, 0, 0);
          maybe(e, 'scaleLength', () => pick<unknown>([200, '50', 0])); maybe(e, 'unitString', () => pick(['km', 'mm']));
          maybe(e, 'originLocation', () => pick(['top-left', 'bottom-left']), 0.5); maybe(e, 'imageHeight', () => pick<unknown>([800, '600']), 0.5);
          break;
        case 'SpiderAxes': {
          P(300, 300, '', '');
          const n = 3 + int(3);
          for (let k = 0; k < n; k++) P(300 + 200 * Math.cos((2 * Math.PI * k) / n), 300 - 200 * Math.sin((2 * Math.PI * k) / n), String(10 + k), '0', `S${k}`);
          break;
        }
        case 'PieAxes':
          for (let k = 0; k < 4; k++) P(300 + 150 * Math.cos(k * 1.3), 300 + 150 * Math.sin(k * 1.3), '', '');
          if (chance(0.5)) e['metadata'] = { pieTotal: pick(['100', '40']), pieSweep: '360', pieTilted: 'false' };
          break;
        case 'CircularChartRecorderAxes':
          P(200, 200, '2024/01/01 00:00', '1'); P(400, 200, '', ''); P(300, 100, '', '10'); P(200, 400, '', ''); P(400, 400, '', '');
          maybe(e, 'startTime', () => pick<unknown>(['2024/01/01 00:00', null])); maybe(e, 'rotationTime', () => pick(['week', 'day']));
          maybe(e, 'rotationDirection', () => pick(['clockwise', 'anticlockwise']));
          break;
      }
      if (type !== 'ImageAxes') e['calibrationPoints'] = pts;
      if (chance(0.2) && type !== 'PieAxes') e['metadata'] = pick<unknown>([{}, { note: 'n', a: 1 }, { '1': 1, b: 2, '0': 0 }]);
      if (chance(0.2)) e['file'] = pick<unknown>([0, 1, 'f.png', null]);
      if (chance(0.15)) e['page'] = pick<unknown>([1, 2, '3']);
      return e;
    };

    const datasetEntry = (axesNames: string[], catNames: string[]): Record<string, unknown> => {
      const e: Record<string, unknown> = { name: pick(['Series 1', 'stress', 'Default Dataset', 'é ü', '']) };
      maybe(e, 'axesName', () => (chance(0.85) && axesNames.length ? pick(axesNames) : pick<unknown>(['nope', 3, null])), 0.95);
      maybe(e, 'colorRGB', () => pick<unknown>([[200, 0, 0, 255], [10, 20, 30, 0], [1.5, 2, 3], [255, '0', 0, 255], [1, 2], null, 'red', [0, 0, 0, 255]]), 0.9);
      const keyed = chance(0.5);
      const keys = keyed ? pick([['label'], ['label', 'overrides'], ['categoryIndex'], []]) : null;
      if (keys) e['metadataKeys'] = keys;
      else if (chance(0.3)) e['metadataKeys'] = null;
      const slots = chance(0.4) ? pick([['Value', 'Upper', 'Lower'], ['Min', 'Max'], ['Value']]) : null;
      if (slots) e['groupNames'] = slots;
      else if (chance(0.05)) e['groupNames'] = null;
      if (chance(0.25)) e['metadata'] = pick<unknown>([{}, { pieTotal: 50 }, { zeta: [1], alpha: 'a', '7': null }]);
      if (chance(0.02)) e['data'] = pick<unknown>([null, 'abc', {}]);
      else {
        const n = int(9);
        const data: unknown[] = [];
        for (let i = 0; i < n; i++) {
          const p: Record<string, unknown> = {};
          p['x'] = chance(0.94) ? Math.round(r() * 8000) / 10 : pick<unknown>([null, '12', undefined]);
          p['y'] = chance(0.94) ? Math.round(r() * 6000) / 10 : pick<unknown>([null, '12']);
          if (p['x'] === undefined) delete p['x'];
          if (chance(0.5)) p['metadata'] = pick<unknown>([{ label: `B${i}` }, ['L' + i, { y: 3 }], ['only'], [], null, { overrides: { y: 40 } }, ['a', 'b', 'c']]);
          if (slots && chance(0.8)) {
            p['tuple'] = chance(0.9) ? pick([0, 0, 1, 2, 5, 1e6]) : pick<unknown>([-1, 1.5, '1', null, -0]);
            p['group'] = chance(0.9) ? int(slots.length + 1) : pick<unknown>([-1, 0.5, '0']);
          }
          if (chance(0.3)) p['value'] = [1, 2];
          data.push(p);
        }
        e['data'] = data;
      }
      if (chance(0.3)) e['categoryAxisName'] = catNames.length && chance(0.8) ? pick(catNames) : pick<unknown>(['missing', null]);
      maybe(e, 'autoDetectionData', () => (chance(0.5) ? null : anyJson()), 0.6);
      if (chance(0.15)) e['file'] = pick<unknown>([0, 1, 'f.png']);
      if (chance(0.1)) e['page'] = pick<unknown>([1, null]);
      return e;
    };

    const measurementEntry = (axesNames: string[]): Record<string, unknown> => {
      const type = chance(0.95) ? pick(['Distance', 'Angle', 'Area']) : pick<unknown>(['Volume', null]);
      const e: Record<string, unknown> = { type, name: String(type) };
      if (chance(0.03)) e['data'] = pick<unknown>([null, 5]);
      else {
        const conn = () => {
          const len = type === 'Distance' ? 4 : type === 'Angle' ? 6 : 2 * (3 + int(3));
          return Array.from({ length: chance(0.9) ? len : int(7) }, () => (chance(0.95) ? Math.round(r() * 5000) / 10 : null));
        };
        e['data'] = Array.from({ length: int(4) }, conn);
      }
      maybe(e, 'axesName', () => (axesNames.length && chance(0.8) ? pick(axesNames) : 'other'), 0.8);
      if (chance(0.15)) e['file'] = pick<unknown>([0, 'f']);
      if (chance(0.1)) e['page'] = 2;
      return e;
    };

    const categoryEntry = (): Record<string, unknown> => {
      const n = int(6);
      const e: Record<string, unknown> = { name: pick(['Category', 'Months', 'Ω']) };
      e['categories'] = chance(0.97) ? Array.from({ length: n }, (_, i) => pick(['A', 'B', '2019', `c${i}`])) : pick<unknown>([null, 'AB']);
      if (chance(0.8)) {
        const geo: Record<string, unknown> = {};
        const pt = () => (chance(0.92) ? { x: Math.round(r() * 800), y: Math.round(r() * 600) } : pick<unknown>([null, [1, 2], { x: '1', y: 2 }, 'p']));
        maybe(geo, 'edges', () => (chance(0.9) ? (chance(0.1) ? [{ x: 5, y: 5 }, { x: 5, y: 5 }] : [pt(), pt()]) : pick<unknown>([null, 'e', [pt()]])), 0.95);
        maybe(geo, 'convention', () => pick<unknown>(['centred', 'edge', 'centred', 'center', null]), 0.9);
        maybe(geo, 'clicked', () => pick<unknown>(['ticks', 'edges', 'ticks', null]), 0.7);
        maybe(geo, 'ticks', () => {
          if (chance(0.1)) return pick<unknown>([null, 'x', [0.5, '0.6']]);
          const k = chance(0.5) ? n : int(7);
          const t: number[] = [];
          for (let i = 0; i < k; i++) t.push((i + 0.5 + (r() - 0.5) * 0.3) / Math.max(k, 1));
          return t;
        }, 0.85);
        maybe(geo, 'adjusted', () => pick<unknown>([true, false, 'true']), 0.5);
        maybe(geo, 'countDeclared', () => pick<unknown>([true, false, 1]), 0.5);
        maybe(geo, 'marked', () => pick<unknown>([true, false]), 0.5);
        e['geometry'] = chance(0.95) ? geo : pick<unknown>([null, 'g', [1]]);
      }
      return e;
    };

    const heatmapRaw = (): unknown => {
      const o: Record<string, unknown> = {};
      if (chance(0.7)) {
        const grid: Record<string, unknown> = { x: [10, 50.5, 90], y: chance(0.9) ? [5, '40', 80, 120] : [1] };
        if (chance(0.5)) grid['axisAt'] = { x: [{ px: 1, py: 2 }, { px: 3, py: 4 }], y: [{ px: 5, py: 6 }, { px: 7, py: 8 }], ...(chance(0.5) ? { key: { at: [{ px: 9, py: 9 }], values: ['0', '1'], log: chance(0.5) } } : {}) };
        o['grid'] = grid;
      }
      if (chance(0.5)) o['labels'] = { x: ['a', 'b'], y: ['r1', 2, null] };
      if (chance(0.6)) o['readings'] = { '1,0': 0.5, '0,1': r(), '0,0': 1, '2,1': 1.5, 'x': 0.2 };
      return o;
    };

    const v4Project = (): Record<string, unknown> => {
      const p: Record<string, unknown> = { version: pick<unknown>([[4, 2], [4, 0], [4, 2, 1], { '0': 4 }]) };
      const axes = Array.from({ length: int(4) }, axesEntry);
      const names = axes.map((a) => a['name']).filter((n): n is string => typeof n === 'string');
      const cats = chance(0.4) ? Array.from({ length: 1 + int(2) }, categoryEntry) : [];
      const catNames = cats.map((c) => c['name'] as string);
      if (chance(0.97)) p['axesColl'] = axes;
      else p['axesColl'] = pick<unknown>([null, {}, 'ab']);
      if (cats.length) p['categoryAxisColl'] = cats;
      p['datasetColl'] = chance(0.98) ? Array.from({ length: int(4) }, () => datasetEntry(names, catNames)) : pick<unknown>([null, 'x', [null]]);
      p['measurementColl'] = chance(0.97) ? Array.from({ length: int(3) }, () => measurementEntry(names)) : pick<unknown>([null, 'ab', {}]);
      if (chance(0.3)) p['heatmapLayer'] = chance(0.9) ? heatmapRaw() : anyJson();
      if (chance(0.3)) p['notDataRegions'] = [{ x: 1, y: 2, width: 30, height: 40, kind: 'legend' }, { x: '5', y: null, width: 3, height: 4 }, { x: 0, y: 0, width: 0, height: 4 }];
      if (chance(0.3)) p['dataArea'] = pick<unknown>([{ x: 10, y: 20, width: 300, height: 200 }, { x: '10', y: 20, width: 300, height: 200 }, null]);
      if (chance(0.25)) p['misc'] = anyJson();
      return p;
    };

    for (let i = 0; i < 220; i++) {
      const project = v4Project();
      g.add('read', { project, now: NOW }, () => readAndWrite(project));
    }

    const v3Project = (): Record<string, unknown> => {
      const wpd: Record<string, unknown> = { version: pick<unknown>([[3, 8], [3, 12], [3], { '0': 3 }]) };
      const type = chance(0.95) ? pick(['XYAxes', 'BarAxes', 'PolarAxes', 'TernaryAxes', 'MapAxes', 'ImageAxes', 'SpiderAxes']) : pick<unknown>([null, 5]);
      if (type !== undefined) wpd['axesType'] = type;
      const cal: Record<string, unknown[]> = {
        XYAxes: [{ px: 87, py: 636, dx: '0', dy: '0', dz: null }, { px: 885, py: 636, dx: '110', dy: '0', dz: null }, { px: 87, py: 636, dx: '0', dy: '0', dz: null }, { px: 87, py: 39, dx: '110', dy: '3600', dz: null }],
        BarAxes: [{ px: 77, py: 660, dx: 0, dy: '0', dz: null }, { px: 77, py: 39, dx: 0, dy: '450', dz: null }],
        PolarAxes: [{ px: 450, py: 362, dx: 0, dy: 0 }, { px: 746, py: 362, dx: 10, dy: 0 }, { px: 450, py: 214, dx: 5, dy: 90 }],
        TernaryAxes: [{ px: 158, py: 615, dx: 0, dy: 0, dz: null }, { px: 742, py: 615, dx: 0, dy: 0, dz: null }, { px: 450, py: 109, dx: 0, dy: 0, dz: null }],
        MapAxes: [{ px: 90, py: 730, dx: 0, dy: 0 }, { px: 290, py: 730, dx: 0, dy: 0 }],
      };
      if (chance(0.92)) wpd['calibration'] = cal[String(type)] ?? [];
      if (chance(0.9)) {
        wpd['axesParameters'] = pick<unknown>([
          { isLogX: false, isLogY: chance(0.3) },
          { isLog: false },
          { isDegrees: true, isClockwise: chance(0.5) },
          { isRange100: chance(0.5) },
          chance(0.5) ? { scaleLength: pick<unknown>([200, '200', null]), unitString: 'km' } : { scaleLength: pick<unknown>([200, '200', null]) },
          {},
          5,
        ]);
      }
      if (chance(0.95)) {
        wpd['dataSeries'] = Array.from({ length: int(4) }, (_, s) => {
          const series: Record<string, unknown> = { name: pick(['Blend A', 'Default Dataset', `S${s}`]) };
          const k = r();
          if (k < 0.5) series['metadataKeys'] = [];
          else if (k < 0.85) series['metadataKeys'] = pick([['Label'], ['LABEL', 'Other'], ['ä']]);
          else if (k < 0.92) series['metadataKeys'] = pick<unknown>([null, 'Label', [3]]);
          if (chance(0.97)) {
            series['data'] = Array.from({ length: int(6) }, () => {
              const pt: Record<string, unknown> = { x: chance(0.95) ? Math.round(r() * 9000) / 10 : null, y: Math.round(r() * 6000) / 10 };
              if (chance(0.5)) pt['metadata'] = pick<unknown>([['Bar 1'], [], ['a', 'b'], 'text', null]);
              if (chance(0.5)) pt['value'] = [1, 2];
              return pt;
            });
          } else series['data'] = pick<unknown>([null, 'ab', {}]);
          return series;
        });
      }
      if (chance(0.3)) wpd['distanceMeasurementData'] = chance(0.9) ? [[1, 2, 3, 4], [5, 6, 7, 8.5]] : pick<unknown>([null, 5]);
      if (chance(0.3)) wpd['angleMeasurementData'] = chance(0.9) ? [[1, 2, 3, 4, 5, 6]] : null;
      return { wpd };
    };

    for (let i = 0; i < 160; i++) {
      const project = v3Project();
      g.add('read', { project, now: NOW }, () => readAndWrite(project));
    }

    for (const project of [
      {}, { version: [5, 0] }, { version: [3, 8] }, { version: 4 }, { version: '4' }, { version: [] }, { version: null },
      { wpd: null, version: [4, 2] }, { wpd: { version: [4, 0] } }, { wpd: 5 }, { wpd: { version: [3, 8] } },
      { wpd: { version: [3, 8], axesType: 'XYAxes' } }, { version: [4.0, 2] }, { version: ['4'] }, { version: [4] },
    ]) {
      g.add('read', { project, now: NOW }, () => readAndWrite(project));
    }

    // Edit sequences: read a project, apply seeded edits through the accessors, then write with a document
    // metadata. Indexes refer to the lists as they are when the edit is applied.
    const docRaw = (): unknown => {
      if (chance(0.2)) return pick<unknown>([undefined, null, 5]);
      const group = () => ({
        axes: { 'Axes A': ['fa'], XY: pick<unknown>([1, null, { n: 1 }]), '': 'empty' },
        datasets: { 'Series 1': [2], stress: 'st' },
        measurements: chance(0.5) ? { '0': 'm0', '2': ['m2'] } : ['a0', null, 'a2'],
      });
      const d: Record<string, unknown> = {};
      if (chance(0.7)) d['file'] = chance(0.9) ? group() : pick<unknown>([null, 3, 'f']);
      if (chance(0.5)) d['page'] = group();
      if (chance(0.5)) d['misc'] = anyJson();
      return d;
    };
    for (let i = 0; i < 130; i++) {
      const project = v4Project();
      project['version'] = [4, 2];
      const ops: unknown[] = [];
      const doc = docRaw();
      g.add('edit', { project, now: NOW, ops, doc }, () => {
        const pd = new PlotData();
        pd.deserialize(project as never);
        const n = int(8);
        for (let k = 0; k < n; k++) {
          const axes = pd.getAxesColl(), dss = pd.getDatasets(), mss = pd.getMeasurementColl(), cats = pd.getCategoryAxisColl();
          const which = int(12);
          const idx = (len: number) => (len ? int(len) : -1);
          if (which === 0 && axes.length) { const i = idx(axes.length); ops.push(['deleteAxes', i]); pd.deleteAxes(axes[i]!); }
          else if (which === 1 && dss.length) { const i = idx(dss.length); ops.push(['deleteDataset', i]); pd.deleteDataset(dss[i]!); }
          else if (which === 2 && mss.length) { const i = idx(mss.length); ops.push(['deleteMeasurement', i]); pd.deleteMeasurement(mss[i]!); }
          else if (which === 3 && cats.length) { const i = idx(cats.length); ops.push(['deleteCategoryAxis', i]); pd.deleteCategoryAxis(cats[i]!); }
          else if (which === 4 && dss.length) {
            const i = idx(dss.length), a = axes.length && chance(0.7) ? idx(axes.length) : null;
            ops.push(['setAxesForDataset', i, a]); pd.setAxesForDataset(dss[i]!, a === null ? null : axes[a]!);
          } else if (which === 5 && mss.length) {
            const i = idx(mss.length), a = axes.length && chance(0.7) ? idx(axes.length) : null;
            ops.push(['setAxesForMeasurement', i, a]); pd.setAxesForMeasurement(mss[i]!, a === null ? null : axes[a]!);
          } else if (which === 6 && dss.length) {
            const i = idx(dss.length), c = cats.length && chance(0.7) ? idx(cats.length) : null;
            ops.push(['setCategoryAxisForDataset', i, c]); pd.setCategoryAxisForDataset(dss[i]!, c === null ? null : cats[c]!);
          } else if (which === 7) {
            const kind = pick(['Distance', 'Angle', 'Area']), skip = chance(0.3);
            const conns = [[1, 2, 3, 4.5, 5, 6].slice(0, kind === 'Distance' ? 4 : 6)];
            ops.push(['addMeasurement', kind, conns, skip]);
            const m = kind === 'Distance' ? new DistanceMeasurement() : kind === 'Angle' ? new AngleMeasurement() : new AreaMeasurement();
            for (const c of conns) m.addConnection(c);
            pd.addMeasurement(m, skip);
          } else if (which === 8) {
            const e = axesEntry();
            ops.push(['addAxes', e]);
            const ax = axesFromEntry(e as unknown as SerializedAxesData);
            if (ax) pd.addAxes(ax);
          } else if (which === 9 && dss.length) {
            const i = idx(dss.length), v = anyJson();
            ops.push(['setAutoDetection', i, v]); pd.setAutoDetectionDataForDataset(dss[i]!, v);
          } else if (which === 10) {
            const raw = heatmapRaw();
            ops.push(['setHeatmapLayer', raw]); pd.setHeatmapLayer(readHeatmapLayer(raw));
          } else if (which === 11) {
            const regions = [{ x: 1, y: 2, width: 3, height: 4 }, { x: 5, y: 6, width: 7, height: 8, kind: 'legend' }].slice(0, int(3));
            const area = chance(0.5) ? { x: 1, y: 1, width: 10, height: 10 } : null;
            ops.push(['setLayers', regions, area]);
            pd.setNotDataRegions(readNotDataRegions(regions));
            pd.setDataArea(readDataArea(area));
          } else if (axes.length) {
            const i = idx(axes.length), name = pick(AXES_NAMES);
            ops.push(['renameAxes', i, name]); axes[i]!.name = name;
          }
        }
        return { model: summarize(pd, true), text: written(pd, doc) };
      });
    }
    g.write();
  } finally {
    vi.useRealTimers();
  }
});
