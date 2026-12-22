import { test } from 'vitest';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { readAxesFromLabels } from '../../../engine/labelCalibration';
import { placeDrawing, placeTextItems, type PlacedText } from '../../../engine/drawingPlacement';
import { readDrawing, readTextItems, type PdfTextItem } from '../../../engine/pdfDrawing';
import type { Provenance } from '../../../engine/projectFile';
import type { PlacedDrawing, PlacedShape } from '../../../algorithms/findLines/fromDrawing';
import { Golden, rng } from './_golden';

const FIX = 'engine/__tests__/fixtures/vector';
type Pt = [number, number];
type Box = { x0: number; y0: number; x1: number; y1: number };
const INK: [number, number, number] = [0, 0, 0];

/** Only what the reader looks at: stroked shapes' two-point pieces (the read is the same, the file far smaller). */
const slim = (d: PlacedDrawing) => ({
  pxPerPt: d.pxPerPt,
  shapes: d.shapes.filter((s) => s.stroked && s.subs.some((sp) => sp.length === 2)).map((s) => ({
    subs: s.subs.filter((sp) => sp.length === 2), stroked: true, ...(s.confidence !== undefined ? { confidence: s.confidence } : {}),
  })),
});

test('golden: engine/labelCalibration', async () => {
  const g = new Golden('engine_label_calibration');
  const read = (d: PlacedDrawing, text: PlacedText[], size: { width: number; height: number }) =>
    g.add('readAxesFromLabels', [slim(d), text, size], () => readAxesFromLabels(d, text, size));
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
      const items = (await page.getTextContent()).items as PdfTextItem[];
      const drawing = placeDrawing(prov, readDrawing(await page.getOperatorList(), pdfjs.OPS as unknown as Record<string, number>), [])!;
      const text = placeTextItems(prov, readTextItems(items));
      read(drawing, text, { width: vp.width, height: vp.height });
      // a crop of the page: what lies outside the picture is not read
      if (scale === 3.7) read(drawing, text, { width: vp.width * 0.6, height: vp.height * 0.8 });
    }
  }
  // a bundled picture's read (detector marks with confidences, OCR text)
  const f = JSON.parse(readFileSync('engine/__tests__/fixtures/corner-label.json', 'utf8'));
  read({ shapes: f.shapes, text: [], pxPerPt: f.pxPerPt }, f.text, f.size);

  // The unit tests' forms: a figure in picture px (1 px a point), X axis at y = 250, Y axis at x = 50.
  type T = PlacedText;
  const seg = (a: Pt, b: Pt, confidence?: number): PlacedShape => ({ subs: [[a, b]], stroked: true, filled: false, stroke: INK, fill: INK, lineWidth: 1, dash: null, ...(confidence !== undefined ? { confidence } : {}) });
  function figure(o: { x?: [number, string[]][]; y?: [number, string[]][]; xTicks?: number[]; yTicks?: number[]; inward?: boolean; top?: [number, string][]; yMidOff?: number; extra?: T[] }) {
    const shapes: PlacedShape[] = [];
    const text: T[] = [...(o.extra ?? [])];
    const piece = (s: string) => (s === ',' || s === '-' || s === '\u2212' ? 3 : 6 * s.length);
    for (const [x, pieces] of o.x ?? []) {
      const w = pieces.reduce((a, s) => a + piece(s), 0);
      let at = x - w / 2;
      for (const s of pieces) {
        const y0 = o.inward ? 248.8 : 258;
        text.push({ str: s, box: { x0: at, y0, x1: at + piece(s), y1: y0 + 10 }, size: 10 });
        at += piece(s);
      }
    }
    for (const x of o.xTicks ?? (o.x ?? []).map(([x]) => x)) shapes.push(o.inward ? seg([x, 250], [x, 246]) : seg([x, 250], [x, 254]));
    for (const [y, pieces] of o.y ?? []) {
      const w = pieces.reduce((a, s) => a + piece(s), 0);
      let at = 42 - w;
      const y1 = y + (o.yMidOff ?? 3.5);
      for (const s of pieces) {
        text.push({ str: s, box: { x0: at, y0: y1 - 10, x1: at + piece(s), y1 }, size: 10 });
        at += piece(s);
      }
    }
    for (const y of o.yTicks ?? (o.y ?? []).map(([y]) => y)) shapes.push(seg([46, y], [50, y]));
    for (const [x, s] of o.top ?? []) {
      shapes.push(seg([x, 20], [x, 16]));
      text.push({ str: s, box: { x0: x - 3 * s.length, y0: 4, x1: x + 3 * s.length, y1: 14 }, size: 10 });
    }
    read({ shapes, text: [], pxPerPt: 1 }, text, { width: 400, height: 300 });
  }
  const xs = (vals: string[][]) => vals.map((p, i): [number, string[]] => [80 + 60 * i, p]);
  const ys = (vals: string[][]) => vals.map((p, i): [number, string[]] => [230 - 50 * i, p]);
  const y012 = ys([['0'], ['1'], ['2']]);
  figure({ x: xs([['0', ',', '05'], ['0', ',', '10'], ['0', ',', '15']]), y: y012 });
  figure({ x: xs([['0,04'], ['0,065'], ['0,09']]), xTicks: [80, 140, 200], y: y012 });
  figure({ x: xs([['0'], ['1,000'], ['2,000']]), y: y012 });
  figure({ x: xs([['0'], ['1'], ['2']]), y: ys([['\u2212', '2'], ['\u2212', '1'], ['0']]) });
  const panel = (top: number) => [0, 250, 500, 750, 1000].map((v, i): [number, string[]] => [top + 100 - 25 * i, [String(v)]]);
  figure({ x: xs([['0'], ['1'], ['2']]), y: [...panel(20), ...panel(125)] });
  figure({ x: xs([['0'], ['1'], ['2']]), y: [...panel(10), ...panel(140)] });
  figure({ x: xs([['0'], ['10'], ['20']]), inward: true, y: y012 });
  figure({ x: xs([['0'], ['1'], ['2']]), y: ys([['0'], ['5'], ['10']]), yMidOff: 2.2 });
  figure({ x: xs([['0'], ['1'], ['2']]), y: y012, top: [[80, '10'], [140, '20'], [200, '30'], [260, '40']] });
  figure({ y: y012, top: [[80, '10'], [140, '20'], [200, '30']] });
  figure({ x: xs([['0'], ['2'], ['4'], ['9'], ['8'], ['10']]), y: y012 });
  figure({ x: xs([['70%'], ['80 %'], ['90%'], ['100%']]), y: y012 });
  figure({ x: xs([['0'], ['1'], ['2']]), y: y012, extra: [{ str: '1e6', box: { x0: 52, y0: 20, x1: 70, y1: 30 }, size: 10 }] });
  figure({ x: xs([['0'], ['1'], ['2']]), y: y012, extra: [{ str: '\u00d7 10^3', box: { x0: 250, y0: 270, x1: 280, y1: 280 }, size: 10 }] });
  figure({ x: xs([['1'], ['10'], ['100'], ['1000']]), y: y012 });
  figure({ x: xs([['5']]), y: y012 });
  figure({});

  // The vetting tests' forms: X marks at y 400..414, labels below, 4 px a point.
  const K = 4, SIZE = 16, AXIS_Y = 400;
  const mark = (x: number, confidence?: number): PlacedShape => seg([x, AXIS_Y], [x, AXIS_Y + 14], confidence);
  const label = (str: string, x: number, more: Partial<PlacedText> = {}): PlacedText => {
    const w = 8 * str.length;
    return { str, box: { x0: x - w / 2, y0: AXIS_Y + 18, x1: x + w / 2, y1: AXIS_Y + 18 + SIZE }, size: SIZE, ...more };
  };
  const XS = [100, 150, 200, 250, 300, 350];
  const readX = (labels: PlacedText[], marks: number[] = XS, conf?: (i: number) => number | undefined) =>
    read({ shapes: marks.map((m, i) => mark(m, conf?.(i))), text: labels.map((l) => l.box), pxPerPt: K }, labels, { width: 500, height: 500 });
  const sure = { confidence: 99 }, unsure = { confidence: 40 };
  readX([label('0', 100, sure), label('10', 150, sure), label('20', 200, sure), label('80', 250, unsure), label('40', 300, sure), label('50', 350, sure)]);
  readX([label('0', 100, sure), label('10', 150, sure), label('20', 200, sure), label('8', 250, { confidence: 40, alternatives: ['30'] }), label('40', 300, sure), label('50', 350, sure)]);
  readX([label('0', 100, sure), label('10', 150, sure), label('20', 200, sure), label('27', 225, unsure), label('30', 250, sure), label('40', 300, sure), label('50', 350, sure)], [...XS, 225]);
  readX([label('0', 100, sure), label('10', 150, unsure), label('20', 200, unsure), label('80', 250, unsure), label('40', 300, unsure), label('50', 350, unsure)]);
  readX([label('0', 100, sure), label('10', 150, sure), label('70', 200, unsure), label('80', 250, unsure), label('90', 300, unsure), label('50', 350, unsure)]);
  readX([label('0', 100, sure), label('10', 150, sure), label('20', 200, sure), label('30', 251.5, unsure), label('40', 300, sure), label('50', 350, sure)], [100, 150, 200, 251.5, 300, 350]);
  readX([label('0', 100, sure), label('10', 150, sure), label('20', 200, sure), label('30', 256, sure), label('40', 300, sure), label('50', 350, sure)], [100, 150, 200, 256, 300, 350]);
  readX([label('0', 100, sure), label('500', 150, sure), label('1,000', 200, sure), label('1,500', 250, sure), label('2,000', 300, sure), label('2,500', 350, sure),
    { str: '10,000', box: { x0: 10, y0: 10, x1: 60, y1: 26 }, size: SIZE, confidence: 99 }]);
  for (const set of [['0', '500', '1.000', '1.500', '2.000', '2.500'], ['0.990', '0.995', '1.000', '1.005', '1.010', '1.015'], ['2.242', '2.244', '2.246', '2.248', '2.250', '2.252'],
    ['0', '1.000.000', '2.000.000', '3.000.000', '4.000.000', '5.000.000'], ['0', '500,5', '1.000,5', '1.500,5', '2.000,5', '2.500,5'], ['0', '10', '20', '30', '40', '50'],
    ['1', '10', '100', '1000', '10000', '100000'], ['1', '10', '100', '500', '10000', '100000'], ['0.1', '0.2', '0.3', '0.9', '0.5', '0.6'], ['1', '2', '4', '8', '16', '32'],
    ['\u22122', '\u22121', '0', '1', '2', '3'], ['0', '0,5', '1', '1,5', '2', '2,5'], ['0', '1 000', '2 000', '3\u2009000', '4\u00a0000', '5\u202f000'], ['a', 'b', '20', '30', '40', 'x']]) {
    readX(set.map((s, i) => label(s, XS[i]!, sure)));
    readX(set.map((s, i) => label(s, XS[i]!, i === 3 ? unsure : sure)));
    readX(set.map((s, i) => label(s, XS[i]!, unsure)));
  }
  // a misread decade on a log axis is corrected too (v2.9.1: the spacing check took the log twice)
  readX([label('1', 100, sure), label('10', 150, sure), label('100', 200, sure), label('8000', 250, unsure), label('10000', 300, sure), label('100000', 350, sure)]);
  readX([label('0.01', 100, sure), label('0.1', 150, sure), label('1', 200, sure), label('70', 250, { confidence: 40, alternatives: ['10'] }), label('100', 300, sure), label('1000', 350, sure)]);
  readX([label('1', 100, sure), label('10', 150, sure), label('100', 200, sure), label('1000', 262, unsure), label('10000', 300, sure), label('100000', 350, sure)], [100, 150, 200, 262, 300, 350]);
  // marks with detector confidence: a weak mark does not anchor
  readX([label('0', 100, sure), label('10', 150, sure), label('20', 200, sure), label('80', 250, sure), label('40', 300, sure), label('50', 350, sure)], XS, (i) => (i < 2 ? 0.3 : 0.9));
  readX([label('0', 100, sure), label('10', 150, sure), label('20', 200, sure), label('80', 250, sure), label('40', 300, sure), label('50', 350, sure)], XS, (i) => (i === 3 ? 0.2 : 0.9));

  // Exponents: "10" with a smaller raised number, "×10" factors, "-10" bases.
  for (const base of ['10', '\u221210', '\u00d710', '\u00d7\u200910']) {
    const shapes: PlacedShape[] = [], text: PlacedText[] = [];
    [0, 1, 2, 3].forEach((e, i) => {
      const x = 80 + 60 * i;
      shapes.push(seg([x, 250], [x, 254]));
      text.push({ str: base, box: { x0: x - 8, y0: 258, x1: x + 4, y1: 270 }, size: 12 });
      text.push({ str: String(e - 1), box: { x0: x + 4.5, y0: 254, x1: x + 10, y1: 262 }, size: 8 });
    });
    for (const [y, s] of [[230, '0'], [180, '1'], [130, '2']] as const) {
      shapes.push(seg([46, y], [50, y]));
      text.push({ str: s, box: { x0: 30, y0: y - 6.5, x1: 36, y1: y + 3.5 }, size: 10 });
    }
    read({ shapes, text: [], pxPerPt: 1 }, text, { width: 400, height: 300 });
  }

  // Seeded figures: random label forms, spacings, gridlines, minor ticks, misreads, noise text, pxPerPt.
  const r = rng(51);
  const pick = <V,>(a: readonly V[]) => a[Math.floor(r() * a.length)]!;
  for (let c = 0; c < 400; c++) {
    const k = pick([0.8, 1, 1.5, 2, 3.7, 4]);
    const size = (6 + r() * 6) * k;
    const W = 500 * k, H = 400 * k;
    const shapes: PlacedShape[] = [], text: PlacedText[] = [];
    const x0 = 60 * k, x1 = 460 * k, y0 = 30 * k, y1 = 350 * k;
    const detector = r() < 0.4;
    const confOf = () => (detector ? Math.round(r() * 1000) / 1000 : undefined);
    const tconf = () => (detector ? Math.round(r() * 100) : undefined);
    const fmt = pick(['int', 'dec', 'comma', 'thou', 'dotthou', 'pct', 'neg', 'log', 'exp', 'unicode']);
    const values = (n: number): string[] => {
      const start = Math.floor(r() * 5) - (fmt === 'neg' ? 4 : 0);
      const step = pick([1, 2, 5, 10, 25, 0.5, 0.25]);
      return Array.from({ length: n }, (_, i) => {
        const v = start * step + i * step;
        switch (fmt) {
          case 'dec': return v.toFixed(2);
          case 'comma': return v.toFixed(1).replace('.', ',');
          case 'thou': return (v * 1000).toLocaleString('en-US');
          case 'dotthou': return (v * 1000).toLocaleString('de-DE');
          case 'pct': return `${v}%`;
          case 'neg': return String(v).replace('-', '\u2212');
          case 'log': return String(10 ** (i + start - 2));
          case 'unicode': return String(v * 1000).replace(/(\d)(\d{3})$/, '$1\u2009$2');
          default: return String(v);
        }
      });
    };
    for (const axis of ['x', 'y'] as const) {
      const n = 2 + Math.floor(r() * 6);
      const vals = values(n);
      const far = axis === 'x' ? r() < 0.8 : r() < 0.2;
      const grid = r() < 0.2;
      const inward = r() < 0.2;
      const len = grid ? (axis === 'x' ? y1 - y0 : x1 - x0) : (3 + r() * 3) * k;
      const lo = axis === 'x' ? x0 : y0, hi = axis === 'x' ? x1 : y1;
      const gap = (hi - lo) / Math.max(1, n - 1) * (0.7 + r() * 0.3);
      const line = axis === 'x' ? (far ? y1 : y0) : far ? x1 : x0;
      for (let i = 0; i < n; i++) {
        const at = lo + i * gap + (r() < 0.1 ? (r() - 0.5) * 8 * k : 0);
        const out = far !== inward ? 1 : -1;
        const a = grid ? (far ? line : line) : line;
        const b = grid ? (far ? line - out * len : line + out * len) : line + out * len * (far ? 1 : -1) * (far ? 1 : 1);
        const conf = confOf();
        if (r() < 0.95) shapes.push(axis === 'x' ? seg([at, a], [at, b], conf) : seg([a, at], [b, at], conf));
        if (r() < 0.05) shapes.push(axis === 'x' ? seg([at, a], [at, b], conf) : seg([a, at], [b, at], conf));
        if (r() < 0.2 && i < n - 1) { const m = at + gap / 2; shapes.push(axis === 'x' ? seg([m, line], [m, line + len / 2]) : seg([line, m], [line - len / 2, m])); }
        let s = vals[i]!;
        if (r() < 0.08) s = String(Math.floor(r() * 100));
        const w = 0.55 * size * s.length;
        const off = (1 + r() * 3) * k;
        const lb: Box = axis === 'x'
          ? (far ? { x0: at - w / 2, y0: line + len + off, x1: at + w / 2, y1: line + len + off + size } : { x0: at - w / 2, y0: line - len - off - size, x1: at + w / 2, y1: line - len - off })
          : (far ? { x0: line + len + off, y0: at - 0.65 * size, x1: line + len + off + w, y1: at + 0.35 * size } : { x0: line - len - off - w, y0: at - 0.65 * size, x1: line - len - off, y1: at + 0.35 * size });
        if (fmt === 'exp') {
          text.push({ str: '10', box: { ...lb, x1: lb.x0 + size }, size, ...(tconf() !== undefined ? { confidence: tconf()! } : {}) });
          text.push({ str: String(i - 1), box: { x0: lb.x0 + size + 0.1 * size, y0: lb.y0 - 0.4 * size, x1: lb.x0 + 1.6 * size, y1: lb.y0 + 0.4 * size }, size: 0.7 * size });
        } else {
          const tc = tconf();
          const alts = detector && r() < 0.3 ? [String(Math.floor(r() * 50)), vals[i]!] : undefined;
          text.push({ str: s, box: lb, size, ...(tc !== undefined ? { confidence: tc } : {}), ...(alts ? { alternatives: alts } : {}) });
        }
      }
    }
    if (r() < 0.3) text.push({ str: pick(['Time (s)', '1e3', '\u00d7 10^4', '42', 'n = 12', '0.5']), box: { x0: r() * W, y0: r() * H, x1: r() * W + 40 * k, y1: r() * H + size }, size });
    if (r() < 0.2) shapes.push(seg([x0, y1], [x1, y1]), seg([x0, y0], [x0, y1]));
    if (r() < 0.1) shapes.push({ subs: [[[x0, y0], [x1, y0], [x1, y1]]], stroked: true, filled: false, stroke: INK, fill: INK, lineWidth: 1, dash: null });
    if (r() < 0.05) shapes.push({ ...seg([100, 100], [100, 200]), stroked: false, filled: true });
    read({ shapes, text: [], pxPerPt: k }, text, { width: W, height: H });
  }
  g.write();
});
