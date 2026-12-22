import { test } from 'vitest';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pageToImage, placeDrawing, placeTextItems, placeThroughEdits, sharpRenderTransform } from '../../../engine/drawingPlacement';
import { readDrawing, readTextBoxes, readTextItems, type PageDrawing, type PdfTextItem } from '../../../engine/pdfDrawing';
import type { ImageEdit } from '../../../engine/imageEdit';
import type { Provenance } from '../../../engine/projectFile';
import { Golden, rng } from './_golden';

const FIX = 'engine/__tests__/fixtures/vector';

test('golden: engine/drawingPlacement', async () => {
  const g = new Golden('engine_drawing_placement');
  const r = rng(19);
  const ri = (n: number) => Math.floor(r() * n);
  const randomEdits = (W: number, H: number): ImageEdit[] => {
    const out: ImageEdit[] = [];
    let w = W, h = H;
    for (let k = 0; k < ri(4); k++) {
      const q = r();
      if (q < 0.3) {
        const rect = { x: ri(w / 3), y: ri(h / 3), width: Math.max(1, ri(w / 2)), height: Math.max(1, ri(h / 2)) };
        out.push({ kind: 'crop', fromWidth: w, fromHeight: h, rect });
        w = rect.width; h = rect.height;
      } else if (q < 0.7) {
        const kind = (['rotate-cw', 'rotate-ccw', 'flip-h', 'flip-v'] as const)[ri(4)]!;
        out.push({ kind, fromWidth: w, fromHeight: h });
        if (kind.startsWith('rotate')) [w, h] = [h, w];
      } else {
        const deg = (r() - 0.5) * 20;
        out.push({ kind: 'rotate', deg, fromWidth: w, fromHeight: h });
      }
    }
    return out;
  };
  // seeded drawings in 0-1 and 0-255 colors, with clips and dashes; text boxes; placements with and without a page render
  for (let c = 0; c < 120; c++) {
    const scale = 1 + r() * 3;
    const pageTransform = r() < 0.1 ? undefined : ([scale, 0, 0, -scale, 0, 800 * scale] as [number, number, number, number, number, number]);
    const edits = randomEdits(600 * scale, 800 * scale);
    const prov: Provenance = { source: pageTransform ? { pageTransform } : {}, edits };
    const big = r() < 0.4;
    const drawing: PageDrawing = {
      shapes: Array.from({ length: ri(4) }, () => ({
        subs: Array.from({ length: 1 + ri(2) }, () => Array.from({ length: 1 + ri(4) }, () => [r() * 600, r() * 800] as [number, number])),
        stroked: r() < 0.7,
        filled: r() < 0.4,
        stroke: big ? [ri(256), ri(256), ri(256)] : [r(), r(), r()],
        fill: big ? [ri(256), ri(256), ri(256)] : [r(), r() < 0.2 ? 1 : r(), 0],
        lineWidth: r() * 2,
        dash: r() < 0.2 ? [2, 1] : null,
        clip: r() < 0.3 ? [r() * 100, r() * 100, 300 + r() * 300, 400 + r() * 400] : null,
      })),
      pictures: [],
    };
    const text = Array.from({ length: ri(3) }, () => [r() * 500, r() * 700, 500 + r() * 50, 700 + r() * 50] as [number, number, number, number]);
    const p: [number, number] = [r() * 600, r() * 800];
    g.add('pageToImage', [pageTransform ?? null, edits, p], () => pageToImage(prov, p));
    g.add('placeThroughEdits', [edits, { x: p[0], y: p[1] }], () => placeThroughEdits(edits, { x: p[0], y: p[1] }));
    g.add('placeDrawing', [pageTransform ?? null, edits, drawing, text], () => placeDrawing(prov, drawing, text));
    const items = text.map((b, k) => ({ str: `t${k}`, box: b, size: 5 + r() * 5 }));
    g.add('placeTextItems', [pageTransform ?? null, edits, items], () => placeTextItems(prov, items));
    const unit: [number, number, number, number, number, number] = r() < 0.1 ? [1, 2, 2, 4, 0, 0] : [1, 0, 0, -1, 0, 800];
    const region = { x: r() * 100, y: r() * 100, width: 200, height: 150 };
    const sc = [1, 2, 3.7][ri(3)]!;
    g.add('sharpRenderTransform', [pageTransform ?? null, edits, unit, region, sc], () => sharpRenderTransform(prov, unit, region, sc));
  }
  // a real page: the bars figure as pdf.js reads it, placed through a crop and a turn
  const pdfjs = await import('pdfjs-dist/legacy/build/pdf.mjs');
  for (const name of ['bars-horizontal', 'labels-linear']) {
    const doc = await pdfjs.getDocument({ data: new Uint8Array(readFileSync(join(FIX, name + '.pdf'))), verbosity: 0 }).promise;
    const page = await doc.getPage(1);
    const vp = page.getViewport({ scale: 3.7 });
    const drawing = readDrawing(await page.getOperatorList(), pdfjs.OPS as unknown as Record<string, number>);
    const items = (await page.getTextContent()).items as PdfTextItem[];
    const text = readTextBoxes(items);
    const pt = vp.transform as [number, number, number, number, number, number];
    for (const edits of [[], randomEdits(vp.width, vp.height)] as ImageEdit[][]) {
      const prov: Provenance = { source: { pageTransform: pt }, edits };
      g.add('placeDrawing', [pt, edits, drawing, text], () => placeDrawing(prov, drawing, text));
      const ti = readTextItems(items);
      g.add('placeTextItems', [pt, edits, ti], () => placeTextItems(prov, ti));
    }
  }
  g.write();
});
