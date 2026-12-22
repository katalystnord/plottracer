import { test } from 'vitest';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { barsFromDrawing } from '../../../engine/barsFromDrawing';
import { pageToImage, placeDrawing } from '../../../engine/drawingPlacement';
import { readDrawing, readTextBoxes, type PdfTextItem } from '../../../engine/pdfDrawing';
import type { Provenance } from '../../../engine/projectFile';
import type { PlacedDrawing, PlacedShape } from '../../../algorithms/findLines/fromDrawing';
import { Golden, rng } from './_golden';

const FIX = 'engine/__tests__/fixtures/vector';
type Pt = [number, number];
type Box = { x0: number; y0: number; x1: number; y1: number };

test('golden: engine/barsFromDrawing', async () => {
  const g = new Golden('engine_bars_from_drawing');
  const r = rng(18);
  let id = 0;
  const pdfjs = await import('pdfjs-dist/legacy/build/pdf.mjs');
  // The bar fixtures as the app reads them; each drawing recorded once, the reads naming it by number.
  for (const name of ['bars-grouped', 'bars-horizontal', 'bars-floating', 'bars-stacked', 'bars-lo', 'bars-rbase', 'bars-rcairo', 'bars-rgg']) {
    const doc = await pdfjs.getDocument({ data: new Uint8Array(readFileSync(join(FIX, name + '.pdf'))), verbosity: 0 }).promise;
    const page = await doc.getPage(1);
    const vp = page.getViewport({ scale: 3.7 });
    const prov: Provenance = { source: { pageTransform: vp.transform as [number, number, number, number, number, number] } };
    const text = readTextBoxes((await page.getTextContent()).items as PdfTextItem[]);
    const d = placeDrawing(prov, readDrawing(await page.getOperatorList(), pdfjs.OPS as unknown as Record<string, number>), text)!;
    const me = id++;
    g.add('drawing', [me, d], () => d.shapes.length);
    let truth: { box?: number[]; horizontal?: boolean; series?: { colour: number[] }[]; swatches?: number[][] } = {};
    try { truth = JSON.parse(readFileSync(join(FIX, name + '.truth.json'), 'utf8')); } catch { /* no truth: the region is the page */ }
    const at = (p: Pt): Pt => { const q = pageToImage(prov, p)!; return [q.x, q.y]; };
    const region: Box = truth.box
      ? (() => { const a = at([truth.box![0]!, truth.box![1]!]), c = at([truth.box![2]!, truth.box![3]!]); return { x0: Math.min(a[0], c[0]), y0: Math.min(a[1], c[1]), x1: Math.max(a[0], c[0]), y1: Math.max(a[1], c[1]) }; })()
      : { x0: vp.width * 0.1, y0: vp.height * 0.1, x1: vp.width * 0.9, y1: vp.height * 0.9 };
    const inks: number[][] = (truth.series ?? []).map((s) => s.colour);
    for (const s of d.shapes) if (s.filled && inks.length < 4 && !inks.some((o) => o.every((v, i) => v === s.fill[i]))) inks.push([...s.fill]);
    const axis = truth.horizontal ? 'y' : 'x';
    const baseAt = axis === 'x' ? region.y1 : region.x0;
    const masks = (truth.swatches ?? []).slice(0, 1).map((b) => { const a = at([b[0]!, b[1]!]), c = at([b[2]!, b[3]!]); return { x0: Math.min(a[0], c[0]) - 5, y0: Math.min(a[1], c[1]) - 5, x1: Math.max(a[0], c[0]) + 5, y1: Math.max(a[1], c[1]) + 5 }; });
    for (const ink of inks) {
      for (const opts of [{ categoryAxis: axis }, { categoryAxis: axis, baseline: { atPixel: baseAt, tolerancePx: 4 } }, { categoryAxis: axis, baseline: { atPixel: baseAt, tolerancePx: 4 }, masks }]) {
        g.add('barsFromDrawing', [me, ink, region, opts], () => barsFromDrawing(d, ink as [number, number, number], region, opts as never));
      }
    }
  }
  // Seeded drawings: rectangles written every way generators write them (closing point, repeated corner, a start
  // half way along a side, painted twice), slanted quads, a background, near and far colors.
  for (let c = 0; c < 120; c++) {
    const pxPerPt = 1 + r() * 4, tol = 0.05 * pxPerPt;
    const shapes: PlacedShape[] = [];
    const INK: [number, number, number] = [31, 119, 180];
    for (let k = 0; k < 2 + Math.floor(r() * 8); k++) {
      const x0 = 50 + r() * 400, y0 = 50 + r() * 300, x1 = x0 + 2 + r() * 40, y1 = y0 + 2 + r() * 200;
      let sp: Pt[] = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
      const q = r();
      if (q < 0.25) sp.push([x0, y0]);
      else if (q < 0.4) sp = [[x0, y0], [x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0], [x0, y0]];
      else if (q < 0.5) sp = [[(x0 + x1) / 2, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0], [(x0 + x1) / 2, y0]];
      else if (q < 0.55) sp = [[x0, y0], [x1, y0 + 10], [x1, y1], [x0, y1]];
      else if (q < 0.6) sp = [[x0, y0], [x1, y0], [x1, y1]];
      else if (q < 0.65) sp = [[x0, y0], [x0 + tol / 2, y0], [x0 + tol / 3, y1], [x0, y1]];
      const col: [number, number, number] = r() < 0.75 ? INK : r() < 0.5 ? [INK[0] + 20, INK[1] - 15, INK[2]] : [200, 50, 50];
      const filled = r() < 0.7;
      shapes.push({ subs: [sp], stroked: !filled || r() < 0.3, filled, stroke: filled ? [0, 0, 0] : col, fill: col, lineWidth: 1, dash: null });
      if (r() < 0.2) shapes.push({ subs: [sp.map(([x, y]) => [x + (r() - 0.5) * tol, y] as Pt)], stroked: true, filled: false, stroke: col, fill: col, lineWidth: 1, dash: null });
    }
    if (r() < 0.4) { const f = 0.78 + r() * 0.15, bw = 435 * f, bh = 340 * f; shapes.push({ subs: [[[60, 45], [60 + bw, 45], [60 + bw, 45 + bh], [60, 45 + bh], [60, 45]]], stroked: false, filled: true, stroke: INK, fill: INK, lineWidth: 0, dash: null }); }
    if (r() < 0.3) shapes.push({ subs: [[[40, 40], [500, 40], [500, 400], [40, 400], [40, 40]]], stroked: false, filled: true, stroke: INK, fill: INK, lineWidth: 0, dash: null });
    const d: PlacedDrawing = { shapes, text: [], pxPerPt };
    const me = id++;
    g.add('drawing', [me, d], () => d.shapes.length);
    const region: Box = { x0: 40 + r() * 20, y0: 40, x1: 480 + r() * 40, y1: 380 + r() * 40 };
    const axis = r() < 0.5 ? 'x' : 'y';
    const opts = { categoryAxis: axis, ...(r() < 0.5 ? { baseline: { atPixel: axis === 'x' ? 250 : 100, tolerancePx: 5 } } : {}), ...(r() < 0.3 ? { masks: [{ x0: 40, y0: 40, x1: 250, y1: 250 }] } : {}) };
    g.add('barsFromDrawing', [me, INK, region, opts], () => barsFromDrawing(d, INK, region, opts as never));
  }
  g.write();
});
