import { test } from 'vitest';
import path from 'node:path';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { readLegendFromDrawing, readLegendFromPixels, sampleInk, swatchFill, whitenColour } from '../../../engine/legendRead';
import { pageToImage, placeDrawing, placeTextItems, type PlacedText } from '../../../engine/drawingPlacement';
import type { PlacedShape } from '../../../algorithms/findLines/fromDrawing';
import { readDrawing, readTextItems, type PdfTextItem } from '../../../engine/pdfDrawing';
import type { Provenance } from '../../../engine/projectFile';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

const ROOT = path.resolve(__dirname, '../../..');
const FIX = 'engine/__tests__/fixtures/vector';
type Box = { x0: number; y0: number; x1: number; y1: number };
type Img = { data: Uint8ClampedArray | Uint8Array; width: number; height: number };

function fnv(values: ArrayLike<number>): number {
  let h = 2166136261;
  for (let i = 0; i < values.length; i++) {
    h ^= values[i]! >>> 0;
    h = Math.imul(h, 16777619) >>> 0;
  }
  return h;
}
const toHex = (d: ArrayLike<number>) => Array.from(d, (v) => v.toString(16).padStart(2, '0')).join('');
/** A palette and one base-36 index per pixel (hex past 36 colors). */
function packed(d: ArrayLike<number>, w: number, h: number): unknown {
  const pal: number[][] = [];
  const keys = new Map<number, number>();
  let idx = '';
  for (let p = 0; p < d.length; p += 4) {
    const k = ((d[p]! << 24) | (d[p + 1]! << 16) | (d[p + 2]! << 8) | d[p + 3]!) >>> 0;
    let j = keys.get(k);
    if (j === undefined) {
      j = pal.length;
      if (j >= 36) return { w, h, hex: toHex(d) };
      keys.set(k, j);
      pal.push([d[p]!, d[p + 1]!, d[p + 2]!, d[p + 3]!]);
    }
    idx += j.toString(36);
  }
  return { w, h, pal, idx };
}

