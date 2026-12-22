import { test } from 'vitest';
import path from 'node:path';
import { readFileSync } from 'node:fs';
import {
  atCorners, axisLinesNear, cropTexts, inkBox, labelBands, labelCrops, labelTexts, labelTicks, legendFromDetections, onAxisLines, pictureAxes,
  type BandWord, type CropRead, type Detection,
} from '../../../engine/pictureAxes';
import type { AxesFromLabels, AxisFromLabels, LabelPair } from '../../../engine/labelCalibration';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

const ROOT = path.resolve(__dirname, '../../..');
type Box = { x0: number; y0: number; x1: number; y1: number };

/** FNV-1a over bytes; the Rust test computes the same, so the decoders are checked against each other. */
function fnv(values: ArrayLike<number>): number {
  let h = 2166136261;
  for (let i = 0; i < values.length; i++) {
    h ^= values[i]! >>> 0;
    h = Math.imul(h, 16777619) >>> 0;
  }
  return h;
}

test('golden: engine/pictureAxes', () => {
  const g = new Golden('engine_picture_axes');
  const r = rng(81);
  const box = (x0: number, y0: number, x1: number, y1: number): Box => ({ x0, y0, x1, y1 });
  const imgs = new Map<string, ReturnType<typeof readPng>>();
  const img = (file: string) => {
    if (!imgs.has(file)) {
      const im = readPng(path.join(ROOT, file));
      imgs.set(file, im);
      g.add('pngChecksum', [file], () => ({ width: im.width, height: im.height, hash: fnv(im.data) }));
    }
    return imgs.get(file)!;
  };
  /** Every step on one input, so each is checked apart and together. */
  const all = (dets: Detection[], reads: CropRead[][], words: BandWord[][], size: { width: number; height: number }, file?: string) => {
    const crops = labelCrops(dets, size);
    const bands = labelBands(dets, size);
    g.add('labelCrops', [dets, size], () => crops);
    g.add('cropTexts', [crops, reads], () => cropTexts(crops, reads));
    g.add('labelBands', [dets, size], () => bands);
    const texts = labelTexts(crops, reads, bands, words);
    g.add('labelTexts', [crops, reads, bands, words], () => texts);
    g.add('labelTicks', [texts, dets, 1.3], () => labelTicks(texts, dets, 1.3));
    g.add('legendFromDetections', [dets], () => legendFromDetections(dets));
    g.add('pictureAxes', [dets, reads, words, size, null], () => pictureAxes(dets, reads, words, size));
    if (file) {
      const im = img(file);
      g.add('pictureAxes', [dets, reads, words, size, file], () => pictureAxes(dets, reads, words, size, im));
      g.add('axisLinesNear', [file, dets], () => axisLinesNear(im, dets));
      for (const t of texts.slice(0, 6)) g.add('inkBox', [file, t.box], () => inkBox(im, t.box));
    }
  };

  // The unit tests' figure: labels 12 px high, 9 px under the X axis and 9 px left of the Y axis.
  const size = { width: 500, height: 400 };
  const PLOT: Detection = { cls: 'plot_area', box: box(100, 50, 450, 300), score: 0.99 };
  function figure(xs: string[], ys: string[], score = 0.9): { dets: Detection[]; text: Map<string, string> } {
    const dets: Detection[] = [PLOT];
    const text = new Map<string, string>();
    xs.forEach((s, i) => {
      const x = 100 + 50 * i;
      const b = box(x - 4 * s.length, 309, x + 4 * s.length, 321);
      dets.push({ cls: 'x_tick_label', box: b, score });
      text.set(`${Math.round(b.x0) - 1},${Math.round(b.y0) - 1}`, s);
    });
    ys.forEach((s, i) => {
      const y = 300 - 50 * i;
      const b = box(91 - 8 * s.length, y - 6, 91, y + 6);
      dets.push({ cls: 'y_tick_label', box: b, score });
      text.set(`${Math.round(b.x0) - 1},${Math.round(b.y0) - 1}`, s);
    });
    return { dets, text };
  }
  const readAll = (dets: Detection[], text: Map<string, string>, conf = 95): CropRead[][] =>
    labelCrops(dets, size).map((c) => c.turns.map(() => ({ text: text.get(`${c.box.x0},${c.box.y0}`) ?? '', confidence: conf })));
  const noBand = (dets: Detection[]) => labelBands(dets, size).map(() => [] as BandWord[]);
  {
    const { dets, text } = figure(['0', '2', '4', '6', '8'], ['0', '10', '20', '30', '40']);
    all(dets, readAll(dets, text), noBand(dets), size);
    const mis = [...dets, ...[100, 157, 193, 260, 290].map((x): Detection => ({ cls: 'x_tick', box: box(x - 3, 297, x + 3, 303), score: 0.95 }))];
    all(mis, readAll(mis, text), noBand(mis), size);
    const crops = labelCrops(dets, size);
    const i = crops.findIndex((c) => text.get(`${c.box.x0},${c.box.y0}`) === '6' && c.box.y0 > 300);
    const reads = readAll(dets, text);
    reads[i] = [{ text: '8', confidence: 40 }];
    all(dets, reads, noBand(dets), size);
    const unsure = readAll(dets, text, 50);
    unsure[i] = [{ text: '8', confidence: 40 }];
    all(dets, unsure, noBand(dets), size);
    const kept = dets.filter((d) => !(d.cls === 'x_tick_label' && (Math.abs((d.box.x0 + d.box.x1) / 2 - 200) < 1 || Math.abs((d.box.x0 + d.box.x1) / 2 - 300) < 1)));
    const words = labelBands(kept, size).map((b) => (b.axis === 'x'
      ? [['4', 200], ['8', 300]].map(([s, x]) => ({ text: String(s), confidence: 96, bbox: box(((x as number) - 4 - b.box.x0) * b.factor, (309 - b.box.y0) * b.factor, ((x as number) + 4 - b.box.x0) * b.factor, (321 - b.box.y0) * b.factor) }))
      : [{ text: '20', confidence: 70, bbox: box((80 - b.box.x0) * b.factor, (194 - b.box.y0) * b.factor, (91 - b.box.x0) * b.factor, (206 - b.box.y0) * b.factor) },
        { text: '25', confidence: 99, bbox: box((80 - b.box.x0) * b.factor, (144 - b.box.y0) * b.factor, (91 - b.box.x0) * b.factor, (156 - b.box.y0) * b.factor) }]));
    all(kept, readAll(kept, text), words, size);
    for (const [xs, ys] of [[['10', '20', '30', '40', '50'], ['70%', '75%', '80%', '85%', '90%']], [['10', '20', '30', '40', '50'], ['a', 'b', 'c', 'd', 'e']],
      [['10', '20', '30', '40', '50'], ['a', 'b', '70', 'd', 'e']], [['0', '2', '4'], ['0', '10', '20']], [['1', '10', '100', '1000'], ['0', '5', '10']]]) {
      const f = figure(xs!, ys!);
      all(f.dets, readAll(f.dets, f.text), noBand(f.dets), size);
    }
    const right = [...dets, ...[300, 250, 200, 150].map((y): Detection => ({ cls: 'y_tick_label', box: box(456, y - 6, 470, y + 6), score: 0.9 }))];
    all(right, readAll(right, text), noBand(right), size);
    const top = [...dets, ...[150, 250].map((x): Detection => ({ cls: 'x_tick_label', box: box(x - 6, 30, x + 6, 42), score: 0.9 }))];
    all(top, readAll(top, text), noBand(top), size);
    all([], [], [], size);
    // legends
    for (const extra of [[{ cls: 'legend_area', box: box(300, 60, 440, 120), score: 0.8 }, { cls: 'legend_area', box: box(310, 70, 430, 110), score: 0.9 }],
      [{ cls: 'legend_marker', box: box(300, 60, 310, 70), score: 0.8 }, { cls: 'legend_label', box: box(312, 58, 380, 72), score: 0.6 }, { cls: 'legend_label', box: box(312, 78, 390, 92), score: 0.4 }],
      [{ cls: 'legend_marker', box: box(300, 60, 300, 70), score: 0.8 }]] as Detection[][]) g.add('legendFromDetections', [extra], () => legendFromDetections(extra));
  }
  // The tick fixtures: a plot box a few px off every edge, read with and without the pixels.
  for (const name of ['ticks-out', 'ticks-in', 'ticks-inout', 'histogram-ticks-out', 'groups-brackets']) {
    const file = `algorithms/__tests__/fixtures/ticks/${name}.png`;
    const truth = JSON.parse(readFileSync(path.join(ROOT, `algorithms/__tests__/fixtures/ticks/${name}.truth.json`), 'utf8')) as { axes: Record<'x' | 'y', { from: [number, number]; to: [number, number] }> };
    const im = img(file);
    const xLine = truth.axes.x.from[1], yLine = truth.axes.y.from[0], right = truth.axes.x.to[0], top = truth.axes.y.from[1];
    for (const off of [5, -3, 9, 14]) {
      const rough: Detection = { cls: 'plot_area', box: box(yLine + off, top + off, right - off, xLine - off), score: 0.99 };
      all([rough], [], [], { width: im.width, height: im.height }, file);
    }
  }
  // The bundled reads of real pictures.
  for (const fx of ['strip-plot-corner', 'scatter-label-boxes']) {
    const f = JSON.parse(readFileSync(path.join(ROOT, `engine/__tests__/fixtures/${fx}.json`), 'utf8'));
    all(f.dets, f.cropReads, f.bandWords, f.size, fx === 'scatter-label-boxes' ? 'samples/scatter-crosslink-modulus.png' : undefined);
  }
  // The detector's boxes on shipped figures, read with the labels' text unknown (empty reads) and with made-up words.
  for (const [fx, file] of [['bar-grouped-viability', 'samples/bar-grouped-viability.png'], ['xy-stress-strain', 'samples/xy-stress-strain.png']] as const) {
    const p = JSON.parse(readFileSync(path.join(ROOT, `engine/__tests__/fixtures/figdet/${fx}.predict.json`), 'utf8')) as { detections: { cls: string; box: [number, number, number, number]; score: number }[] };
    const dets: Detection[] = p.detections.map((d) => ({ cls: d.cls, box: box(...d.box), score: d.score }));
    const im = img(file);
    const sz = { width: im.width, height: im.height };
    const crops = labelCrops(dets, sz);
    all(dets, crops.map((c) => c.turns.map(() => ({ text: '', confidence: 0 }))), labelBands(dets, sz).map(() => []), sz, file);
    all(dets, crops.map((c, i) => c.turns.map((t) => ({ text: String(i * 10 + t), confidence: 60 + (i % 4) * 10 }))), labelBands(dets, sz).map(() => []), sz, file);
  }
  // onAxisLines and atCorners on reads made here.
  const pair = (value: number, tick: [number, number]): LabelPair => ({ value, label: String(value), labelBox: box(tick[0] - 4, tick[1] + 9, tick[0] + 4, tick[1] + 21), tick });
  const ax = (a: 'x' | 'y', pairs: LabelPair[], log = false): AxisFromLabels => ({ axis: a, ok: true, log, pairs, unused: [], side: a === 'x' ? 'bottom' : 'left', second: null });
  const no = (a: 'x' | 'y'): AxisFromLabels => ({ axis: a, ok: false, reason: 'r', pairs: [], unused: [] });
  for (let c = 0; c < 200; c++) {
    const n = 1 + Math.floor(r() * 6);
    const xs = Array.from({ length: n }, (_, i) => pair([0, 2, 4, 6, 8, 10][i]! * (c % 3 === 0 ? 0.01 : 1), [100 + 50 * i + (r() - 0.5) * 2, 300]));
    const logY = r() < 0.3;
    const ys = Array.from({ length: 2 + Math.floor(r() * 4) }, (_, i) => pair(logY ? 10 ** (i - (r() < 0.2 ? 1 : 0)) : [0, 10, 20, 30, 40, 50][i]! * (c % 5 === 0 ? 1000 : 1), [100, 300 - 50 * i + (r() - 0.5) * 2]));
    if (r() < 0.1) ys.push(pair(ys[0]!.value, [100, 320]));
    const read: AxesFromLabels = {
      x: r() < 0.1 ? no('x') : ax('x', xs, r() < 0.05), y: r() < 0.1 ? no('y') : ax('y', ys, logY),
      points: r() < 0.6 ? [{ px: 100, py: 300, x: 0, y: 0 }, { px: 400, py: 300, x: 6, y: 0 }, { px: 100, py: 300, x: 0, y: 0 }, { px: 100, py: 100, x: 0, y: 40 }] : null,
    };
    const lines = { x: r() < 0.7 ? 300 + (r() - 0.5) * 8 : null, y: r() < 0.7 ? 100 + (r() - 0.5) * 8 : null, right: null, top: null };
    g.add('onAxisLines', [read, lines], () => onAxisLines(read, lines));
    const corners = { x0: 80 + r() * 30, y0: 50 + r() * 20, x1: 400 + r() * 30, y1: 290 + r() * 20 };
    g.add('atCorners', [read, corners], () => atCorners(read, corners));
  }
  // Seeded figures: scores either side of the thresholds, misreads, alternatives, sideways crops, strip words.
  for (let c = 0; c < 90; c++) {
    const pa = box(60 + r() * 80, 30 + r() * 40, 380 + r() * 100, 260 + r() * 80);
    const dets: Detection[] = [{ cls: 'plot_area', box: pa, score: 0.5 + r() * 0.5 }];
    if (r() < 0.2) dets.push({ cls: 'plot_area', box: box(pa.x0 + 10, pa.y0, pa.x1, pa.y1 - 10), score: r() });
    const text = new Map<string, string>();
    const h = 8 + r() * 10;
    const nx = Math.floor(r() * 7), ny = Math.floor(r() * 7);
    const sx = [1, 2, 5, 10, 0.5][Math.floor(r() * 5)]!;
    for (let i = 0; i < nx; i++) {
      const s = String(i * sx), x = pa.x0 + (i / Math.max(1, nx - 1)) * (pa.x1 - pa.x0);
      const b = box(x - 0.3 * h * s.length, pa.y1 + 4 + r() * 6, x + 0.3 * h * s.length, 0);
      b.y1 = b.y0 + h;
      dets.push({ cls: 'x_tick_label', box: b, score: r() < 0.15 ? 0.3 + r() * 0.2 : 0.5 + r() * 0.5 });
      text.set(`${Math.max(0, Math.round(b.x0) - 1)},${Math.max(0, Math.round(b.y0) - 1)}`, r() < 0.1 ? String(Math.floor(r() * 100)) : s);
    }
    const sideways = r() < 0.3;
    for (let i = 0; i < ny; i++) {
      const s = String(i * sx * 10), y = pa.y1 - (i / Math.max(1, ny - 1)) * (pa.y1 - pa.y0);
      const w = sideways ? h : 0.6 * h * s.length, hh = sideways ? 0.6 * h * s.length : h;
      const b = box(pa.x0 - 4 - r() * 6 - w, y - hh / 2, 0, y + hh / 2);
      b.x1 = b.x0 + w;
      dets.push({ cls: 'y_tick_label', box: b, score: r() < 0.15 ? 0.3 + r() * 0.2 : 0.5 + r() * 0.5 });
      text.set(`${Math.max(0, Math.round(b.x0) - 1)},${Math.max(0, Math.round(b.y0) - 1)}`, s);
    }
    if (r() < 0.3) dets.push({ cls: 'x_tick', box: box(pa.x0 - 2, pa.y1 - 3, pa.x0 + 2, pa.y1 + 3), score: 0.9 });
    const crops = labelCrops(dets, size);
    const reads = crops.map((cr) => cr.turns.map((t, k) => ({
      text: k === 0 || r() < 0.5 ? (text.get(`${cr.box.x0},${cr.box.y0}`) ?? (r() < 0.5 ? ' ' : 'x')) + (r() < 0.05 ? ' ' : '') : String(Math.floor(r() * 9)),
      confidence: Math.round(30 + r() * 70),
    })));
    if (reads.length && r() < 0.2) reads.pop();
    const bands = labelBands(dets, size);
    const words = bands.map((b) => (r() < 0.5 ? [] : Array.from({ length: 1 + Math.floor(r() * 3) }, () => {
      const x = r() * (b.box.x1 - b.box.x0) * b.factor, y = r() * (b.box.y1 - b.box.y0) * b.factor;
      return { text: r() < 0.1 ? '  ' : String(Math.floor(r() * 50)), confidence: Math.round(r() * 100), bbox: box(x, y, x + 20 * b.factor, y + h * b.factor) };
    })));
    all(dets, reads, words, size);
  }
  g.write();
});
