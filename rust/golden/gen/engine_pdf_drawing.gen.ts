import { test } from 'vitest';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { figureKind, figureKindLine, readDrawing, readTextItems, type FigureKind, type PdfTextItem, type Pt } from '../../../engine/pdfDrawing';
import { pageToImage } from '../../../engine/drawingPlacement';
import type { ImageEdit } from '../../../engine/imageEdit';
import type { Provenance } from '../../../engine/projectFile';
import { Golden, rng } from './_golden';

const FIX = 'engine/__tests__/fixtures/vector';

/** The operator list cut down to what readDrawing reads: operators it ignores change nothing, so they are left out,
 * and the arguments of those whose arguments it ignores are dropped. */
const READ = ['save', 'restore', 'transform', 'paintFormXObjectBegin', 'paintFormXObjectEnd', 'setStrokeRGBColor', 'setFillRGBColor',
  'setLineWidth', 'setDash', 'setGState', 'paintImageXObject', 'paintInlineImageXObject', 'paintImageXObjectRepeat', 'constructPath',
  'stroke', 'closeStroke', 'fillStroke', 'eoFillStroke', 'closeFillStroke', 'closeEOFillStroke', 'fill', 'eoFill', 'clip', 'eoClip', 'endPath',
  'moveTo', 'lineTo', 'curveTo', 'curveTo2', 'curveTo3', 'closePath', 'rectangle'];
const WITH_ARGS = new Set(['transform', 'paintFormXObjectBegin', 'setStrokeRGBColor', 'setFillRGBColor', 'setLineWidth', 'setDash', 'setGState', 'constructPath']);

