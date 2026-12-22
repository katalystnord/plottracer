import { test, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import { gzipSync } from 'fflate';
import { readWpdArchive, listWpdFigures, listWpdProject, importWpdFigure } from '../../../engine/wpdImport';
import { bytesToBase64 } from '../../../engine/base64';
import { Golden, rng } from './_golden';

/**
 * engine/wpdImport.ts. Archives (plain and gzipped tars) are built here and read back: the unpacked images with
 * their sniffed MIME types and the parsed wpd.json, or the refusal. Figure lists come from the repository's
 * WebPlotDigitizer fixtures and seeded version 4 projects with several axes of every type, axis breaks, image
 * edits on a file and page, and datasets bound to each axes; every listed figure (and a missing index) is then
 * opened, recording the graph type, the axes (type, name, two probes read through it) and the datasets it brought.
 * Run with TZ=UTC.
 */
const NOW = Date.UTC(2024, 2, 5, 12);
const BLOCK = 512;

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Raw = any;

function put(buf: Uint8Array, offset: number, b: Uint8Array): void {
  for (let i = 0; i < b.length && offset + i < buf.length; i++) buf[offset + i] = b[i]!;
}
const enc = (s: string) => new TextEncoder().encode(s);
function makeTar(entries: { name: string; data?: Uint8Array; dir?: boolean }[]): Uint8Array {
  const blocks: Uint8Array[] = [];
  for (const e of entries) {
    const data = e.data ?? new Uint8Array(0);
    const header = new Uint8Array(BLOCK);
    put(header, 0, enc(e.name));
    put(header, 124, enc(data.length.toString(8).padStart(11, '0')));
    header[156] = e.dir ? 0x35 : 0x30;
    put(header, 257, enc('ustar'));
    blocks.push(header);
    if (data.length > 0) {
      const padded = new Uint8Array(Math.ceil(data.length / BLOCK) * BLOCK);
      padded.set(data);
      blocks.push(padded);
    }
  }
  blocks.push(new Uint8Array(BLOCK), new Uint8Array(BLOCK));
  const out = new Uint8Array(blocks.reduce((a, b) => a + b.length, 0));
  let at = 0;
  for (const b of blocks) {
    out.set(b, at);
    at += b.length;
  }
  return out;
}

const PROBES: [number, number][] = [[120, 480], [300, 250]];
function opened(res: Raw): unknown {
  if ('error' in res) return res;
  return {
    configId: res.configId,
    axes: { name: res.axes.name, type: res.axes.constructor.name, probes: PROBES.map(([x, y]) => res.axes.pixelToData(x, y)) },
    datasets: res.datasets.map((d: Raw) => [d.name, d.getCount()]),
    ...('imageDataURL' in res ? { imageDataURL: res.imageDataURL, notes: res.notes } : {}),
  };
}

test('golden: engine/wpd_import', () => {
  if (process.env.TZ !== 'UTC') throw new Error('run with TZ=UTC');
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  try {
    const g = new Golden('engine_wpd_import');
    const r = rng(2507);
    const int = (n: number) => Math.floor(r() * n);
    const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;
    const chance = (p: number) => r() < p;

    const axesEntry = (name: string): Raw => {
      const type = pick(['XYAxes', 'XYAxes', 'BarAxes', 'PolarAxes', 'TernaryAxes', 'MapAxes', 'SpiderAxes', 'PieAxes', 'ImageAxes', 'CircularChartRecorderAxes', 'LineAxes']);
      const e: Raw = { name, type };
      const pts: unknown[] = [];
      const P = (px: number, py: number, dx: unknown, dy: unknown, dz: unknown = null) => pts.push({ px, py, dx, dy, dz });
      switch (type) {
        case 'XYAxes':
          if (chance(0.1)) { P(100, 500, '5', ''); P(500, 500, '5', ''); } else { P(100, 500, '0', ''); P(500, 500, String(10 + int(90)), ''); }
          P(100, 500, '', '0'); P(100, 200, '', String(1 + int(9)));
          if (chance(0.15)) e.isLogX = true;
          break;
        case 'BarAxes':
          P(100, 500, 0, '0'); P(100, 200, 0, '100');
          break;
        case 'PolarAxes':
          P(300, 300, 0, 0); P(420, 300, 10, 0); P(300, 220, 5, 90); e.isDegrees = true;
          break;
        case 'TernaryAxes':
          P(100, 500, 0, 0); P(500, 500, 0, 0); P(300, 154, 0, 0);
          break;
        case 'MapAxes':
          P(100, 500, 0, 0); P(300, 500, 0, 0); e.scaleLength = 200; e.unitString = 'km';
          break;
        case 'SpiderAxes':
          P(300, 300, '', '');
          for (let k = 0; k < 3; k++) P(300 + 200 * Math.cos((2 * Math.PI * k) / 3), 300 - 200 * Math.sin((2 * Math.PI * k) / 3), '10', '0', `S${k}`);
          break;
        case 'PieAxes':
          for (let k = 0; k < 4; k++) P(300 + 150 * Math.cos(k * 1.3), 300 + 150 * Math.sin(k * 1.3), '', '');
          break;
        case 'CircularChartRecorderAxes':
          P(200, 200, '2024/01/01 00:00', '1'); P(400, 200, '', ''); P(300, 100, '', '10'); P(200, 400, '', ''); P(400, 400, '', '');
          e.startTime = '2024/01/01 00:00'; e.rotationTime = 'week'; e.rotationDirection = 'clockwise';
          break;
      }
      if (type !== 'ImageAxes') e.calibrationPoints = pts;
      if (chance(0.15)) e.breaks = pick<unknown>([{ x: [{ at: 3 }] }, { y: [1] }, { x: [], y: [] }, {}, { x: 'ab' }, null]);
      if (chance(0.3)) e.file = pick<unknown>([0, 1, 'f', null]);
      if (chance(0.3)) e.page = pick<unknown>([1, 2, null]);
      return e;
    };

    const project = (): Raw => {
      const n = 1 + int(4);
      const names = Array.from({ length: n }, (_, i) => pick([`Axes ${i}`, 'XY', `Fig ${i}`]));
      const axes = names.map(axesEntry);
      const p: Raw = { version: [4, 2], axesColl: axes };
      p.datasetColl = Array.from({ length: int(5) }, (_, i) => ({
        name: `Dataset ${i}`,
        axesName: chance(0.85) ? pick(names) : 'missing',
        colorRGB: [200, 0, 0, 255],
        data: Array.from({ length: int(4) }, () => ({ x: Math.round(r() * 5000) / 10, y: Math.round(r() * 5000) / 10 })),
      }));
      p.measurementColl = [];
      if (chance(0.3)) {
        const ops = () => (chance(0.7) ? [{ op: 'crop' }] : []);
        p.misc = { imageEdits: pick<unknown>([{ '0': { '1': { ops: ops() } } }, { '1': { '2': { ops: ops() } } }, { f: { '1': { ops: ops() } } }, [{ '1': { ops: ops() } }], 'x', null]) };
      }
      return p;
    };

    const record = (json: unknown) => {
      g.add('listWpdFigures', [json, NOW], () => {
        const listed = listWpdFigures(json);
        if ('error' in listed) return listed;
        const indexes = [...listed.figures.map((f) => f.index), listed.figures.length + 2];
        return { figures: listed.figures, opened: indexes.map((i) => opened(importWpdFigure(listed.plotData, listed.figures, i))) };
      });
    };

    for (const f of ['wpd4.json', 'wpd4_2_with_masks.json', 'wpd3_xy.json', 'wpd3_bar.json']) record(JSON.parse(readFileSync(`engine/__tests__/fixtures/wpd/${f}`, 'utf8')));
    record(JSON.parse(readFileSync('core/__tests__/fixtures/real-project.json', 'utf8')));
    for (const j of [null, 5, 'x', [], {}, { version: [5] }, { version: [4, 2], axesColl: [] }, { version: [4, 2], axesColl: [{ name: 'I', type: 'ImageAxes' }] }]) record(j);
    for (let i = 0; i < 250; i++) record(project());
    // the counts disagree: an entry of a known type the reader still did not build
    record({ version: [4, 2], axesColl: [{ name: 'A', type: 'XYAxes', calibrationPoints: [] }, { name: 'B', type: 'BarAxes', calibrationPoints: [{ px: 1, py: 500, dx: 0, dy: '0' }, { px: 1, py: 200, dx: 0, dy: '10' }] }], datasetColl: [] });

    // archives
    const PNG = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 13, 10, 26, 10, 1, 2]);
    const IMAGES: [string, Uint8Array][] = [
      ['image.png', PNG], ['photo.jpg', new Uint8Array([0xff, 0xd8, 0xff, 0xe0, 1])], ['a.gif', enc('GIF89a..')], ['w.webp', enc('RIFF\u0004\u0000\u0000\u0000WEBPVP8 ')],
      ['b.bmp', enc('BM....')], ['paper.pdf', enc('%PDF-1.4 ...')], ['scan.PDF', enc('xx')], ['mystery.bin', new Uint8Array([1, 2, 3])], ['short', new Uint8Array([0x89])],
    ];
    const archiveCases: Uint8Array[] = [new Uint8Array(0), enc('not a tar'), makeTar([]), makeTar([{ name: 'proj/wpd.json', data: enc('{}') }])];
    for (let i = 0; i < 45; i++) {
      const proj = pick(['proj', 'my paper fig3', 'a/b', 'Ω']);
      const es: { name: string; data?: Uint8Array; dir?: boolean }[] = [];
      if (chance(0.5)) es.push({ name: `${proj}/`, dir: true });
      if (chance(0.95)) es.push({ name: `${proj}/info.json`, data: enc('{"version":[4,2]}') });
      const nImg = int(3);
      const imgs = Array.from({ length: nImg }, () => pick(IMAGES));
      const imgFirst = chance(0.5);
      if (imgFirst) for (const [n, d] of imgs) es.push({ name: chance(0.85) ? `${proj}/${n}` : n, data: d });
      const kind = r();
      if (kind < 0.85) es.push({ name: `${proj}/wpd.json`, data: enc(JSON.stringify(project())) });
      else if (kind < 0.92) es.push({ name: `${proj}/wpd.json`, data: enc('{broken') });
      else if (kind < 0.96) es.push({ name: `${proj}/wpd.json`, data: enc('\ufeff' + JSON.stringify(project())) });
      if (!imgFirst) for (const [n, d] of imgs) es.push({ name: chance(0.85) ? `${proj}/${n}` : n, data: d });
      if (chance(0.2)) es.push({ name: `${proj}/notes.json`, data: enc('[]') });
      const tar = makeTar(es);
      archiveCases.push(chance(0.3) ? gzipSync(tar) : tar);
    }
    for (const a of archiveCases) {
      const b64 = bytesToBase64(a);
      g.add('readWpdArchive', [b64], () => {
        const res = readWpdArchive(a);
        return 'error' in res ? res : { json: res.wpdJson, images: res.images.map((im) => [im.name, im.mime, bytesToBase64(im.bytes)]) };
      });
      g.add('listWpdProject', [b64, NOW], () => {
        const res = listWpdProject(a);
        if ('error' in res) return res;
        return { figures: res.figures, opened: [...res.figures.map((f) => f.index), 99].map((i) => opened(res.open(i))) };
      });
    }
    g.write();
  } finally {
    vi.useRealTimers();
  }
});
