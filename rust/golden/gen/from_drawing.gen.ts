import { test } from 'vitest';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { readDrawing, readTextBoxes, type PdfTextItem } from '../../../engine/pdfDrawing';
import { pageToImage, placeDrawing } from '../../../engine/drawingPlacement';
import type { Provenance } from '../../../engine/projectFile';
import { errorBarsInDrawing, findLinesFromDrawing, markersFromDrawing, type PlacedDrawing, type PlacedShape } from '../../../algorithms/findLines/fromDrawing';
import type { Box } from '../../../algorithms/findLines/ink';
import { Golden, rng } from './_golden';

type Pt = [number, number];
type RGB = [number, number, number];
const FIX = 'engine/__tests__/fixtures/vector';

/** The vector fixtures read as the app reads them (pdf.js, placed at the render scale), each with every stroke and
 * fill color it holds; then seeded drawings with dashes as pieces, repeated markers, error bars and clips. */
test('golden: algorithms/find_lines/from_drawing', async () => {
  const g = new Golden('from_drawing');
  const r = rng(47);
  const pdfjs = await import('pdfjs-dist/legacy/build/pdf.mjs');
  const names = readdirSync(FIX).filter((f) => f.endsWith('.pdf') && readdirSync(FIX).includes(f.replace('.pdf', '.truth.json'))).map((f) => f.replace('.pdf', '')).sort();
  // each drawing is recorded once (a 'drawing' case, its shape count as output); the reads name it by number
  const ids = new Map<PlacedDrawing, number>();
  const add = (d: PlacedDrawing, ink: RGB, box: Box, masks: Box[]) => {
    if (!ids.has(d)) {
      ids.set(d, ids.size);
      g.add('drawing', [ids.get(d), d], () => d.shapes.length);
    }
    g.add('fromDrawing', [ids.get(d), ink, box, masks], () => ({
      lines: findLinesFromDrawing(d, ink, box, { masks }),
      markers: markersFromDrawing(d, ink, box, masks),
      errorBars: errorBarsInDrawing(d, ink, box, masks),
    }));
  };
  let size = 0;
  for (const name of names) {
    const t = JSON.parse(readFileSync(join(FIX, name + '.truth.json'), 'utf8')) as { box?: number[]; legend_box?: number[] | null };
    if (!t.box) continue;
    const doc = await pdfjs.getDocument({ data: new Uint8Array(readFileSync(join(FIX, name + '.pdf'))), verbosity: 0 }).promise;
    const page = await doc.getPage(1);
    const vp = page.getViewport({ scale: 3.7 });
    const prov: Provenance = { source: { pageTransform: vp.transform as [number, number, number, number, number, number] } };
    const drawing = readDrawing(await page.getOperatorList(), pdfjs.OPS as unknown as Record<string, number>);
    const text = readTextBoxes((await page.getTextContent()).items as PdfTextItem[]);
    const placed = placeDrawing(prov, drawing, text);
    if (!placed) continue;
    const at = (p: Pt): Pt => { const q = pageToImage(prov, p)!; return [q.x, q.y]; };
    const boxOf = (b: number[]): Box => {
      const a = at([b[0]!, b[1]!]), c = at([b[2]!, b[3]!]);
      return { x0: Math.min(a[0], c[0]), y0: Math.min(a[1], c[1]), x1: Math.max(a[0], c[0]), y1: Math.max(a[1], c[1]) };
    };
    const n = JSON.stringify(placed).length;
    if (size + n > 1_400_000) continue; // keep the data file small: the biggest drawings are left to the seeded ones
    size += n;
    const box = boxOf(t.box);
    const legend = t.legend_box ? [boxOf(t.legend_box)] : [];
    const inks: RGB[] = [];
    for (const s of placed.shapes) for (const c of [s.stroked ? s.stroke : null, s.filled ? s.fill : null]) {
      if (c && !inks.some((o) => o.every((v, i) => v === c[i]))) inks.push([c[0], c[1], c[2]]);
    }
    for (const ink of inks.slice(0, 4)) {
      add(placed, ink, box, []);
      if (legend.length) add(placed, ink, box, legend);
    }
  }
  // seeded drawings
  const box: Box = { x0: 100, y0: 100, x1: 600, y1: 500 };
  const INK: RGB = [0, 0, 0], RED: RGB = [200, 30, 30];
  const shape = (subs: Pt[][], o: Partial<PlacedShape> = {}): PlacedShape => ({ subs, stroked: true, filled: false, stroke: INK, fill: INK, lineWidth: 1.5, dash: null, ...o });
  for (let k = 0; k < 60; k++) {
    const k2 = 1 + r() * 3;
    const shapes: PlacedShape[] = [];
    const text: Box[] = [];
    const wavy = (x0: number, y0: number, n: number, step: number, amp: number) => Array.from({ length: n }, (_, i) => [x0 + i * step, y0 + amp * Math.sin(i * 0.3)] as Pt);
    // a line broken into pieces, some gaps with text in them, some empty
    for (let q = 0; q < 1 + Math.floor(r() * 3); q++) {
      const y = 150 + r() * 300, amp = r() * 30, col = r() < 0.7 ? INK : RED;
      const lw = [1, 1.5, 0.75, 1.499][Math.floor(r() * 4)]!;
      const dash = r() < 0.2 ? [3, 2] : r() < 0.1 ? [] : null;
      let x = 80 + r() * 40;
      while (x < 620) {
        const n = 3 + Math.floor(r() * 30), step = 1 + r() * 4;
        const sp = wavy(x, y, n, step, amp);
        shapes.push(shape([r() < 0.15 ? sp.reverse() : sp], { stroke: col, lineWidth: lw, dash }));
        const gap = r() * 50 * k2;
        if (r() < 0.5) text.push({ x0: x + n * step + gap / 2 - 3, y0: y - 4, x1: x + n * step + gap / 2 + 3, y1: y + 4 });
        else if (r() < 0.3) shapes.push(shape([[[x + n * step + gap / 2 - 2, y - 2], [x + n * step + gap / 2 + 2, y + 2]]], { stroke: RED }));
        x += n * step + gap;
      }
    }
    // a dashed line as separate short pieces, and ticks side by side
    if (r() < 0.6) {
      const y = 120 + r() * 360, dl = (3 + r() * 4) * k2, gl = (2 + r() * 3) * k2, ang = (r() - 0.5) * 0.5;
      let s = 0;
      for (let i = 0; i < 4 + Math.floor(r() * 30); i++) {
        const a: Pt = [110 + s * Math.cos(ang), y + s * Math.sin(ang)], b: Pt = [110 + (s + dl * (1 + (r() - 0.5) * 0.3)) * Math.cos(ang), y + (s + dl) * Math.sin(ang)];
        shapes.push(shape([r() < 0.3 ? [b, a] : [a, b]]));
        s += dl + gl * (1 + (r() - 0.5) * 0.4);
      }
    }
    for (let i = 0; i < Math.floor(r() * 6); i++) {
      const x = 100 + i * 50;
      shapes.push(shape([[[x, 500], [x, 495]]]));
    }
    // markers: filled and outlined, some painted twice, some ties, one clipped away; error bars through some
    const mk = (cx: number, cy: number, s: number): Pt[] => [[cx - s, cy - s], [cx + s, cy - s], [cx + s, cy + s], [cx - s, cy + s], [cx - s, cy - s]];
    const nm = Math.floor(r() * 12), twice = r() < 0.4;
    for (let i = 0; i < nm; i++) {
      const cx = 120 + r() * 460, cy = 120 + r() * 360, s = 1 + r() * 5 * k2;
      const col = r() < 0.8 ? INK : RED;
      shapes.push(shape([mk(cx, cy, s)], { filled: true, stroked: r() < 0.5, fill: col, stroke: col, clip: r() < 0.1 ? { x0: 0, y0: 0, x1: 200, y1: 200 } : undefined }));
      if (twice) shapes.push(shape([mk(cx, cy, s)], { filled: true, stroked: false, fill: col }));
      if (r() < 0.15) shapes.push(shape([mk(cx, cy, s)], { stroke: col }));
      if (r() < 0.4) {
        const e = 5 + r() * 30;
        shapes.push(shape([r() < 0.5 ? [[cx, cy - e], [cx, cy + e]] : [[cx - e, cy], [cx + e, cy]]], { stroke: col }));
      }
    }
    // the frame, a big closed loop, and a path outside the box
    if (r() < 0.5) shapes.push(shape([[[100, 100], [600, 100], [600, 500], [100, 500], [100, 100]]]));
    if (r() < 0.3) shapes.push(shape([Array.from({ length: 40 }, (_, i) => [350 + 80 * Math.cos(i * 0.1636), 300 + 80 * Math.sin(i * 0.1636)] as Pt).concat([[430, 300]])]));
    if (r() < 0.3) shapes.push(shape([[[99.9, 400], [600.1, 150], [600.1, 150]]], {}), shape([[[80, 300], [300, 80]]]));
    if (r() < 0.2) shapes.push(shape([[[-0.04, -0.04], [700, 700]]]));
    if (r() < 0.2) shapes.push(shape([[]]), shape([[[300, 300]]]));
    const d: PlacedDrawing = { shapes, text, pxPerPt: k2 };
    const masks: Box[] = r() < 0.3 ? [{ x0: 400, y0: 100, x1: 600, y1: 250 }] : [];
    add(d, INK, box, masks);
    if (k % 3 === 0) add(d, RED, box, []);
  }
  g.write();
});