test('golden: engine/legendRead', async () => {
  const g = new Golden('engine_legend_read');
  const r = rng(91);
  const files = new Map<string, Img>();
  /** A repo PNG, or the same scaled by k (nearest pixel, as the unit test scales it). */
  const picture = (file: string, k = 1): Img => {
    const key = `${file}@${k}`;
    if (!files.has(key)) {
      const src = readPng(path.join(ROOT, file));
      if (k === 1) {
        files.set(key, src);
        g.add('pngChecksum', [file], () => ({ width: src.width, height: src.height, hash: fnv(src.data) }));
      } else {
        const W = Math.round(src.width * k), H = Math.round(src.height * k);
        const data = new Uint8ClampedArray(W * H * 4);
        for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
          const from = (Math.min(src.height - 1, Math.floor(y / k)) * src.width + Math.min(src.width - 1, Math.floor(x / k))) * 4;
          data.set(src.data.subarray(from, from + 4), (y * W + x) * 4);
        }
        files.set(key, { data, width: W, height: H });
      }
    }
    return files.get(key)!;
  };
  const pixels = (src: unknown, im: Img, words: { text: string; bbox: Box }[], bx: Box) => {
    g.add('readLegendFromPixels', [words, src, bx], () => readLegendFromPixels(words, im.data, im.width, im.height, bx));
    for (const w of words.slice(0, 4)) {
      const h = w.bbox.y1 - w.bbox.y0;
      const strip = { x0: w.bbox.x0 - 4 * h, y0: w.bbox.y0, x1: w.bbox.x0 - 0.5 * h, y1: w.bbox.y1 };
      g.add('swatchFill', [src, strip], () => swatchFill(im.data, im.width, im.height, strip));
      g.add('sampleInk', [src, strip], () => sampleInk(im.data, im.width, im.height, strip));
      g.add('sampleInk', [src, w.bbox], () => sampleInk(im.data, im.width, im.height, w.bbox));
    }
  };
  const file = (f: string, k = 1) => ({ src: k === 1 ? { file: f } : { file: f, k }, im: picture(f, k) });

  // Drawn figures: every fixture with a legend, its box; the whole page; an empty corner.
  const pdfjs = await import('pdfjs-dist/legacy/build/pdf.mjs');
  const NAMES = ['bars-floating', 'bars-grouped', 'bars-horizontal', 'bars-stacked', 'lines-clipped', 'lines-contour-labels', 'lines-cross', 'lines-dashed',
    'lines-doubled', 'lines-empty-gap', 'lines-errorbars', 'lines-legend-colour', 'lines-legend', 'lines-markers', 'lines-smoothed', 'lines-straight',
    'markers-clipped', 'markers-scatter', 'predashed', 'reverse-mpl-linemarkers', 'reverse-rbase-linemarkers', 'reverse-rgg-linemarkers', 'reverse-lo-linemarkers'];
  for (const name of NAMES) {
    const doc = await pdfjs.getDocument({ data: new Uint8Array(readFileSync(join(FIX, name + '.pdf'))), verbosity: 0 }).promise;
    const page = await doc.getPage(1);
    const vp = page.getViewport({ scale: 3.7 });
    const prov: Provenance = { source: { pageTransform: vp.transform as [number, number, number, number, number, number] } };
    const d = placeDrawing(prov, readDrawing(await page.getOperatorList(), pdfjs.OPS as unknown as Record<string, number>), [])!;
    const text = placeTextItems(prov, readTextItems((await page.getTextContent()).items as PdfTextItem[]));
    const pbox = (b: number[]): Box => {
      const a = pageToImage(prov, [b[0]! - 2, b[1]! - 2])!, c = pageToImage(prov, [b[2]! + 2, b[3]! + 2])!;
      return { x0: Math.min(a.x, c.x), y0: Math.min(a.y, c.y), x1: Math.max(a.x, c.x), y1: Math.max(a.y, c.y) };
    };
    let t: { legend?: { box: number[] }; legend_box?: number[]; box?: number[] } = {};
    try { t = JSON.parse(readFileSync(join(FIX, name + '.truth.json'), 'utf8')); } catch { /* no truth */ }
    const boxes: Box[] = [{ x0: 0, y0: 0, x1: vp.width, y1: vp.height }];
    const lb = t.legend?.box ?? t.legend_box;
    if (lb) boxes.push(pbox(lb), pbox([lb[0]! + 3, lb[1]!, lb[2]!, lb[3]!]));
    if (t.box) { const [, , x1, y1] = t.box as [number, number, number, number]; boxes.push(pbox([x1 - 40, y1 - 25, x1 - 5, y1 - 5])); }
    for (const bx of boxes) {
      const inText = text.filter((p) => p.box.x0 >= bx.x0 && p.box.y0 >= bx.y0 && p.box.x1 <= bx.x1 && p.box.y1 <= bx.y1);
      const hmax = Math.max(0, ...inText.map((p) => p.size));
      // only the pieces the reader could take: inside the box, small enough beside the largest text (the same read)
      const shapes = d.shapes.map((s) => ({
        ...s, subs: s.subs.filter((sp) => {
          if (sp.length < 2) return false;
          const xs = sp.map((p) => p[0]), ys = sp.map((p) => p[1]);
          const b = { x0: Math.min(...xs), y0: Math.min(...ys), x1: Math.max(...xs), y1: Math.max(...ys) };
          return b.x0 >= bx.x0 && b.y0 >= bx.y0 && b.x1 <= bx.x1 && b.y1 <= bx.y1 && b.x1 - b.x0 <= 6 * hmax && b.y1 - b.y0 <= 2 * hmax;
        }),
      })).filter((s) => s.subs.length);
      const rec = { shapes: shapes.map((s) => ({ subs: s.subs, stroked: s.stroked, filled: s.filled, stroke: s.stroke, fill: s.fill })) };
      g.add('readLegendFromDrawing', [rec, inText, bx], () => readLegendFromDrawing(d, text, bx));
    }
  }

  // Seeded drawn legends: swatches, lines, markers on lines (drawn before or after their line), open and closed paths.
  for (let c = 0; c < 80; c++) {
    const shapes: PlacedShape[] = [], text: PlacedText[] = [];
    const size = 8 + r() * 8;
    const n = 1 + Math.floor(r() * 4);
    const col = (): [number, number, number] => [Math.floor(r() * 256), Math.floor(r() * 256), Math.floor(r() * 256)];
    for (let i = 0; i < n; i++) {
      const y = 20 + i * size * 1.6, x = 20;
      const ink = col();
      const len = size * (1 + r() * 2);
      const line: PlacedShape = { subs: [[[x, y], [x + len, y]]], stroked: true, filled: false, stroke: ink, fill: ink, lineWidth: 1, dash: null };
      const m = size * 0.3, mx = x + len / 2 + (r() - 0.5) * size;
      const mk: PlacedShape = { subs: [[[mx - m, y - m], [mx + m, y - m], [mx + m, y + m], [mx - m, y + m], [mx - m, y - m]]], stroked: r() < 0.5, filled: r() < 0.7, stroke: col(), fill: ink, lineWidth: 1, dash: null };
      const sw: PlacedShape = { subs: [[[x, y - size / 2], [x + len, y - size / 2], [x + len, y + size / 2], [x, y + size / 2], [x, y - size / 2]]], stroked: r() < 0.3, filled: true, stroke: [0, 0, 0], fill: ink, lineWidth: 1, dash: null };
      const k = r();
      if (k < 0.3) shapes.push(sw);
      else if (k < 0.5) shapes.push(line);
      else if (k < 0.75) shapes.push(mk, line);
      else shapes.push(line, mk);
      if (r() < 0.1) shapes.push({ ...line, subs: [[[x - size * 4, y], [x - size * 3.5, y]]] });
      if (r() < 0.1) shapes.push({ ...line, stroked: false, filled: false });
      const tx = x + len + size * (0.3 + r() * 0.8);
      text.push({ str: 'S', box: { x0: tx, y0: y - size * 0.6, x1: tx + size * 0.7, y1: y + size * 0.4 }, size });
      if (r() < 0.6) text.push({ str: `eries ${i}`, box: { x0: tx + size * 0.7 + (r() < 0.3 ? size * 0.3 : 0), y0: y - size * 0.6, x1: tx + size * 4, y1: y + size * 0.4 }, size });
    }
    if (r() < 0.3) shapes.push({ subs: [[[10, 10], [200, 10], [200, 20 + n * size * 2], [10, 20 + n * size * 2], [10, 10]]], stroked: true, filled: false, stroke: [0, 0, 0], fill: [0, 0, 0], lineWidth: 1, dash: null });
    const bx = { x0: 0, y0: 0, x1: 300, y1: 300 };
    const rec = { shapes: shapes.map((s) => ({ subs: s.subs, stroked: s.stroked, filled: s.filled, stroke: s.stroke, fill: s.fill })) };
    g.add('readLegendFromDrawing', [rec, text, bx], () => readLegendFromDrawing({ shapes, text: [], pxPerPt: 1 }, text, bx));
  }

  // Pictures: the unit tests' words on their figures.
  {
    const t = JSON.parse(readFileSync(join(FIX, 'bars-grouped.truth.json'), 'utf8'));
    const { src, im } = file(`${FIX}/bars-grouped.png`);
    const H = im.height, k = 2;
    const px = (b: number[]): Box => ({ x0: b[0]! * k, y0: H - b[3]! * k, x1: b[2]! * k, y1: H - b[1]! * k });
    const words = t.legend.entries.map((e: { name: string; text: number[] }) => ({ text: e.name, bbox: px(e.text) }));
    const lb = t.legend.box as number[];
    pixels(src, im, words, px([lb[0]! - 2, lb[1]! - 2, lb[2]! + 2, lb[3]! + 2]));
    pixels(src, im, [{ text: '=', bbox: px([lb[0]! + 2, lb[1]! + 4, lb[0]! + 32, lb[3]! - 4]) }], px(lb));
    pixels(src, im, [...words, { text: '-', bbox: px([lb[0]! + 2, lb[1]! + 4, lb[0]! + 12, lb[1]! + 10]) }], { x0: -20, y0: 0, x1: im.width, y1: im.height });
  }
  const dashed = [
    { text: 'Formulation A', bbox: { x0: 769.5, y0: 544, x1: 860.1, y1: 561 } },
    { text: 'Formulation B', bbox: { x0: 769.0, y0: 566, x1: 858.3, y1: 580 } },
    { text: 'Formulation C', bbox: { x0: 767.7, y0: 586, x1: 858.3, y1: 603 } },
    { text: 'Formulation D', bbox: { x0: 767.7, y0: 607, x1: 858.3, y1: 624 } },
  ];
  {
    const { src, im } = file('samples/xy-dashed-release.png');
    pixels(src, im, dashed, { x0: 716, y0: 538, x1: 872, y1: 634 });
    pixels(src, im, [...dashed, { text: 'na', bbox: { x0: 735.1, y0: 612, x1: 743.3, y1: 619 } }], { x0: 716, y0: 538, x1: 872, y1: 634 });
  }
  {
    const tt = JSON.parse(readFileSync(path.join(ROOT, 'ui/__tests__/fixtures/autoExtract/markers-scatter.truth.json'), 'utf8')) as { legend: number[]; entries: { name: string; text: number[] }[] };
    const { src, im } = file('ui/__tests__/fixtures/autoExtract/markers-scatter.png');
    const L = tt.legend;
    const words = tt.entries.map((e) => ({ text: e.name, bbox: { x0: e.text[0]!, y0: e.text[1]!, x1: e.text[2]!, y1: e.text[3]! } }));
    pixels(src, im, words, { x0: L[0]! - 4, y0: L[1]! - 4, x1: L[2]! + 4, y1: L[3]! + 4 });
  }
  {
    const { src, im } = file('samples/xy-multiseries-modulus.png');
    const at = (text: string, x0: number, y0: number, x1: number, y1: number) => ({ text, bbox: { x0: 765 + x0, y0: 35 + y0, x1: 765 + x1, y1: 35 + y1 } });
    const words = [at('\u4e8c', 28, 16, 30, 30), at('Blend', 57, 12, 92, 31), at('A', 102, 12, 105, 31), at('Blend', 58, 33, 90, 52), at('B', 100, 33, 103, 52),
      at('Blend', 58, 55, 90, 74), at('C', 103, 55, 106, 74), at('\u2026', 30, 80, 32, 91), at('Blend', 58, 75, 91, 95), at('D', 101, 75, 105, 95)];
    pixels(src, im, words, { x0: 765, y0: 35, x1: 885, y1: 140 });
  }
  {
    const { src, im } = file('engine/__tests__/fixtures/errorbars/stata-grouped-bar.png');
    const w = (text: string, x0: number, y0: number, x1: number, y1: number) => ({ text, bbox: { x0, y0, x1, y1 } });
    pixels(src, im, [w('Hispanic', 184, 236, 216, 246), w('Asian', 270, 236, 290, 246), w('Black', 184, 249, 208, 259), w('White', 270, 249, 292, 259)], { x0: 138, y0: 230, x1: 300, y1: 265 });
  }
  for (const k of [1, 0.5, 2, 0.75, 1.5]) {
    const { src, im } = file('engine/__tests__/fixtures/errorbars/r-barplot-skyblue.png', k);
    const w = (text: string, x0: number, y0: number, x1: number, y1: number) => ({ text, bbox: { x0: x0 * k, y0: y0 * k, x1: x1 * k, y1: y1 * k } });
    pixels(src, im, [w('poacee', 1132, 203, 1223, 232), w('sorgho', 1131, 236, 1218, 273)], { x0: 1040 * k, y0: 172 * k, x1: 1250 * k, y1: 297 * k });
  }
  // whitenColour on whole figures and on small pictures
  for (const f of ['samples/xy-multiseries-modulus.png', 'engine/__tests__/fixtures/errorbars/r-barplot-skyblue.png', 'engine/__tests__/fixtures/errorbars/stata-grouped-bar.png']) {
    const im = picture(f);
    const copy = Uint8ClampedArray.from(im.data);
    whitenColour(copy);
    g.add('whitenColour', [{ file: f }], () => ({ hash: fnv(copy), len: copy.length }));
  }
  {
    const rgba = new Uint8ClampedArray([31, 119, 180, 255, 255, 127, 14, 255, 20, 20, 20, 255, 128, 128, 128, 255, 100, 160, 100, 255, 100, 161, 100, 7]);
    const before = toHex(rgba);
    whitenColour(rgba);
    g.add('whitenColour', [{ w: 6, h: 1, hex: before }], () => ({ hex: toHex(rgba) }));
  }

  // Seeded legends: outlined and plain swatches, sample lines (solid, dashed, dotted), markers, glyph blocks for names,
  // in one column or one row, at several sizes, with words read off by a pixel or two and stray reads.
  for (let c = 0; c < 120; c++) {
    const w = 140, h = 30 + Math.floor(r() * 50);
    const d = new Uint8ClampedArray(w * h * 4).fill(255);
    const put = (x: number, y: number, col: number[]) => { if (x >= 0 && y >= 0 && x < w && y < h) d.set([col[0]!, col[1]!, col[2]!, 255], (y * w + x) * 4); };
    const rect = (x0: number, y0: number, x1: number, y1: number, col: number[]) => { for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) put(x, y, col); };
    const inks = [[31, 119, 180], [255, 127, 14], [44, 160, 44], [214, 39, 40], [20, 20, 20], [135, 206, 235], [0, 0, 255]];
    const n = 1 + Math.floor(r() * 3);
    const th = 6 + Math.floor(r() * 6);
    const row = r() < 0.25;
    const words: { text: string; bbox: Box }[] = [];
    for (let i = 0; i < n; i++) {
      const ink = inks[Math.floor(r() * inks.length)]!;
      const x = row ? 4 + i * 45 : 4, y = row ? 8 : 4 + i * (th + 6);
      const kind = r();
      const sw = Math.round(th * (0.8 + r() * 2));
      if (kind < 0.35) { rect(x, y, x + sw, y + th - 1, ink); if (r() < 0.5) { rect(x, y, x + sw, y, [0, 0, 0]); rect(x, y + th - 1, x + sw, y + th - 1, [0, 0, 0]); rect(x, y, x, y + th - 1, [0, 0, 0]); rect(x + sw, y, x + sw, y + th - 1, [0, 0, 0]); } }
      else if (kind < 0.65) { const dash = [1, 2, 4][Math.floor(r() * 3)]!; for (let k = 0; k <= sw; k++) if (dash === 1 || Math.floor(k / dash) % 2 === 0) { put(x + k, y + (th >> 1), ink); if (r() < 0.5) put(x + k, y + (th >> 1) + 1, [ink[0]! / 2 + 127, ink[1]! / 2 + 127, ink[2]! / 2 + 127]); } }
      else { const m = Math.max(2, th >> 1); rect(x + (sw >> 1) - (m >> 1), y + (th >> 1) - (m >> 1), x + (sw >> 1) + (m >> 1), y + (th >> 1) + (m >> 1), ink); if (r() < 0.4) for (let k = 0; k <= sw; k++) put(x + k, y + (th >> 1), ink); }
      // the name: glyph blocks in dark gray
      const tx = x + sw + Math.round(th * (0.6 + r())), tw = 10 + Math.floor(r() * 20);
      for (let gx = tx; gx < tx + tw; gx += 4) rect(gx, y, gx + 2, y + th - 1, [40, 40, 40]);
      const jit = () => (r() < 0.3 ? Math.round((r() - 0.5) * 4) : 0);
      words.push({ text: ['A', 'Blend B', 'n=3', '12', 'x'][Math.floor(r() * 5)]!, bbox: { x0: tx + jit(), y0: y + jit(), x1: tx + tw + jit(), y1: y + th + jit() } });
    }
    if (r() < 0.2) words.push({ text: r() < 0.5 ? '=' : 'na', bbox: { x0: 6, y0: 4 + (th >> 2), x1: 12, y1: 4 + th - (th >> 2) } });
    // recorded once, the reads naming it by number
    const src = { ref: c };
    g.add('image', [c, packed(d, w, h)], () => w * h);
    const bx = r() < 0.8 ? { x0: 0, y0: 0, x1: w - 1, y1: h - 1 } : { x0: 2 + r() * 10, y0: 2, x1: w - 10, y1: h - 2 };
    pixels(src, { data: d, width: w, height: h }, words, bx);
  }
  g.write();
});
