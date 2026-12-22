import { test, vi } from 'vitest';
import { gzipSync as nodeGzip } from 'node:zlib';
import { zipSync, gzipSync, strToU8, unzipSync } from 'fflate';
import {
  serializeProjectZip,
  deserializeProjectZip,
  serializeMultiFigureZip,
  deserializeMultiFigureZip,
  isMultiFigureContainer,
  isZipContainer,
  isGzip,
  isTarArchive,
  isTarOrGzippedTar,
  gunzipBounded,
  gunzipIfGzip,
} from '../../../engine/projectContainer';
import { serializeProject, serializeMultiFigureProject, deserializeProject, deserializeMultiFigureProject } from '../../../engine/projectFile';
import { bytesToBase64 } from '../../../engine/base64';
import { Golden, rng } from './_golden';

/**
 * engine/projectContainer.ts. Archives are compared as a reader sees them: entries in order with method, flags and
 * DOS time and date from the local headers, then every entry's uncompressed bytes (base64). Deflated bytes are not
 * compared (fflate's and miniz_oxide's legitimately differ). Reads record what the project loader returned, with
 * the project written back as text. Gunzip cases record the inflated bytes (for `stopAt`, the first `limit` of
 * them and whether there were more) or which refusal. Run with TZ=UTC.
 */
const NOW = Date.UTC(2024, 2, 5, 12, 30, 17);

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Raw = any;

function describeZip(bytes: Uint8Array) {
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const entries: unknown[] = [];
  let o = 0;
  while (o + 30 <= bytes.length && dv.getUint32(o, true) === 0x04034b50) {
    const csize = dv.getUint32(o + 18, true);
    const nl = dv.getUint16(o + 26, true);
    entries.push({
      name: new TextDecoder().decode(bytes.subarray(o + 30, o + 30 + nl)),
      method: dv.getUint16(o + 8, true),
      flags: dv.getUint16(o + 6, true),
      time: dv.getUint16(o + 10, true),
      date: dv.getUint16(o + 12, true),
    });
    o += 30 + nl + dv.getUint16(o + 28, true) + csize;
  }
  const files = unzipSync(bytes);
  return { entries, files: Object.entries(files).map(([n, d]) => [n, bytesToBase64(d)]) };
}

const sessionOf = (p: Raw): never =>
  ({ getAxes: () => p.axes, getCategoryAxis: () => p.categoryAxis, getHeatmapLayer: () => p.heatmapLayer, getNotDataRegions: () => p.notDataRegions, getDataArea: () => p.dataArea, getDatasets: () => p.datasets }) as never;

function describeProject(res: Raw): unknown {
  if ('error' in res) return res;
  const out = serializeProject(sessionOf(res), res.imageDataURL, res.imageFileName, { measurements: res.measurements, scale: res.measureScale }, res.provenance, undefined, { appVersion: res.appVersion, savedAt: res.savedAt });
  return {
    configId: res.configId,
    notice: res.notice ?? null,
    text: JSON.stringify(out),
    source: res.sourceDocument ? { mime: res.sourceDocument.mime, name: res.sourceDocument.name ?? null, bytes: bytesToBase64(res.sourceDocument.bytes) } : null,
  };
}

function describeMulti(res: Raw): unknown {
  if ('error' in res) return res;
  return {
    figures: res.figures.map((f: Raw) => ({ name: f.name, figure: describeProject(f) })),
    activeFigure: res.activeFigure,
    source: res.sourceDocument ? { mime: res.sourceDocument.mime, name: res.sourceDocument.name ?? null, bytes: bytesToBase64(res.sourceDocument.bytes) } : null,
  };
}

const tryOut = (f: () => unknown): unknown => {
  try {
    return f();
  } catch (e) {
    return { __throws__: (e as Error).name === 'ZipTooLargeError' ? 'TooLarge' : 'Damaged' };
  }
};

