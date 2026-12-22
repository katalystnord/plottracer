import { test } from 'vitest';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import * as H from '../../../engine/heatmapRun';
import type { PlacedCalibPoint } from '../../../engine/calibrationSession';
import { XYAxes } from '../../../core/axes/xy';
import { Calibration } from '../../../core/calibration';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

const ROOT = path.resolve(__dirname, '../../..');

/** A projector both sides build the same way: the app's XYAxes from four calibration clicks, or an affine map (with
 * or without its inverse, the way the unit tests' synthetic projectors come). */
type ProjSpec =
  | { kind: 'xy'; calib: [number, number, string, string][]; logX: boolean; logY: boolean; noRotation: boolean }
  | { kind: 'affine'; m: [number, number, number, number, number, number]; inverse: boolean };
type Proj = { dataToPixel(x: number, y: number): { x: number; y: number }; pixelToData?(px: number, py: number): number[] };
function projector(s: ProjSpec): Proj {
  if (s.kind === 'xy') {
    const cal = new Calibration();
    for (const [px, py, dx, dy] of s.calib) cal.addPoint(px, py, dx, dy);
    const axes = new XYAxes();
    axes.calibrate(cal, s.logX, s.logY, s.noRotation);
    return axes;
  }
  const [a, b, c, d, e, f] = s.m;
  const p: Proj = { dataToPixel: (x, y) => ({ x: a + b * x + c * y, y: d + e * x + f * y }) };
  if (s.inverse) {
    p.pixelToData = (px, py) => {
      const det = b * f - c * e;
      return [(f * (px - a) - c * (py - d)) / det, (-e * (px - a) + b * (py - d)) / det];
    };
  }
  return p;
}

/** The heatmap run on seeded inputs and on the repository's heatmap figures (the color-bar fixtures with their
 * truth, and the three sample heatmaps), every sentence character for character. */
