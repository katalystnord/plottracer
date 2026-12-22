// What pdf.js gives today's app of a PDF page (ui/src/pdfRender.ts): the matrix and size of its picture, its drawing
// as engine/pdfDrawing.ts reads it, and its text pieces. Replayed by rust/crates/plottracer-pdf/tests/golden_pdf.rs.
//
// PLOTTRACER_PDFS=<file with a path on each line> and PLOTTRACER_PDFS_OUT=<file> compare on PDFs of your own, the
// first three pages of each, without touching the golden file.
import { it } from 'vitest';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import * as pdfjs from 'pdfjs-dist/legacy/build/pdf.mjs';
import { readDrawing, type PdfOps, type PdfTextItem } from '../../../engine/pdfDrawing.js';

const root = path.resolve(__dirname, '../../..');
const own = process.env['PLOTTRACER_PDFS'];
const six = (v: number): number => (Number.isFinite(v) ? Number(v.toPrecision(10)) : 1e300);

it('pdf pages', async () => {
  const dir = 'engine/__tests__/fixtures/vector';
  const files = own
    ? readFileSync(own, 'utf8').split('\n').filter(Boolean)
    : ['samples/multipage-figures.pdf', ...readdirSync(path.join(root, dir)).filter((f) => f.endsWith('.pdf')).sort().map((f) => `${dir}/${f}`)];
  const cases: unknown[] = [];
  let ms = 0;
  for (const file of files) {
    const data = new Uint8Array(readFileSync(path.resolve(root, file)));
    const base = path.join(root, 'node_modules/pdfjs-dist/');
    let doc;
    try {
      doc = await pdfjs.getDocument({ data, verbosity: 0, standardFontDataUrl: `${base}standard_fonts/`, cMapUrl: `${base}cmaps/`, cMapPacked: true }).promise;
    } catch (e) {
      cases.push({ file, refused: String(e) });
      continue;
    }
    for (let n = 1; n <= Math.min(doc.numPages, own ? 3 : 99); n++) {
      const page = await doc.getPage(n);
      const unit = page.getViewport({ scale: 1 });
      const v = page.getViewport({ scale: Math.min(6, Math.max(1, 3000 / Math.max(unit.width, unit.height))) });
      const t = performance.now();
      const drawing = readDrawing(await page.getOperatorList(), pdfjs.OPS as unknown as PdfOps);
      const items = (await page.getTextContent()).items as PdfTextItem[];
      ms += performance.now() - t;
      const [x0, y0, x1, y1] = page.view as [number, number, number, number];
      cases.push({
        file,
        page: n,
        transform: v.transform.map(six),
        size: [Math.ceil(v.width), Math.ceil(v.height)],
        area: six((x1 - x0) * (y1 - y0)),
        // a shape by its paint and its points' count, first, last and sums: enough to tell any difference
        shapes: drawing.shapes.map((s) => {
          const p = s.subs.flat();
          const sum = (i: 0 | 1): number => p.reduce((a, q) => a + q[i], 0);
          const ends = p.length ? [...p[0]!, ...p[p.length - 1]!, sum(0), sum(1)] : [];
          return [Number(s.stroked), Number(s.filled), s.stroke.map(six), s.fill.map(six), six(s.lineWidth), s.dash ?? null, s.clip?.map(six) ?? null, s.subs.map((q) => q.length), ends.map(six)];
        }),
        pictures: drawing.pictures.map((p) => p.box.map(six)),
        items: items.map((i) => [i.str, i.transform.map(six), six(i.width)]),
      });
    }
    await doc.destroy();
  }
  writeFileSync(process.env['PLOTTRACER_PDFS_OUT'] ?? path.join(root, 'rust/golden/data/pdf.json'), `{"cases":[\n${cases.map((c) => JSON.stringify(c)).join(',\n')}\n]}\n`);
  console.log(`${cases.length} pages, ${(ms / cases.length).toFixed(0)} ms each to read`);
}, 3600000);
