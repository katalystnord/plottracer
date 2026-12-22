/**
 * What today's app reads off its figures through the ONNX models, for the Rust (crates/plottracer-models) to match:
 * `ui/src/ocrClient.ts` itself, over the reader's own thread (`ui/electron-ocr.cjs`) on the native CPU runtime.
 *
 * The renderer's one browser step, pixels to PNG bytes through a canvas, is stood in for by a PNG writer; every
 * figure here is opaque, for which the two are the same.
 */
import { test, vi } from 'vitest';
import path from 'node:path';
import zlib from 'node:zlib';
import { createRequire } from 'node:module';
import { readdirSync, writeSync } from 'node:fs';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden } from './_golden';

process.env.PLOTTRACER_ORT = 'cpu';
const ROOT = path.resolve(__dirname, '../../..');
const require = createRequire(import.meta.url);
const ocr = require(path.join(ROOT, 'ui/electron-ocr.cjs'));

const CRC = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
const chunk = (kind: string, body: Buffer) => {
  const b = Buffer.concat([Buffer.from(kind, 'ascii'), body]);
  let c = 0xffffffff;
  for (const v of b) c = CRC[(c ^ v) & 255]! ^ (c >>> 8);
  const out = Buffer.alloc(b.length + 8);
  out.writeUInt32BE(body.length, 0);
  b.copy(out, 4);
  out.writeUInt32BE((c ^ 0xffffffff) >>> 0, b.length + 4);
  return out;
};
function png(im: { data: ArrayLike<number>; width: number; height: number }): string {
  const head = Buffer.alloc(13);
  head.writeUInt32BE(im.width, 0);
  head.writeUInt32BE(im.height, 4);
  head.set([8, 6, 0, 0, 0], 8);
  const stride = im.width * 4;
  const raw = Buffer.alloc(im.height * (stride + 1));
  const src = Buffer.from(im.data as Uint8Array);
  for (let y = 0; y < im.height; y++) src.copy(raw, y * (stride + 1) + 1, y * stride, (y + 1) * stride);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', head), chunk('IDAT', zlib.deflateSync(raw, { level: 1 })), chunk('IEND', Buffer.alloc(0))]).toString('base64');
}

class FakeImageData {
  constructor(public data: Uint8ClampedArray, public width: number, public height: number) {}
}
vi.stubGlobal('ImageData', FakeImageData);
vi.stubGlobal('document', {
  createElement: () => {
    let held: FakeImageData | null = null;
    return { getContext: () => ({ putImageData: (d: FakeImageData) => (held = d) }), toDataURL: () => `data:image/png;base64,${png(held!)}` };
  },
});
vi.stubGlobal('window', {
  electronAPI: {
    readText: (b: string, o: object) => ocr.readText(b, 30000, o),
    classifyFigure: (b: string) => ocr.classifyFigure(b),
    detectChartElements: (b: string, o: object) => ocr.detectChartElements(b, 30000, o),
  },
});

const figures = [
  ...['samples', 'engine/__tests__/fixtures/ocr', 'engine/__tests__/fixtures/colorbars', 'engine/__tests__/fixtures/errorbars', 'ui/__tests__/fixtures/autoExtract', 'algorithms/__tests__/fixtures/findLines'].flatMap((d) =>
    readdirSync(path.join(ROOT, d)).filter((f) => f.endsWith('.png')).sort().map((f) => `${d}/${f}`)),
];

test('golden: the models', async () => {
  const client = await import('../../../ui/src/ocrClient');
  const { suggestGraphType } = await import('../../../engine/figureType');
  const g = new Golden('models');
  const ms: Record<string, number[]> = {};
  const timed = async <T,>(what: string, f: () => Promise<T>): Promise<T> => {
    const t = performance.now();
    const out = await f();
    (ms[what] ??= []).push(performance.now() - t);
    return out;
  };
  for (const file of figures) {
    const im = readPng(path.join(ROOT, file)) as unknown as ImageData;
    const scores = await timed('classify', () => ocr.classifyFigure(png(im)));
    g.add('suggest', [file], () => ({ own: scores.own, docling: scores.docling, type: suggestGraphType(scores.own, scores.docling).type }));
    const dets = await timed('detect', () => client.detectChartElements(im));
    if ('error' in dets) throw new Error(dets.error);
    // the tail of the 300 is noise near zero; the lowest score anything reads is 0.3
    g.add('detect', [file], () => dets.filter((d) => d.score >= 0.1));
    const axes = await timed('axes', () => client.readPictureAxes(im));
    g.add('pictureAxes', [file], () => axes);
    const whole = { x: 0, y: 0, width: im.width, height: im.height };
    for (const whitenColour of [false, true]) {
      const words = await timed('region', () => client.readRegionWords(im.data, im.width, im.height, whole, { whitenColour }));
      g.add('regionWords', [file, whole, whitenColour], () => words);
    }
    const plot = dets.find((d) => d.cls === 'plot_area');
    for (const along of ['x', 'y'] as const) {
      const labels = dets.filter((d) => d.cls === `${along}_tick_label` && d.score >= 0.5).map((d) => d.box);
      if (!plot || labels.length < 2) continue;
      const x0 = Math.floor(Math.min(...labels.map((b) => b.x0)) - 3), y0 = Math.floor(Math.min(...labels.map((b) => b.y0)) - 3);
      const x1 = Math.ceil(Math.max(...labels.map((b) => b.x1)) + 3), y1 = Math.ceil(Math.max(...labels.map((b) => b.y1)) + 3);
      const band = { x: x0, y: y0, width: x1 - x0, height: y1 - y0 };
      const axisAt = along === 'x' ? plot.box.y1 : plot.box.x0;
      const [from, to] = along === 'x' ? [plot.box.x0, plot.box.x1] : [plot.box.y0, plot.box.y1];
      const dividers = Array.from({ length: labels.length + 1 }, (_, i) => {
        const at = from + ((to - from) * i) / labels.length;
        return along === 'x' ? { x: at, y: axisAt } : { x: axisAt, y: at };
      });
      for (const angle of [null, 0]) {
        const read = await timed(angle === null ? 'band, angle measured' : 'band', () => client.readBandAtAngle(im, band, dividers, along, axisAt, angle ?? undefined));
        g.add('band', [file, band, dividers, along, axisAt, angle], () => read);
      }
    }
  }
  g.write();
  for (const [k, v] of Object.entries(ms)) {
    v.sort((a, b) => a - b);
    writeSync(2, `${k}: ${v.length} times, median ${v[v.length >> 1]!.toFixed(0)} ms, total ${(v.reduce((a, b) => a + b, 0) / 1000).toFixed(1)} s\n`);
  }
  writeSync(2, `memory ${Math.round(process.memoryUsage().rss / 1048576)} MB\n`);
  await ocr.shutdownOcr();
}, 3600000);