test('golden: engine/pdfDrawing', async () => {
  const g = new Golden('engine_pdf_drawing');
  const r = rng(27);
  const pdfjs = await import('pdfjs-dist/legacy/build/pdf.mjs');
  const OPS = pdfjs.OPS as unknown as Record<string, number>;
  const table = Object.fromEntries(READ.map((k) => [k, OPS[k]!]));
  const byNumber = new Map(READ.map((k) => [OPS[k]!, k]));
  const names = ['drawn', 'picture', 'heatmap', 'partly-over', 'partly-inset', 'sparse', 'gstate', 'bars-grouped', 'bars-stacked', 'lines-clipped',
    'lines-dashed', 'lines-markers', 'labels-log', 'reverse-rbase-line', 'reverse-rcairo-markers', 'reverse-lo-lines', 'predashed',
    'figverify/fig_mpl', 'figverify/fig_plotly', 'figverify/fig_pgfplots', 'figverify/r_ggplot_cairo'];
  let id = 0;
  let size = 0;
  for (const name of names) {
    const doc = await pdfjs.getDocument({ data: new Uint8Array(readFileSync(join(FIX, name + '.pdf'))), verbosity: 0 }).promise;
    const page = await doc.getPage(1);
    const vp = page.getViewport({ scale: 2 });
    const list = await page.getOperatorList();
    const fnArray: number[] = [];
    const argsArray: unknown[] = [];
    list.fnArray.forEach((f: number, i: number) => {
      const n = byNumber.get(f);
      if (!n) return;
      fnArray.push(f);
      argsArray.push(WITH_ARGS.has(n) ? list.argsArray[i] : null);
    });
    const ops = { fnArray, argsArray };
    const drawing = readDrawing(ops, table);
    const n = JSON.stringify(ops).length + JSON.stringify(drawing).length;
    if (size + n > 2_400_000) continue;
    size += n;
    const me = id++;
    g.add('readDrawing', [me, ops, table], () => drawing);
    const [x0, y0, x1, y1] = page.view as number[];
    const pageArea = (x1! - x0!) * (y1! - y0!);
    const W = Math.ceil(vp.width), H = Math.ceil(vp.height);
    const edits: ImageEdit[][] = [
      [],
      [{ kind: 'crop', fromWidth: W, fromHeight: H, rect: { x: Math.round(W * 0.2), y: Math.round(H * 0.1), width: Math.round(W * 0.5), height: Math.round(H * 0.6) } }],
      [{ kind: 'rotate-cw', fromWidth: W, fromHeight: H }, { kind: 'rotate', deg: 3.5, fromWidth: H, fromHeight: W }],
    ];
    for (const e of edits) {
      const prov: Provenance = { source: { pageTransform: vp.transform as [number, number, number, number, number, number] }, edits: e };
      const size2 = e.length === 1 ? { w: Math.round(W * 0.5), h: Math.round(H * 0.6) } : e.length === 2 ? { w: H, h: W } : { w: W, h: H };
      g.add('figureKind', [me, vp.transform, e, size2.w, size2.h, pageArea], () => {
        const k = figureKind(drawing, (q: Pt) => pageToImage(prov, q), size2.w, size2.h, pageArea);
        return { kind: k, line: figureKindLine(k) };
      });
    }
    const items = (await page.getTextContent()).items as PdfTextItem[];
    const plain = items.filter((t) => 'str' in t).map((t) => ({ str: t.str, transform: [...t.transform], width: t.width }));
    g.add('readTextItems', [plain], () => readTextItems(plain));
  }
  // seeded operator lists: nesting, clips, alpha, dashes in the graphics state, curves of every form, pictures
  const P = (k: string) => table[k]!;
  for (let c = 0; c < 120; c++) {
    const fnArray: number[] = [];
    const argsArray: unknown[] = [];
    const push = (k: string, a: unknown = null) => { fnArray.push(P(k)); argsArray.push(a); };
    const v = () => Math.round((r() * 400 - 50) * 4) / 4;
    for (let s = 0; s < 3 + Math.floor(r() * 14); s++) {
      const q = r();
      if (q < 0.08) push('save');
      else if (q < 0.14) push('restore');
      else if (q < 0.2) push('transform', [1 + r(), r() < 0.3 ? r() : 0, r() < 0.3 ? -r() : 0, r() < 0.2 ? -1 : 1, v(), v()]);
      else if (q < 0.23) push('paintFormXObjectBegin', [r() < 0.5 ? [2, 0, 0, 2, 10, 10] : null, null]);
      else if (q < 0.25) push('paintFormXObjectEnd');
      else if (q < 0.3) push(r() < 0.5 ? 'setStrokeRGBColor' : 'setFillRGBColor', [Math.floor(r() * 256), Math.floor(r() * 256), Math.floor(r() * 256)]);
      else if (q < 0.33) push('setLineWidth', [r() * 3]);
      else if (q < 0.36) push('setDash', [r() < 0.5 ? [3, 2] : [], 0]);
      else if (q < 0.4) push('setGState', [[['LW', r() * 2], ['D', [r() < 0.5 ? [1, 1] : [], 0]], ['CA', r() < 0.3 ? 0 : 1], ['ca', r() < 0.3 ? 0 : 0.5], ['Font', 'x']].filter(() => r() < 0.6)]);
      else if (q < 0.44) push(['paintImageXObject', 'paintInlineImageXObject', 'paintImageXObjectRepeat'][Math.floor(r() * 3)]!);
      else if (q < 0.75) {
        const sub: number[] = [], co: number[] = [];
        for (let k = 0; k < 1 + Math.floor(r() * 5); k++) {
          const t = r();
          if (t < 0.25) { sub.push(P('moveTo')); co.push(v(), v()); }
          else if (t < 0.5) { sub.push(P('lineTo')); co.push(v(), v()); }
          else if (t < 0.6) { sub.push(P('curveTo')); co.push(v(), v(), v(), v(), v(), v()); }
          else if (t < 0.67) { sub.push(P('curveTo2')); co.push(v(), v(), v(), v()); }
          else if (t < 0.74) { sub.push(P('curveTo3')); co.push(v(), v(), v(), v()); }
          else if (t < 0.85) sub.push(P('closePath'));
          else { sub.push(P('rectangle')); co.push(v(), v(), r() * 50, r() * 50); }
        }
        push('constructPath', [sub, co, null]);
      } else if (q < 0.9) push(['stroke', 'closeStroke', 'fillStroke', 'eoFillStroke', 'closeFillStroke', 'closeEOFillStroke', 'fill', 'eoFill'][Math.floor(r() * 8)]!);
      else if (q < 0.95) push(r() < 0.5 ? 'clip' : 'eoClip');
      else push('endPath');
    }
    const ops = { fnArray, argsArray };
    const me = id++;
    const drawing = readDrawing(ops, table);
    g.add('readDrawing', [me, ops, table], () => drawing);
    const m = [1 + r(), 0, 0, -1 - r(), 10, 500];
    const area = r() < 0.5 ? 1e9 : 300 * 300;
    g.add('figureKind', [me, m, [], 400, 400, area], () => {
      const prov: Provenance = { source: { pageTransform: m as never } };
      const k = figureKind(drawing, (q: Pt) => pageToImage(prov, q), 400, 400, area);
      return { kind: k, line: figureKindLine(k) };
    });
  }
  // figureKindLine on every kind and cover, including the rounding of the stated share
  for (const kind of ['drawn', 'picture', 'partly', 'none'] as const) {
    for (const cover of [0, 0.04, 0.05, 0.149, 0.15, 0.25, 0.35, 0.45, 0.55, 0.599, 0.6, 0.95]) {
      const k: FigureKind = { kind, shapes: 3, pictureCover: cover };
      g.add('figureKindLine', [k], () => figureKindLine(k));
    }
  }
  g.add('figureKindLine', [null], () => figureKindLine(null));
  // text items: rotated, zero-scale, blank strings
  const items: PdfTextItem[] = [];
  for (let i = 0; i < 80; i++) {
    const ang = r() < 0.5 ? 0 : r() * Math.PI * 2, s = r() < 0.05 ? 0 : 5 + r() * 10;
    items.push({ str: ['10', ' ', '', 'Label', '\u00a0', ' x '][Math.floor(r() * 6)]!, transform: [s * Math.cos(ang), s * Math.sin(ang), -s * Math.sin(ang), s * Math.cos(ang), r() * 500, r() * 500], width: r() * 40 });
  }
  g.add('readTextItems', [items], () => readTextItems(items));
  g.write();
});
