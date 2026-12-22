import { test } from 'vitest';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { barCalibrationFromLabels, calibrationFromLabels, categoryCentresFromLabels, categoryLabelRow } from '../../../engine/axisDetection';
import { readAxesFromLabels, type AxesFromLabels, type AxisFromLabels, type LabelPair } from '../../../engine/labelCalibration';
import { placeDrawing, placeTextItems } from '../../../engine/drawingPlacement';
import { readDrawing, readTextItems, type PdfTextItem } from '../../../engine/pdfDrawing';
import type { Provenance } from '../../../engine/projectFile';
import { Golden, rng } from './_golden';

const FIX = 'engine/__tests__/fixtures/vector';
type Box = { x0: number; y0: number; x1: number; y1: number };
type Frame = { x: number; y: number; width: number; height: number };

/** The read without what these functions never look at (the unused marks), so the file stays small. */
const lean = (a: AxesFromLabels): AxesFromLabels => ({ x: { ...a.x, unused: [] }, y: { ...a.y, unused: [] }, points: null });

test('golden: engine/axisDetection', async () => {
  const g = new Golden('engine_axis_detection');
  const r = rng(71);
  const cal = (read: AxesFromLabels) => g.add('calibrationFromLabels', [lean(read)], () => calibrationFromLabels(read));
  const bar = (read: AxesFromLabels, labels: Box[], frame: Frame | null, horizontal: boolean) =>
    g.add('barCalibrationFromLabels', [lean(read), labels, frame, horizontal], () => barCalibrationFromLabels(read, labels, frame, horizontal));
  const rows = (labels: Box[], frame: Frame, side: 'bottom' | 'left') => {
    g.add('categoryCentresFromLabels', [labels, frame, side], () => categoryCentresFromLabels(labels, frame, side));
    g.add('categoryLabelRow', [labels, frame, side], () => categoryLabelRow(labels, frame, side));
  };
  // the vector fixtures' reads, and their text boxes as category labels
  const pdfjs = await import('pdfjs-dist/legacy/build/pdf.mjs');
  for (const name of ['labels-linear', 'labels-log', 'labels-negative', 'labels-offset', 'labels-refused', 'labels-twin', 'labels-unpaired',
    'reverse-mpl-lines', 'reverse-rbase-line', 'reverse-rcairo-line', 'reverse-rgg-line', 'reverse-lo-lines', 'bars-grouped', 'bars-horizontal', 'bars-lo', 'bars-rbase', 'bars-rgg']) {
    const doc = await pdfjs.getDocument({ data: new Uint8Array(readFileSync(join(FIX, name + '.pdf'))), verbosity: 0 }).promise;
    const page = await doc.getPage(1);
    const vp = page.getViewport({ scale: 3.7 });
    const prov: Provenance = { source: { pageTransform: vp.transform as [number, number, number, number, number, number] } };
    const d = placeDrawing(prov, readDrawing(await page.getOperatorList(), pdfjs.OPS as unknown as Record<string, number>), [])!;
    const text = placeTextItems(prov, readTextItems((await page.getTextContent()).items as PdfTextItem[]));
    const read = readAxesFromLabels(d, text, { width: vp.width, height: vp.height });
    cal(read);
    const boxes = text.map((t) => t.box);
    const frame = { x: vp.width * 0.15, y: vp.height * 0.1, width: vp.width * 0.75, height: vp.height * 0.7 };
    for (const horizontal of [false, true]) {
      bar(read, boxes, frame, horizontal);
      bar(read, boxes, null, horizontal);
    }
    rows(boxes, frame, 'bottom');
    rows(boxes, frame, 'left');
  }
  // the unit tests' forms
  const pair = (value: number, tick: [number, number]): LabelPair => ({ value, label: String(value), labelBox: { x0: tick[0] - 5, y0: tick[1] + 5, x1: tick[0] + 5, y1: tick[1] + 15 }, tick });
  const axis = (a: 'x' | 'y', pairs: LabelPair[], log = false): AxisFromLabels => ({ axis: a, ok: true, log, pairs, unused: [], side: a === 'x' ? 'bottom' : 'left', second: null });
  const refused = (a: 'x' | 'y'): AxisFromLabels => ({ axis: a, ok: false, reason: 'only one number was read along it', pairs: [], unused: [] });
  const read = (x: AxisFromLabels, y: AxisFromLabels): AxesFromLabels => ({ x, y, points: null });
  const xC = axis('x', [pair(0, [100, 400]), pair(50, [300, 400]), pair(100, [500, 400])]);
  const yC = axis('y', [pair(0, [100, 400]), pair(1000, [100, 250]), pair(2000, [100, 100])]);
  const x = axis('x', [pair(10, [150, 400]), pair(20, [300, 400]), pair(30, [450, 400])]);
  const y = axis('y', [pair(5, [100, 350]), pair(10, [100, 200]), pair(15, [100, 100])], true);
  for (const [a, b] of [[xC, yC], [x, y], [xC, y], [xC, refused('y')], [refused('x'), refused('y')], [refused('x'), yC], [axis('x', [pair(3, [5, 5])]), yC],
    [axis('x', [pair(0, [102, 401]), pair(9, [400, 401])]), yC], [axis('x', [pair(0, [103, 401]), pair(9, [400, 401])]), yC]] as const) cal(read(a, b));
  const FRAME = { x: 100, y: 50, width: 400, height: 300 };
  const label = (cx: number, cy: number, w = 30, h = 12): Box => ({ x0: cx - w / 2, y0: cy - h / 2, x1: cx + w / 2, y1: cy + h / 2 });
  rows([label(400, 365), label(150, 365), label(250, 365), label(350, 365)], FRAME, 'bottom');
  rows([label(150, 365), label(240, 365, 20), label(268, 365, 20), label(400, 365), label(300, 395, 200)], FRAME, 'bottom');
  rows([label(150, 365), label(300, 365), label(450, 365), label(70, 200), label(70, 100)], FRAME, 'bottom');
  rows([label(70, 160), label(70, 140), label(70, 120), label(70, 100)], { x: 100, y: 90, width: 300, height: 80 }, 'left');
  rows([label(70, 100), label(70, 200), label(70, 300), label(20, 200, 12, 100)], FRAME, 'left');
  rows([label(80, 200)], FRAME, 'bottom');
  rows([], FRAME, 'bottom');
  const yRead = (ps: [number, number][]): AxisFromLabels => axis('y', ps.map(([py, v]) => pair(v, [100, py])));
  const notRead = refused('x');
  bar(read(notRead, yRead([[350, 0], [250, 10], [150, 20], [50, 30]])), [label(150, 365), label(250, 365), label(350, 365), label(450, 365)], FRAME, false);
  bar(read(notRead, refused('y')), [label(150, 365), label(450, 365)], FRAME, false);
  const xNumbers = axis('x', [0, 10, 20, 30].map((v, i) => ({ value: v, label: String(v), labelBox: label(150 + 100 * i, 365), tick: [150 + 100 * i, 350] as [number, number] })));
  bar(read(xNumbers, refused('y')), [label(150, 365), label(250, 365), label(350, 365), label(450, 365), label(70, 100), label(70, 200)], FRAME, false);
  bar(read(notRead, refused('y')), [], FRAME, false);
  bar(read(xNumbers, refused('y')), [label(70, 100), label(70, 200), label(70, 300)], FRAME, true);
  bar(read(xNumbers, yRead([[350, 0], [50, 30]])), [label(70, 100), label(70, 200), label(70, 300)], FRAME, true);
  // the chart-element detector's own boxes on a shipped figure
  const fixture = JSON.parse(readFileSync('engine/__tests__/fixtures/figdet/bar-grouped-viability.predict.json', 'utf8')) as { detections: { cls: string; box: [number, number, number, number]; score: number }[] };
  const box = (b: [number, number, number, number]) => ({ x0: b[0], y0: b[1], x1: b[2], y1: b[3] });
  const plot = box(fixture.detections.find((d) => d.cls === 'plot_area')!.box);
  const pf = { x: plot.x0, y: plot.y0, width: plot.x1 - plot.x0, height: plot.y1 - plot.y0 };
  for (const cls of ['x_tick_label', 'y_tick_label']) {
    const labels = fixture.detections.filter((d) => d.cls === cls && d.score >= 0.5).map((d) => box(d.box));
    rows(labels, pf, 'bottom');
    rows(labels, pf, 'left');
  }
  // seeded reads and label rows
  for (let c = 0; c < 300; c++) {
    const ax = (a: 'x' | 'y'): AxisFromLabels => {
      if (r() < 0.25) return refused(a);
      const n = r() < 0.1 ? 1 : 2 + Math.floor(r() * 5);
      const ps = Array.from({ length: n }, (_, i): LabelPair => pair(Math.round(r() * 100), a === 'x' ? [100 + r() * 400, 400 + (r() - 0.5) * 4] : [100 + (r() - 0.5) * 4, 400 - r() * 300]));
      if (r() < 0.3) ps[0] = pair(0, [100 + (r() - 0.5) * 8, 400 + (r() - 0.5) * 8]);
      return axis(a, ps, r() < 0.3);
    };
    const rd = read(ax('x'), ax('y'));
    cal(rd);
    const fr = { x: 80 + r() * 40, y: 40 + r() * 40, width: 300 + r() * 100, height: 200 + r() * 100 };
    const side = r() < 0.5 ? 'bottom' : 'left';
    const n = Math.floor(r() * 7);
    const h = 8 + r() * 8;
    const labels: Box[] = [];
    for (let i = 0; i < n; i++) {
      const t = (i + 0.5) / n;
      const out = r() < 0.15 ? 3 * h : r() * 0.5 * h;
      const w = 10 + r() * 40;
      if (side === 'bottom') { const cx = fr.x + t * fr.width; const y0 = fr.y + fr.height + out; labels.push({ x0: cx - w / 2, y0, x1: cx + w / 2, y1: y0 + h }); }
      else { const cy = fr.y + t * fr.height; const x1 = fr.x - out; labels.push({ x0: x1 - w, y0: cy - h / 2, x1, y1: cy + h / 2 }); }
      if (r() < 0.15) { const l = labels[labels.length - 1]!; labels.push(side === 'bottom' ? { ...l, x0: l.x1 + h * 0.3, x1: l.x1 + h * 0.3 + 20 } : { ...l, y0: l.y1 + h * 0.3, y1: l.y1 + h * 1.3 }); }
    }
    if (r() < 0.2) labels.push({ x0: fr.x - 300, y0: 0, x1: fr.x - 250, y1: 10 });
    rows(labels, fr, side);
    bar(rd, labels, r() < 0.1 ? null : fr, side === 'left');
  }
  g.write();
});