test('golden: engine/project_container', () => {
  if (process.env.TZ !== 'UTC') throw new Error('run with TZ=UTC');
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  try {
    const g = new Golden('engine_project_container');
    const r = rng(2506);
    const int = (n: number) => Math.floor(r() * n);
    const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;
    const chance = (p: number) => r() < p;
    const bytes = (n: number) => Uint8Array.from({ length: n }, () => int(256));
    const b64 = (u: Uint8Array) => bytesToBase64(u);

    const plotData = (type: string): Raw => ({
      version: [4, 2],
      axesColl: [
        type === 'BarAxes'
          ? { name: 'B', type, calibrationPoints: [{ px: 100, py: 500, dx: 0, dy: '0' }, { px: 100, py: 200, dx: 0, dy: '100' }], hasBaseline: true, baselineValue: 0 }
          : { name: 'XY', type: 'XYAxes', calibrationPoints: [{ px: 100, py: 500, dx: '0', dy: '' }, { px: 500, py: 500, dx: '10', dy: '' }, { px: 100, py: 500, dx: '', dy: '0' }, { px: 100, py: 200, dx: '', dy: '5' }] },
      ],
      datasetColl: [{ name: 'S', axesName: type === 'BarAxes' ? 'B' : 'XY', colorRGB: [1, 2, 3, 255], data: Array.from({ length: 1 + int(5) }, () => ({ x: Math.round(r() * 5000) / 10, y: Math.round(r() * 5000) / 10 })) }],
      measurementColl: [],
    });
    const MIMES = ['image/png', 'image/jpeg', 'image/gif', 'image/bmp', 'image/webp', 'image/svg+xml', 'image/tiff', 'application/pdf', 'image/x-icon'];
    const rawProject = (): Raw => {
      const p: Raw = { plotTracerProject: 1, image: { dataURL: `data:${pick(MIMES)};base64,${b64(bytes(int(40)))}` }, plotData: plotData(pick(['XYAxes', 'BarAxes'])) };
      if (chance(0.5)) p.image.fileName = pick(['fig.png', '', 'Ω.png']);
      if (chance(0.4)) p.measurements = [{ id: 'm1', tool: 'distance', points: [{ x: 1, y: 2 }, { x: 3, y: 4 }], label: 'd' }];
      if (chance(0.3)) p.provenance = { source: { name: 'paper.pdf', page: 2 } };
      if (chance(0.3)) p.appVersion = '2.9.0';
      return p;
    };
    const srcOf = (): Raw => (chance(0.5) ? { mime: pick(['application/pdf', 'image/tiff', 'text/plain']), bytes: bytes(int(60)), ...(chance(0.6) ? { name: pick(['paper.pdf', '']) } : {}) } : undefined);
    const srcJson = (s: Raw) => (s ? { mime: s.mime, name: s.name ?? null, bytes: b64(s.bytes) } : null);

    // single-figure archives written and read back
    for (let i = 0; i < 70; i++) {
      const raw = rawProject();
      const base = deserializeProject(raw);
      if ('error' in base) continue;
      const src = srcOf();
      const stamp = chance(0.5) ? { appVersion: '3.0.0', savedAt: '2026-12-22T00:00:00.000Z' } : undefined;
      const file = serializeProject(sessionOf(base), raw.image.dataURL, raw.image.fileName, undefined, base.provenance, src, stamp);
      if ('error' in file) continue;
      const zip = serializeProjectZip(file);
      g.add('serializeProjectZip', [raw, srcJson(src), stamp ?? null, NOW], () => ('error' in zip ? zip : { zip: describeZip(zip), read: describeProject(deserializeProjectZip(zip)), multi: isMultiFigureContainer(zip) }));
    }
    for (const url of ['data:image/png,abc', 'nope', 'data:;base64,AA==', 'data:a,b;base64,AA==', 'data:image/png;base64,']) {
      const raw = { ...rawProject(), image: { dataURL: 'data:image/png;base64,AA==' } };
      const base = deserializeProject(raw) as Raw;
      const file = serializeProject(sessionOf(base), url, undefined) as Raw;
      g.add('serializeProjectZipUrl', [raw, url, NOW], () => {
        const zip = serializeProjectZip(file);
        return 'error' in zip ? zip : { zip: describeZip(zip), read: describeProject(deserializeProjectZip(zip)) };
      });
    }

    // crafted archives
    const enc = (o: unknown) => strToU8(typeof o === 'string' ? o : JSON.stringify(o));
    const okJson = (extra: Raw = {}) => ({ ...rawProject(), image: { path: 'image.png', mime: 'image/png', fileName: 'f.png' }, ...extra });
    const crafted: Record<string, Uint8Array>[] = [
      {},
      { 'other.json': enc('{}') },
      { 'project.json': enc('{not json') },
      { 'project.json': enc('\ufeff' + JSON.stringify(okJson())), 'image.png': bytes(5) },
      { 'project.json': enc(okJson()), 'image.png': bytes(5) },
      { 'project.json': enc(okJson()) },
      { 'project.json': enc({ ...okJson(), image: { path: '', mime: 'image/png' } }) },
      { 'project.json': enc({ ...okJson(), image: { path: 'image.png' } }) },
      { 'project.json': enc({ ...okJson(), image: { path: 'image.png', mime: 5 } }), 'image.png': bytes(5) },
      { 'project.json': enc('5') },
      { 'project.json': enc(okJson({ sourceDocument: { path: 'source.pdf', mime: 'application/pdf', name: 'p.pdf' } })), 'image.png': bytes(3), 'source.pdf': bytes(7) },
      { 'project.json': enc(okJson({ sourceDocument: { path: 'source.pdf', mime: 'application/pdf' } })), 'image.png': bytes(3) },
      { 'project.json': enc(okJson({ sourceDocument: { path: 'source.pdf' } })), 'image.png': bytes(3), 'source.pdf': bytes(7) },
      { 'project.json': enc({ ...okJson(), plotTracerProject: 3 }), 'image.png': bytes(3) },
      { 'project.json': enc({ plotTracerProject: 1, figures: [] }) },
      { 'project.json': enc({ plotTracerProject: 1, figures: 'x' }) },
      { 'project.json': enc({ plotTracerProject: 1, figures: [{ name: 'A', image: { path: 'figures/0/image.png', mime: 'image/png' }, plotData: plotData('XYAxes') }], activeFigure: 0 }), 'figures/0/image.png': bytes(4) },
      { 'project.json': enc({ plotTracerProject: 1, figures: [{ name: 'A', image: { path: 'figures/0/image.png', mime: 'image/png' }, plotData: plotData('XYAxes') }] }) },
      { 'project.json': enc({ plotTracerProject: 1, figures: [{ name: 'A', image: { mime: 'image/png' }, plotData: plotData('XYAxes') }] }) },
      { 'project.json': enc({ plotTracerProject: 1, figures: [{ name: 'A', image: { path: 'i.png', mime: 'image/png' }, plotData: {} }] }), 'i.png': bytes(4) },
    ];
    const archives: Uint8Array[] = crafted.map((c) => zipSync(c));
    archives.push(new Uint8Array([0x50, 0x4b, 0x03, 0x04, 1, 2, 3]), bytes(100), new Uint8Array(0));
    // a bomb: the central directory declares far more than the budget
    {
      const z = zipSync({ 'project.json': enc(okJson()), 'image.png': bytes(5) });
      const dv = new DataView(z.buffer);
      for (let o = 0; o + 4 <= z.length; o++) if (dv.getUint32(o, true) === 0x02014b50) dv.setUint32(o + 24, 0xfffffff0, true);
      archives.push(z);
    }
    for (const a of archives) {
      g.add('readArchive', [b64(a), NOW], () => ({
        single: describeProject(deserializeProjectZip(a)),
        multi: describeMulti(deserializeMultiFigureZip(a)),
        isMulti: isMultiFigureContainer(a),
        isZip: isZipContainer(a),
      }));
    }

    // multi-figure archives written and read back
    for (let i = 0; i < 30; i++) {
      const figs = Array.from({ length: 1 + int(3) }, () => {
        const p = rawProject();
        return { name: pick(['Figure 1', 'Fig. 2', '']), image: p.image, plotData: p.plotData, ...(p.measurements ? { measurements: p.measurements } : {}) };
      });
      const rawMulti: Raw = { plotTracerProject: 1, figures: figs, activeFigure: int(3) };
      const res = deserializeMultiFigureProject(rawMulti);
      if ('error' in res) continue;
      const src = srcOf();
      const stamp = chance(0.5) ? { appVersion: '3.0.0', savedAt: 'today' } : undefined;
      const file = serializeMultiFigureProject(
        res.figures.map((f) => ({ name: f.name, session: sessionOf(f), imageDataURL: f.imageDataURL, imageFileName: f.imageFileName, measures: { measurements: f.measurements, scale: f.measureScale }, provenance: f.provenance })),
        res.activeFigure,
        src,
        stamp
      );
      if ('error' in file) continue;
      const bad = chance(0.1);
      if (bad) file.figures[file.figures.length - 1]!.image.dataURL = 'not a data url';
      g.add('serializeMultiFigureZip', [rawMulti, srcJson(src), stamp ?? null, bad, NOW], () => {
        const zip = serializeMultiFigureZip(file);
        return 'error' in zip ? zip : { zip: describeZip(zip), read: describeMulti(deserializeMultiFigureZip(zip)), isMulti: isMultiFigureContainer(zip) };
      });
    }

    // gzip and tar sniffing, bounded gunzip
    const tarOf = (n: number): Uint8Array => {
      const out = new Uint8Array(512 * (1 + Math.ceil(n / 512)) + 1024);
      out.set(strToU8('file.txt'), 0);
      out.set(strToU8('ustar\u000000'), 257);
      for (let i = 0; i < n; i++) out[512 + i] = 97 + (i % 26);
      return out;
    };
    const text = (n: number) => strToU8(Array.from({ length: n }, (_, i) => String.fromCharCode(32 + ((i * 7 + int(3)) % 90))).join(''));
    const streams: Uint8Array[] = [
      new Uint8Array(0), bytes(17), new Uint8Array([0x1f, 0x8b, 0x08, ...new Uint8Array(15)]), tarOf(0), tarOf(100), tarOf(3000), bytes(600),
      gzipSync(tarOf(100)), gzipSync(tarOf(5000), { level: 9 }), nodeGzip(tarOf(800)), gzipSync(text(2000)), gzipSync(text(42000), { level: 1 }),
      gzipSync(text(100), { filename: 'archive name.tar', mtime: NOW }), nodeGzip(new Uint8Array(0)),
      new Uint8Array([...gzipSync(text(300)), ...gzipSync(text(400))]),
      new Uint8Array([...gzipSync(tarOf(10)), 0, 0]),
      new Uint8Array([...gzipSync(text(300)), 1, 2, 3, 4, 5, 6]),
      gzipSync(bytes(3000), { level: 0 }),
      (() => { const z = gzipSync(text(30000)); z.fill(0xff, 3000, 3040); return z; })(), // damage past the first slices
      new Uint8Array([0x1f, 0x8b, 0x08, 0x08, 0, 0, 0, 0, 0, 3, 97, 98, 99, 0, ...Array.from(nodeGzip(text(30)).subarray(10))]),
    ];
    for (let i = 0; i < 25; i++) streams.push(chance(0.5) ? gzipSync(text(int(8000))) : nodeGzip(chance(0.5) ? tarOf(int(3000)) : bytes(int(3000))));
    for (const s of streams) {
      g.add('sniff', [b64(s)], () => ({
        isGzip: isGzip(s),
        isTar: isTarArchive(s),
        isTarOrGz: isTarOrGzippedTar(s),
        isZip: isZipContainer(s),
        ifGzip: tryOut(() => b64(gunzipIfGzip(s))),
      }));
      if (!isGzip(s)) continue;
      for (const limit of [0, 10, 512, 1500, 40000]) {
        g.add('gunzipBounded', [b64(s), limit, 'stopAt'], () =>
          tryOut(() => {
            const out = gunzipBounded(s, limit, 'stopAt');
            return { head: b64(out.subarray(0, limit)), more: out.length > limit };
          })
        );
        g.add('gunzipBounded', [b64(s), limit, 'refuseOver'], () => tryOut(() => b64(gunzipBounded(s, limit, 'refuseOver'))));
      }
    }
    g.write();
  } finally {
    vi.useRealTimers();
  }
});
