import { test } from 'vitest';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { boxRoundPoints, drawnFrame, isDataArea, mappedRect, searchArea, withCornerMoved, type Corner, type DataArea } from '../../../engine/dataArea';
import { readAxesFromLabels, type AxesFromLabels, type AxisFromLabels } from '../../../engine/labelCalibration';
import { placeDrawing, placeTextItems } from '../../../engine/drawingPlacement';
import { readDrawing, readTextItems, type PdfTextItem } from '../../../engine/pdfDrawing';
import type { Provenance } from '../../../engine/projectFile';
import type { PlacedDrawing, PlacedShape } from '../../../algorithms/findLines/fromDrawing';
import { Golden, rng } from './_golden';

const FIX = 'engine/__tests__/fixtures/vector';
type Pt = [number, number];

/** Only what drawnFrame looks at: pieces of two to five points (the read is the same, the file far smaller). */
const slim = (d: PlacedDrawing) => ({
  pxPerPt: d.pxPerPt,
  shapes: d.shapes.map((s) => ({ subs: s.subs.filter((sp) => sp.length >= 2 && sp.length <= 5), stroked: s.stroked })).filter((s) => s.subs.length),
});

test('golden: engine/dataArea', async () => {
  const g = new Golden('engine_data_area');
  const r = rng(61);
  const frame = (d: PlacedDrawing, read: AxesFromLabels) => g.add('drawnFrame', [slim(d), read], () => drawnFrame(d, read));
  const pdfjs = await import('pdfjs-dist/legacy/build/pdf.mjs');
  const NAMES = ['labels-linear', 'labels-log', 'labels-negative', 'labels-offset', 'labels-refused', 'labels-twin', 'labels-unpaired',
    'reverse-lo-linemarkers', 'reverse-lo-lines', 'reverse-mpl-dense', 'reverse-mpl-linemarkers', 'reverse-mpl-lines', 'reverse-mpl-scatter',
    'reverse-rbase-line', 'reverse-rbase-linemarkers', 'reverse-rbase-markers', 'reverse-rcairo-line', 'reverse-rcairo-linemarkers',
    'reverse-rcairo-markers', 'reverse-rgg-line', 'reverse-rgg-linemarkers', 'reverse-rgg-markers', 'bars-grouped', 'bars-horizontal', 'heatmap'];
  for (const name of NAMES) {
    const doc = await pdfjs.getDocument({ data: new Uint8Array(readFileSync(join(FIX, name + '.pdf'))), verbosity: 0 }).promise;
    const page = await doc.getPage(1);
    for (const scale of [3.7, 1.3]) {
      const vp = page.getViewport({ scale });
      const prov: Provenance = { source: { pageTransform: vp.transform as [number, number, number, number, number, number] } };
      const d = placeDrawing(prov, readDrawing(await page.getOperatorList(), pdfjs.OPS as unknown as Record<string, number>), [])!;
      const read = readAxesFromLabels(d, placeTextItems(prov, readTextItems((await page.getTextContent()).items as PdfTextItem[])), { width: vp.width, height: vp.height });
      frame(d, read);
      // one axis only, and neither
      const none: AxisFromLabels = { axis: 'y', ok: false, reason: 'r', pairs: [], unused: [] };
      frame(d, { ...read, y: none });
      frame(d, { x: { ...none, axis: 'x' }, y: none, points: null });
    }
  }
  // Seeded drawings: closed and open rectangles, slanted quads, spines meeting at a corner or not, ticks in and out.
  const seg = (a: Pt, b: Pt, stroked = true): PlacedShape => ({ subs: [[a, b]], stroked, filled: !stroked, stroke: [0, 0, 0], fill: [0, 0, 0], lineWidth: 1, dash: null });
  for (let c = 0; c < 300; c++) {
    const k = [0.5, 1, 2, 3.7][Math.floor(r() * 4)]!;
    const shapes: PlacedShape[] = [];
    const x0 = 50 + r() * 50, y0 = 30 + r() * 50, x1 = x0 + 5 + r() * 400, y1 = y0 + 5 + r() * 300;
    const q = r();
    const rect: Pt[] = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    if (q < 0.25) shapes.push({ subs: [[...rect, [x0, y0]]], stroked: r() < 0.7, filled: r() < 0.5, stroke: [0, 0, 0], fill: [255, 255, 255], lineWidth: 1, dash: null });
    else if (q < 0.4) shapes.push({ subs: [rect], stroked: true, filled: false, stroke: [0, 0, 0], fill: [0, 0, 0], lineWidth: 1, dash: null });
    else if (q < 0.5) shapes.push({ subs: [[[x0, y0], [x1, y0 + 0.4], [x1 + 0.3, y1], [x0, y1]]], stroked: true, filled: false, stroke: [0, 0, 0], fill: [0, 0, 0], lineWidth: 1, dash: null });
    else if (q < 0.55) shapes.push({ subs: [[[x0, y0], [x1, y0 + 3], [x1, y1], [x0, y1]]], stroked: true, filled: false, stroke: [0, 0, 0], fill: [0, 0, 0], lineWidth: 1, dash: null });
    else {
      const j = () => (r() < 0.3 ? (r() - 0.5) * 6 * k : 0);
      shapes.push(seg([x0 + j(), y1 + j()], [x1, y1 + (r() < 0.1 ? 0.7 : 0)], r() < 0.9));
      shapes.push(seg([x0 + j(), y0], [x0 + j(), y1 + j()], r() < 0.9));
      if (r() < 0.5) shapes.push(seg([x1, y0], [x1, y1]), seg([x0, y0], [x1, y0]));
    }
    // a second, larger rectangle round it, and a smaller one inside
    if (r() < 0.3) shapes.push({ subs: [[[x0 - 20, y0 - 20], [x1 + 20, y0 - 20], [x1 + 20, y1 + 20], [x0 - 20, y1 + 20], [x0 - 20, y0 - 20]]], stroked: true, filled: false, stroke: [0, 0, 0], fill: [0, 0, 0], lineWidth: 1, dash: null });
    if (r() < 0.3) shapes.push({ subs: [[[x0 + 10, y0 + 10], [x0 + 40, y0 + 10], [x0 + 40, y0 + 40], [x0 + 10, y0 + 40]]], stroked: true, filled: false, stroke: [0, 0, 0], fill: [0, 0, 0], lineWidth: 1, dash: null });
    const ticks = (n: number, axis: 'x' | 'y'): Pt[] => Array.from({ length: n }, (_, i) => {
      const t = i / Math.max(1, n - 1);
      const over = r() < 0.1 ? (r() - 0.5) * 6 * k : 0;
      return axis === 'x' ? [x0 + t * (x1 - x0) + over, y1 + (r() - 0.5) * 2 * k] : [x0 + (r() - 0.5) * 2 * k, y1 - t * (y1 - y0) + over];
    });
    const ax = (axis: 'x' | 'y'): AxisFromLabels => (r() < 0.15
      ? { axis, ok: false, reason: 'r', pairs: [], unused: [] }
      : { axis, ok: true, log: false, side: axis === 'x' ? 'bottom' : 'left', second: null, unused: [],
        pairs: ticks(2 + Math.floor(r() * 4), axis).map((tick, i) => ({ value: i, label: String(i), labelBox: { x0: tick[0], y0: tick[1], x1: tick[0] + 5, y1: tick[1] + 5 }, tick })) });
    frame({ shapes, text: [], pxPerPt: k }, { x: ax('x'), y: ax('y'), points: null });
  }
  // searchArea, isDataArea
  const A: DataArea = { x: 10, y: 20, width: 30, height: 40 }, W: DataArea = { x: 1, y: 2, width: 3, height: 4 };
  for (const [a, b] of [[A, W], [null, W], [A, null], [null, null]] as const) g.add('searchArea', [a, b], () => searchArea(a, b));
  for (const v of [A, null, 5, 'x', [], {}, { x: 1, y: 2, width: 3 }, { x: 1, y: 2, width: 0, height: 4 }, { x: 1, y: 2, width: 3, height: -4 },
    { x: '1', y: 2, width: 3, height: 4 }, { x: 1, y: 2, width: 3, height: 4, extra: true }, { x: -1e9, y: 0, width: 1e-9, height: 1e9 }])
    g.add('isDataArea', [v], () => isDataArea(v));
  for (const v of [{ x: 'NaN', y: 2, width: 3, height: 4 }, { x: 1, y: 2, width: 'Infinity', height: 4 }])
    g.add('isDataArea', [v], () => isDataArea({ ...v, x: v.x === 'NaN' ? NaN : v.x, width: v.width === 'Infinity' ? Infinity : v.width }));
  // withCornerMoved: every corner, dragged inside, past the opposite corner, onto its line, to non-finite places
  for (let c = 0; c < 200; c++) {
    const rect = { x: Math.round(r() * 100), y: Math.round(r() * 100), width: 1 + Math.round(r() * 100), height: 1 + Math.round(r() * 100) };
    const corner = (['tl', 'tr', 'br', 'bl'] as Corner[])[c % 4]!;
    let x = r() * 300 - 50, y = r() * 300 - 50;
    if (c % 13 === 0) x = corner === 'tl' || corner === 'bl' ? rect.x + rect.width : rect.x;
    if (c % 23 === 0) y = corner === 'tl' || corner === 'tr' ? rect.y + rect.height : rect.y;
    if (c % 17 === 0) y = NaN;
    if (c % 19 === 0) x = Infinity;
    g.add('withCornerMoved', [rect, corner, x, y], () => withCornerMoved(rect, corner, x, y));
  }
  // mappedRect: an affine map [a, b, c, d, e, f], x' = a x + b y + e, y' = c x + d y + f
  for (let c = 0; c < 120; c++) {
    const rect = { x: r() * 100, y: r() * 100, width: r() * 100, height: r() * 100 };
    const t = r() * 2 * Math.PI;
    const m = c % 4 === 0 ? [0, -1, 1, 0, 500, 0] : c % 4 === 1 ? [-1, 0, 0, 1, 400, 0] : c % 4 === 2 ? [Math.cos(t), -Math.sin(t), Math.sin(t), Math.cos(t), r() * 50, r() * 50] : [1, 0, 0, 1, 0, 0];
    g.add('mappedRect', [rect, m], () => mappedRect(rect, (px, py) => ({ x: m[0]! * px + m[1]! * py + m[4]!, y: m[2]! * px + m[3]! * py + m[5]! })));
  }
  // boxRoundPoints
  for (let c = 0; c < 80; c++) {
    const n = Math.floor(r() * 5);
    const pts = Array.from({ length: n }, () => ({ px: c % 7 === 0 ? 5 : Math.round(r() * 50), py: c % 11 === 0 ? 5 : Math.round(r() * 50) }));
    g.add('boxRoundPoints', [pts], () => boxRoundPoints(pts));
  }
  g.write();
});