test('golden: engine/heatmap_run', () => {
  const g = new Golden('engine_heatmap_run');
  const r = rng(18320);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: readonly T[]): T => xs[int(xs.length)]!;
  const p = (x: number) => r() < x;

  // ---- the figures: the color-bar fixtures (with their truth) and the sample heatmaps
  type Fig = { file: string; frame: Record<'x1' | 'x2' | 'y1' | 'y2', { x: number; y: number; value: number }>; key: { from: { x: number; y: number }; to: { x: number; y: number }; ticks: { x: number; y: number; value: number }[] }; grid?: { x: number[]; y: number[] } };
  const truth = JSON.parse(readFileSync(path.join(ROOT, 'engine/__tests__/fixtures/colorbars/truth.json'), 'utf8')) as { figures: (Fig & { file: string })[] };
  const figs: Fig[] = truth.figures.filter((f) => f.frame).map((f) => ({ ...f, file: `engine/__tests__/fixtures/colorbars/${f.file}` }));
  for (const name of ['heatmap-assay-log', 'heatmap-timecourse', 'heatmap-weld-temperature']) {
    const t = JSON.parse(readFileSync(path.join(ROOT, `samples/${name}.truth.json`), 'utf8'));
    const a = t.calibration.anchors;
    figs.push({
      file: `samples/${name}.png`,
      frame: { x1: { x: a.x1.px, y: a.x1.py, value: a.x1.value }, x2: { x: a.x2.px, y: a.x2.py, value: a.x2.value }, y1: { x: a.y1.px, y: a.y1.py, value: a.y1.value }, y2: { x: a.y2.px, y: a.y2.py, value: a.y2.value } },
      key: { from: { x: a.k1.px, y: a.k1.py }, to: { x: a.k2.px, y: a.k2.py }, ticks: [{ x: a.kv1.px, y: a.kv1.py, value: a.kv1.value }, { x: a.kv2.px, y: a.kv2.py, value: a.kv2.value }] },
    });
  }
  const placedOf = (f: Fig): Record<string, PlacedCalibPoint> => ({
    x1: { px: f.frame.x1.x, py: f.frame.x1.y, values: [String(f.frame.x1.value)] },
    x2: { px: f.frame.x2.x, py: f.frame.x2.y, values: [String(f.frame.x2.value)] },
    y1: { px: f.frame.y1.x, py: f.frame.y1.y, values: [String(f.frame.y1.value)] },
    y2: { px: f.frame.y2.x, py: f.frame.y2.y, values: [String(f.frame.y2.value)] },
    k1: { px: f.key.from.x, py: f.key.from.y, values: [] },
    k2: { px: f.key.to.x, py: f.key.to.y, values: [] },
    kv1: { px: f.key.ticks[0]!.x, py: f.key.ticks[0]!.y, values: [String(f.key.ticks[0]!.value)] },
    kv2: { px: f.key.ticks[1]!.x, py: f.key.ticks[1]!.y, values: [String(f.key.ticks[1]!.value)] },
  });
  const xySpec = (f: Fig, logX = false, logY = false): ProjSpec => ({
    kind: 'xy', logX, logY, noRotation: true,
    calib: [
      [f.frame.x1.x, f.frame.x1.y, String(f.frame.x1.value), ''], [f.frame.x2.x, f.frame.x2.y, String(f.frame.x2.value), ''],
      [f.frame.y1.x, f.frame.y1.y, '', String(f.frame.y1.value)], [f.frame.y2.x, f.frame.y2.y, '', String(f.frame.y2.value)],
    ],
  });
  const enc = (placed: Record<string, PlacedCalibPoint | undefined>) => Object.fromEntries(Object.entries(placed).filter(([, v]) => v !== undefined).map(([k, v]) => [k, { px: v!.px, py: v!.py, values: v!.values ?? [] }]));

  const scales: { file: string; placed: Record<string, PlacedCalibPoint>; log: boolean; scale: NonNullable<ReturnType<typeof H.buildColorScale>['scale']>; fig: Fig }[] = [];
  for (const fig of figs) {
    const png = readPng(path.join(ROOT, fig.file));
    let sum = 0;
    for (let i = 0; i < png.data.length; i++) sum = (sum + png.data[i]! * ((i % 251) + 1)) % 2147483647;
    g.add('checksum', { file: fig.file }, () => ({ width: png.width, height: png.height, sum }));
    const image = { data: png.data, width: png.width, height: png.height };
    const placed = placedOf(fig);
    const log = fig.file.includes('log');
    // the clean key, and every refusal
    const variants: [string, Record<string, PlacedCalibPoint>, boolean][] = [
      ['clean', placed, log],
      ['other-log', placed, !log],
      ['missing', { ...placed, kv2: undefined as unknown as PlacedCalibPoint }, log],
      ['across', { ...placed, k2: { px: placed['k1']!.px + 1, py: placed['k1']!.py + 2, values: [] } }, log],
      ['same-value', { ...placed, kv2: { ...placed['kv2']!, values: placed['kv1']!.values } }, log],
      ['coincide', { ...placed, kv2: { ...placed['kv1']!, values: ['999'] } }, log],
      ['negative-log', { ...placed, kv1: { ...placed['kv1']!, values: ['-5'] } }, true],
      ['not-a-number', { ...placed, kv1: { ...placed['kv1']!, values: ['abc'] } }, log],
      ['no-value', { ...placed, kv1: { ...placed['kv1']!, values: [] } }, log],
      ['off-image', { ...placed, k2: { px: png.width + 40, py: placed['k2']!.py, values: [] } }, log],
      ['flat', { ...placed, k1: { px: 2, py: 2, values: [] }, k2: { px: 60, py: 6, values: [] } }, log],
    ];
    for (const [name, pl, lg] of variants) {
      const clean = Object.fromEntries(Object.entries(pl).filter(([, v]) => v !== undefined)) as Record<string, PlacedCalibPoint>;
      const res = H.buildColorScale(clean, image, lg);
      g.add('buildColorScale', { variant: name, image: { file: fig.file }, placed: enc(clean), log: lg }, () => (name === 'clean' || name === 'other-log' || res.scale === null ? res : { scale: 'ok', error: res.error }));
      if (res.scale && (name === 'clean' || name === 'other-log')) scales.push({ file: fig.file, placed: clean, log: lg, scale: res.scale, fig });
    }
  }

  // ---- keySpanFromClicks, seeded
  for (let k = 0; k < 150; k++) {
    const pt = () => ({ px: r() * 600, py: r() * 400, values: [] as string[] });
    const k1 = pt(), k2 = p(0.1) ? { ...k1 } : pt();
    const kv1 = { ...pt(), values: [pick(['0', '10', '-20', '1', 'x', ''])] };
    const kv2 = p(0.1) ? { ...kv1, values: ['100'] } : { ...pt(), values: [pick(['100', '50', '1000', '0', '-3', 'NaN'])] };
    const log = p(0.4);
    g.add('keySpanFromClicks', { k1, k2, kv1, kv2, log }, () => H.keySpanFromClicks(k1, k2, kv1, kv2, log));
  }

  // ---- the frame carrier: kinds, bounds and counts
  for (let k = 0; k < 150; k++) {
    const hasCal = !p(0.1);
    const pts: [number, number, unknown, unknown, unknown][] = Array.from({ length: p(0.1) ? 2 : 4 }, (_, i) => [
      r() * 500, r() * 500,
      i < 2 ? pick(['0', '5', '3', '', 'x', 2.5, '12']) : '',
      i >= 2 ? pick(['0', '4', '1', '', 'y', 7, '3.4']) : '',
      i % 2 === 1 ? pick(['5', '', '3', '2.5abc', 4, 'NaN', undefined]) : '',
    ]);
    const meta: Record<string, string> = {};
    for (const key of ['heatmapXKind', 'heatmapYKind']) if (p(0.7)) meta[key] = pick(['category', 'value', 'other']);
    for (const key of ['heatmapXTicks', 'heatmapYTicks']) if (p(0.7)) meta[key] = pick(['centred', 'edge']);
    let cal: Calibration | null = null;
    if (hasCal) {
      cal = new Calibration(3);
      for (const q of pts) cal.addPoint(q[0], q[1], q[2] as string, q[3] as string, q[4] as string);
    }
    const carrier = { calibration: cal, getMetadata: () => meta };
    const input = { hasCal, pts, meta };
    g.add('heatmapAxisKinds', input, () => H.heatmapAxisKinds(carrier));
    g.add('heatmapBounds', input, () => H.heatmapBounds(carrier));
    g.add('heatmapBandCounts', input, () => H.heatmapBandCounts(carrier));
  }
  for (let k = 0; k < 40; k++) {
    const b = { xMin: r() * 5, xMax: 5 + r() * 20, yMin: -r() * 3, yMax: 1 + r() * 9 };
    const counts = { columns: pick([1, 3, 5, NaN, 0, 2.5, -1, 12]), rows: pick([1, 4, NaN, 0, 7]) };
    g.add('initialGridFor', { bounds: b, counts }, () => H.initialGridFor(b, counts));
    g.add('initialGrid', { bounds: b }, () => H.initialGrid(b));
  }

  // ---- seeded projectors and grids
  const projSpecs: ProjSpec[] = [
    { kind: 'affine', m: [100, 30, 0, 300, 0, -10], inverse: true },
    { kind: 'affine', m: [100, 30, 0, 100, 0, 10], inverse: true },
    { kind: 'affine', m: [400, -30, 0, 300, 0, -10], inverse: false },
    { kind: 'affine', m: [50, 20, 3, 400, 2, -15], inverse: true },
    { kind: 'xy', logX: false, logY: false, noRotation: false, calib: [[100, 400, '0', ''], [500, 410, '10', ''], [100, 400, '', '0'], [90, 100, '', '5']] },
    { kind: 'xy', logX: true, logY: false, noRotation: true, calib: [[100, 400, '1', ''], [500, 400, '1000', ''], [100, 400, '', '0'], [100, 100, '', '5']] },
    { kind: 'xy', logX: false, logY: true, noRotation: true, calib: [[80, 380, '0', ''], [480, 380, '8', ''], [80, 380, '', '10'], [80, 60, '', '10000']] },
  ];
  const gridFor = (spec: ProjSpec): H.HeatmapState => {
    const log = spec.kind === 'xy' && (spec.logX || spec.logY);
    const n = 2 + int(5), m = 2 + int(4);
    const lo = spec.kind === 'xy' && spec.logX ? 1 : 0;
    const xs = Array.from({ length: n }, (_, i) => (lo === 1 ? 10 ** (i * 3 / (n - 1)) : i * 10 / (n - 1) + (i > 0 && i < n - 1 && p(0.3) ? r() * 0.5 : 0)));
    const ylo = spec.kind === 'xy' && spec.logY ? 1 : 0;
    const ys = Array.from({ length: m }, (_, i) => (ylo === 1 ? 10 * 10 ** (i * 3 / (m - 1)) : i * 5 / (m - 1)));
    if (!log && p(0.1)) xs[1] = NaN;
    if (p(0.05)) return { xDividers: [3], yDividers: ys };
    if (p(0.1)) xs.reverse();
    return { xDividers: xs, yDividers: ys };
  };
  for (let k = 0; k < 120; k++) {
    const spec = pick(projSpecs);
    const proj = projector(spec);
    const grid = gridFor(spec);
    g.add('labelOrderReversed', { proj: spec, grid }, () => H.labelOrderReversed(grid, proj));
    const labels = { x: Array.from({ length: int(6) }, (_, i) => `c${i}`), y: Array.from({ length: int(5) }, (_, i) => `r${i}`) };
    g.add('labelsForCells', { proj: spec, grid, labels }, () => H.labelsForCells(labels, grid, proj));
    g.add('heatmapAxisOverlays', { proj: spec, grid }, () => {
      const o = H.heatmapAxisOverlays(grid, proj);
      const one = (v: typeof o.x) => ({ edges: v.edges, tickPoints: v.tickPoints, ids: v.tickId ? v.tickPoints.map((_, i) => v.tickId!(i)) : null });
      return { x: one(o.x), y: one(o.y) };
    });
    // the frame: params out and back
    if (spec.kind === 'xy' || spec.inverse) {
      const frameProj = spec.kind === 'xy' ? proj : { pixelToData: proj.pixelToData!, ...(p(0.7) ? { dataToPixel: proj.dataToPixel } : {}) };
      const corner = (x: number, y: number) => proj.dataToPixel(x, y);
      const xv = spec.kind === 'xy' && spec.logX ? [1, 1000] : [0, 10];
      const yv = spec.kind === 'xy' && spec.logY ? [10, 10000] : [0, 5];
      const c = { x1: corner(xv[0]!, yv[0]!), x2: corner(xv[1]!, yv[0]!), y1: corner(xv[0]!, yv[0]!), y2: corner(xv[0]!, yv[1]!) };
      const placed: Record<string, PlacedCalibPoint> = Object.fromEntries(Object.entries(c).filter(() => !p(0.03)).map(([key, q]) => [key, { px: q.x, py: q.y, values: [] }]));
      const hasDtp = 'dataToPixel' in frameProj;
      const frame = H.heatmapAxisSpans(placed, frameProj as H.DataProjector);
      const fin = { proj: spec, frameHasDataToPixel: hasDtp, placed: enc(placed) };
      g.add('heatmapAxisSpans', fin, () => (frame ? { x: frame.x, y: frame.y } : null));
      if (frame) {
        g.add('heatmapGridToParams', { ...fin, grid }, () => H.heatmapGridToParams(grid, frame));
        const params = { x: Array.from({ length: 2 + int(4) }, (_, i) => i * 0.3 - (p(0.2) ? 0.1 : 0)), y: Array.from({ length: 2 + int(3) }, (_, i) => i * 0.5) };
        if (p(0.05)) params.x[0] = NaN;
        g.add('resolveHeatmapGrid', { ...fin, params }, () => H.resolveHeatmapGrid(params, frame));
      }
    }
  }
  g.add('heatmapAxisSpans', { proj: projSpecs[0]!, frameHasDataToPixel: true, placed: {}, noAxes: true }, () => H.heatmapAxisSpans({}, null));

  // ---- the stamp
  for (let k = 0; k < 150; k++) {
    const pt = () => ({ px: r() * 500, py: r() * 500, values: [pick(['1', '10', '100', ''])] });
    const keys = ['x1', 'x2', 'y1', 'y2', 'k1', 'k2', 'kv1', 'kv2'];
    const placed: Record<string, PlacedCalibPoint> = {};
    for (const key of keys) if (!p(0.05)) placed[key] = pt();
    if (p(0.05)) placed['x1'] = { px: NaN, py: 1, values: [] };
    const options = p(0.3) ? undefined : { isLogValue: pick(['true', 'false']) };
    g.add('heatmapAxisStamp', { placed: enc(placed), options: options ?? null }, () => H.heatmapAxisStamp(placed, options));
    const stamp = H.heatmapAxisStamp(placed, options);
    const moved: Record<string, PlacedCalibPoint> = { ...placed };
    for (const key of keys) {
      if (moved[key] && p(0.12)) moved[key] = { ...moved[key]!, px: moved[key]!.px + pick([0.005, 0.02, 3]) };
      if (moved[key] && p(0.05)) moved[key] = { ...moved[key]!, values: ['7'] };
    }
    const options2 = p(0.85) ? options : { isLogValue: 'true' };
    const useStamp = p(0.1) ? null : stamp;
    const inp = { stamp: useStamp, placed: enc(moved), options: options2 ?? null };
    g.add('heatmapAxisMovedKind', inp, () => H.heatmapAxisMovedKind(useStamp, moved, options2));
    g.add('heatmapAxisMoved', inp, () => H.heatmapAxisMoved(useStamp, moved, options2));
  }

  // ---- readings, against a real key
  const anyScale = scales[0]!.scale;
  const logScale = scales.find((s) => s.log)?.scale ?? anyScale;
  for (let k = 0; k < 80; k++) {
    const nx = 2 + int(5), ny = 2 + int(4);
    const before: H.HeatmapState = { xDividers: Array.from({ length: nx }, (_, i) => i * 2), yDividers: Array.from({ length: ny }, (_, i) => i) };
    const readings: Record<string, number> = {};
    for (let j = 0; j < int(6); j++) readings[p(0.1) ? pick(['9,9', 'a,b', '1', ',1', '-1,0', '1.5,0']) : H.cellKey(int(nx), int(ny))] = r();
    const op = pick(['insert', 'remove', 'redetect', 'same', 'move']);
    const after: H.HeatmapState = { xDividers: [...before.xDividers], yDividers: [...before.yDividers] };
    if (op === 'insert') after.xDividers.splice(1 + int(nx - 1), 0, 0.5 + int(nx - 1) * 2 + 1e-12);
    if (op === 'remove' && nx > 2) after.xDividers.splice(1 + int(nx - 2), 1);
    if (op === 'redetect') after.yDividers = [0, ...Array.from({ length: int(3) }, () => 0.2 + r() * (ny - 1.4)).sort((a, b) => a - b), ny - 1];
    if (op === 'move') after.xDividers = after.xDividers.map((x) => x + 1e-12);
    g.add('reindexCellReadings', { readings: Object.entries(readings), before, after }, () => {
      const out = H.reindexCellReadings(readings, before, after);
      return { readings: Object.entries(out.readings), dropped: out.dropped };
    });
    const sc = p(0.5) ? anyScale : logScale;
    const scaleRef = sc === anyScale ? 0 : 1;
    const text = pick(['5', ' ', '', 'abc', '-3', '0', '1e9', '50', '20', '-25', '0.5', 'Infinity']);
    const col = int(4), row = int(3);
    g.add('setCellReading', { readings: Object.entries(readings), scale: scaleRef, col, row, text }, () => {
      const out = H.setCellReading(readings, sc, col, row, text);
      return { readings: Object.entries(out.readings), error: out.error };
    });
    const t = pick([0, 0.5, 1, -0.2, 1.3, NaN, Infinity, r()]);
    g.add('setCellReadingAt', { readings: Object.entries(readings), col, row, t }, () => {
      const out = H.setCellReadingAt(readings, col, row, t);
      return { readings: Object.entries(out.readings), error: out.error };
    });
    g.add('clearCellReading', { readings: Object.entries(readings), col, row }, () => Object.entries(H.clearCellReading(readings, col, row)));
  }

  // ---- the lines and handles
  for (const grid of [null, { columns: 3, rows: 2 }]) {
    for (const declared of [{ columns: 3, rows: 2 }, { columns: 5, rows: 2 }, { columns: NaN, rows: 2 }, { columns: 3, rows: 4.5 }]) g.add('heatmapGridLine', { grid, declared }, () => H.heatmapGridLine(grid, declared));
  }
  for (const grid of [null, { xDividers: [0, 1, 2], yDividers: [0, 1] }, { xDividers: [], yDividers: [5] }]) {
    g.add('heatmapRegenerateWarning', { grid }, () => H.heatmapRegenerateWarning(grid));
    g.add('heatmapGridSummary', { grid }, () => H.heatmapGridSummary(grid));
  }
  for (const kind of ['detection', 'provenance'] as const) g.add('noteRetiresOnRead', { kind }, () => H.noteRetiresOnRead(kind));
  for (const id of ['hmx:0', 'hmy:12', 'hmz:1', 'hmx:', 'hmx:1a', 'xhmx:1', 'hmx:007', 'hmx:99999999999999999999', 'categoryTick1', '']) g.add('isDividerHandle', { id }, () => H.isDividerHandle(id));
  for (let k = 0; k < 150; k++) {
    const n = 2 + int(5), m = 2 + int(4);
    const grid: H.HeatmapState = {
      xDividers: Array.from({ length: n }, (_, i) => i * 3 + (i > 0 && p(0.3) ? r() : 0)),
      yDividers: Array.from({ length: m }, (_, i) => i * 2),
    };
    if (p(0.05)) grid.xDividers = [1];
    if (p(0.05)) grid.yDividers = [0, NaN];
    const ax = pick(['x', 'y'] as const);
    const id = p(0.1) ? pick(['hmz:0', 'hmx:99', 'nope', 'hmy:007']) : `hm${ax}:${int(ax === 'x' ? n : m)}`;
    const data = { x: r() * 3 * n - 2, y: r() * 2 * m - 1 };
    g.add('dragDivider', { grid, id, data }, () => H.dragDivider(grid, id, data));
    g.add('describeDivider', { grid, id }, () => H.describeDivider(grid, id));
    g.add('addDivider', { grid, axis: ax }, () => H.addDivider(grid, ax));
    g.add('removeDividerHandle', { grid, id }, () => H.removeDividerHandle(grid, id));
  }

  // ---- detection and reading on the figures
  for (const s of scales) {
    if (s.log !== s.file.includes('log')) continue;
    const png = readPng(path.join(ROOT, s.file));
    const image = { data: png.data, width: png.width, height: png.height };
    const spec = xySpec(s.fig);
    const axes = projector(spec);
    const f = s.fig.frame;
    const outer: H.HeatmapState = { xDividers: [f.x1.value, f.x2.value], yDividers: [f.y1.value, f.y2.value] };
    const truthGrid = s.fig.grid ?? null;
    const optionsList: H.DetectGridOptions[] = [{}, { columns: truthGrid ? truthGrid.x.length - 1 : 6, rows: truthGrid ? truthGrid.y.length - 1 : 5 }, { columns: 3 }, { rows: 40 }];
    const detected: H.HeatmapState[] = [];
    for (const options of optionsList) {
      for (const noInverse of [false, true]) {
        const proj = noInverse ? { dataToPixel: (x: number, y: number) => axes.dataToPixel(x, y) } : axes;
        const res = H.detectGrid(image, proj, outer, options);
        g.add('detectGrid', { image: { file: s.file }, proj: spec, noInverse, current: outer, options: { columns: options.columns ?? null, rows: options.rows ?? null } }, () => res);
        if (res.grid && !noInverse) detected.push(res.grid);
      }
    }
    g.add('detectGrid', { image: { file: s.file }, proj: spec, noInverse: false, current: { xDividers: [1], yDividers: [0, 1] }, options: { columns: null, rows: null } }, () => H.detectGrid(image, axes, { xDividers: [1], yDividers: [0, 1] }));
    const grids = [...(truthGrid ? [{ xDividers: truthGrid.x, yDividers: truthGrid.y }] : []), ...detected.slice(0, 2)];
    for (const grid of grids) {
      for (let k = 0; k < 2; k++) {
        const labels = p(0.5) ? { x: [], y: [] } : { x: ['A', 'B', 'C'], y: ['r1', 'r2'] };
        const kinds = { x: pick(['category', 'value'] as const), y: pick(['category', 'value'] as const) };
        const readings: Record<string, number> = {};
        if (k === 1) for (let j = 0; j < 3; j++) readings[H.cellKey(int(grid.xDividers.length), int(grid.yDividers.length))] = pick([0.3, 0.9, 1.5, -0.4, 0]);
        const res = H.readHeatmapCells(image, axes, grid, s.scale, labels, kinds, readings);
        g.add('readHeatmapCells', { image: { file: s.file }, proj: spec, placed: enc(s.placed), log: s.log, grid, labels, kinds, readings: Object.entries(readings) }, () => res);
        for (let j = 0; j < 3; j++) {
          const rect = { x: r() * png.width, y: r() * png.height, width: (r() - 0.3) * png.width, height: (r() - 0.3) * png.height };
          const nullAt = p(0.3);
          const toPixel = (x: number, y: number) => (nullAt && x < grid.xDividers[1]! ? null : axes.dataToPixel(x, y));
          g.add('cellKeysInRect', { rows: res.rows.map((row) => ({ col: row.col, row: row.row, xCentre: row.xCentre, yCentre: row.yCentre })), proj: spec, rect, nullBelow: nullAt ? grid.xDividers[1]! : null }, () => H.cellKeysInRect(res.rows, rect, toPixel));
        }
      }
    }
    g.add('readHeatmapCells', { image: { file: s.file }, proj: spec, placed: enc(s.placed), log: s.log, grid: { xDividers: [1], yDividers: [0, 1] }, labels: { x: [], y: [] }, kinds: { x: 'value', y: 'value' }, readings: [] },
      () => H.readHeatmapCells(image, axes, { xDividers: [1], yDividers: [0, 1] }, s.scale, { x: [], y: [] }, { x: 'value', y: 'value' }));
  }
  g.write();
});
