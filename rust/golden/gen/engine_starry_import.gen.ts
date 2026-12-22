import { test } from 'vitest';
import { zipSync, strToU8 } from 'fflate';
import { isStarryProject, listStarryFigures, importStarryProject, importStarryFigureAt } from '../../../engine/starryImport';
import type { Dataset } from '../../../core/dataset';
import { Golden, rng } from './_golden';

const b64 = (b: Uint8Array) => Buffer.from(b).toString('base64');
const PROBES: [number, number][] = [[0, 0], [100, 50], [37.5, -12.25], [640, 480]];

/** What an imported figure holds, in plain data: the axes read back through pixelToData, the calibration as entered,
 *  the datasets' pixels and readings, the image and the notes. */
export function summarize(fig: { configId: string; axes: unknown; datasets: Dataset[]; imageDataURL: string | null; notes: string[] }) {
  const axes = fig.axes as {
    pixelToData(x: number, y: number): number[];
    calibration: { getCount(): number; getPoint(i: number): { px: number; py: number; dx: unknown; dy: unknown } } | null;
    isLogX?(): boolean; isLogY?(): boolean; noRotation?(): boolean;
    isThetaDegrees?(): boolean; isThetaClockwise?(): boolean; isRadialLog?(): boolean;
  };
  const cal = axes.calibration;
  const points = cal ? Array.from({ length: cal.getCount() }, (_, i) => cal.getPoint(i)) : [];
  return {
    configId: fig.configId,
    flags: fig.configId === 'xy'
      ? { isLogX: axes.isLogX!(), isLogY: axes.isLogY!(), noRotation: axes.noRotation!() }
      : { isThetaDegrees: axes.isThetaDegrees!(), isThetaClockwise: axes.isThetaClockwise!(), isRadialLog: axes.isRadialLog!() },
    calibration: points.map((p) => ({ px: p.px, py: p.py, dx: p.dx, dy: p.dy })),
    probes: PROBES.map(([x, y]) => axes.pixelToData(x, y)),
    datasets: fig.datasets.map((d) => ({
      name: d.name,
      pixels: d.getAllPixels().map((p) => [p.x, p.y]),
      data: d.getAllPixels().map((p) => axes.pixelToData(p.x, p.y)),
    })),
    imageDataURL: fig.imageDataURL,
    notes: fig.notes,
  };
}

const PNG = Uint8Array.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3, 4]);
const JPG = Uint8Array.from([0xff, 0xd8, 0xff, 0xe0, 9, 8, 7]);

const axisSet = (id: unknown, o: Record<string, unknown> = {}) => ({
  id,
  name: `Set ${String(id)}`,
  x1: { name: 'x1', value: 0, coord: { xPx: 100, yPx: 500 } },
  x2: { name: 'x2', value: 10, coord: { xPx: 600, yPx: 500 } },
  y1: { name: 'y1', value: 0, coord: { xPx: 100, yPx: 500 } },
  y2: { name: 'y2', value: 1, coord: { xPx: 100, yPx: 100 } },
  xIsLogScale: false,
  yIsLogScale: false,
  considerGraphTilt: false,
  ...o,
});
const dataset = (id: unknown, axisSetId: unknown, points: unknown, name: unknown = `D${String(id)}`) => ({ id, name, axisSetId, points });
const pts = (...p: [number, number][]) => p.map(([xPx, yPx], i) => ({ id: i, xPx, yPx }));

function archive(project: unknown, files: Record<string, Uint8Array> = { 'image.png': PNG }, raw?: string): Uint8Array {
  return zipSync({ 'project.json': strToU8(raw ?? JSON.stringify(project)), ...files });
}

test('golden: engine/starryImport', () => {
  const g = new Golden('engine_starry_import');
  const listed = (l: ReturnType<typeof listStarryFigures>) => ('error' in l ? l : { figures: l.figures });
  const opened = (o: ReturnType<typeof importStarryProject>) => ('error' in o ? o : summarize(o));
  const record = (bytes: Uint8Array, indices: number[] = []) => {
    const input = { archive: b64(bytes) };
    g.add('isStarryProject', input, () => isStarryProject(bytes));
    g.add('listStarryFigures', input, () => listed(listStarryFigures(bytes)));
    g.add('importStarryProject', input, () => opened(importStarryProject(bytes)));
    for (const index of indices) {
      g.add('importStarryFigureAt', { ...input, index }, () => {
        const l = listStarryFigures(bytes);
        return 'error' in l ? l : opened(importStarryFigureAt(l, index));
      });
    }
  };

  // Ordinary projects.
  record(archive({ version: '1.11', axisSets: [axisSet(1)], activeAxisSetId: 1, datasets: [dataset(1, 1, pts([100, 100], [600, 500], [350, 300]))] }), [0, 1, -1]);
  const two = {
    axisSets: [axisSet(1), axisSet(2, { name: 'Right panel', x2: { value: 100, coord: { xPx: 900, yPx: 500 } } })],
    activeAxisSetId: 2,
    datasets: [dataset(1, 1, pts([120, 110])), dataset(2, 2, pts([700, 200], [800, 300])), dataset(3, 2, [], '')],
  };
  record(archive(two), [0, 1, 2]);
  record(archive({ ...two, activeAxisSetId: 99 }), [0, 1]);
  record(archive({ ...two, activeAxisSetId: undefined }));
  record(archive({ axisSets: [axisSet(undefined), axisSet(undefined)], datasets: [dataset(1, undefined, pts([1, 2])), dataset(2, null, pts([3, 4]))] }), [0, 1]);
  record(archive({ axisSets: [axisSet(1)], datasets: [dataset(1, null, pts([1, 2])), dataset(2, 7, pts([3, 4]))] }), [0]);
  record(archive({ axisSets: [axisSet(1)], datasets: [] }));
  record(archive({ axisSets: [axisSet(1)] }));
  record(archive({ axisSets: [axisSet('1')], activeAxisSetId: 1, datasets: [dataset(1, 1, pts([5, 5])), dataset(2, '1', pts([6, 6]))] }));
  record(archive({ axisSets: [axisSet(0), axisSet(-0)], activeAxisSetId: -0, datasets: [dataset(1, 0, pts([5, 5]))] }), [1]);

  // Incomplete and uncalibratable axes.
  record(archive({ axisSets: [axisSet(1, { y2: undefined }), axisSet(2)], activeAxisSetId: 1 }), [0, 1]);
  record(archive({ axisSets: [axisSet(1, { x1: { value: '0', coord: { xPx: 100, yPx: 500 } } })] }), [0]);
  record(archive({ axisSets: [axisSet(1, { x2: { value: 5, coord: { xPx: 100, yPx: 500 } } })] }), [0]);
  record(archive({ axisSets: [axisSet(1, { x2: { value: 0, coord: { xPx: 600, yPx: 500 } } })] }), [0]);
  record(archive({ axisSets: [axisSet(1, { xIsLogScale: true, x1: { value: 1, coord: { xPx: 100, yPx: 500 } }, x2: { value: 1000, coord: { xPx: 600, yPx: 500 } } })], datasets: [dataset(1, 1, pts([350, 300]))] }));
  record(archive({ axisSets: [axisSet(1, { xIsLogScale: true })] }));
  record(archive({ axisSets: [axisSet(1, { yIsLogScale: 'yes' })] }));
  record(archive({ axisSets: [axisSet(1, { yIsLogScale: 1, y1: { value: 10, coord: { xPx: 100, yPx: 500 } }, y2: { value: 100, coord: { xPx: 100, yPx: 100 } } })], datasets: [dataset(1, 1, pts([100, 300]))] }));
  record(archive({ axisSets: [axisSet(1, { x2: { value: 10, coord: { xPx: 600, yPx: 500 } }, y1: { value: 0, coord: { xPx: 100, yPx: 500 } }, y2: { value: 1, coord: { xPx: 600, yPx: 500 } } })] }));

  // Rotation: their considerGraphTilt against our inverse flag, on a tilted figure.
  const tilted = { x1: { value: 0, coord: { xPx: 100, yPx: 500 } }, x2: { value: 10, coord: { xPx: 600, yPx: 450 } }, y1: { value: 0, coord: { xPx: 100, yPx: 500 } }, y2: { value: 1, coord: { xPx: 140, yPx: 100 } } };
  for (const tilt of [true, false, undefined, 'true', 1]) {
    record(archive({ axisSets: [axisSet(1, { ...tilted, considerGraphTilt: tilt })], datasets: [dataset(1, 1, pts([350, 300], [600, 100]))] }));
  }

  // Images.
  const p1 = { axisSets: [axisSet(1)], datasets: [dataset(1, 1, pts([1, 1]))] };
  record(archive(p1, {}));
  record(archive(p1, { 'image.jpg': JPG }));
  record(archive(p1, { 'image.jpeg': JPG }));
  record(archive(p1, { 'image.png': new Uint8Array(0), 'image.jpg': JPG }));
  record(archive(p1, { 'image.png': new Uint8Array(0) }));
  record(archive(p1, { 'Image.PNG': PNG, 'image.gif': PNG }));

  // Not theirs, or not readable.
  record(zipSync({ 'other.json': strToU8('{}') }));
  record(archive({ plotTracerProject: 1, axisSets: [axisSet(1)] }));
  record(archive({ plotTracerProject: '1', axisSets: [axisSet(1)] }));
  record(archive({ plotTracerProject: 2, axisSets: [axisSet(1)] }));
  record(archive(null, undefined, '{"axisSets": [}'));
  record(archive(null, undefined, '\ufeff{"axisSets":[{"id":1,"x1":{"value":0,"coord":{"xPx":1,"yPx":2}}}]}'));
  record(archive(null));
  record(archive(5));
  record(archive('text'));
  record(archive([1, 2]));
  record(archive({ axisSets: [] }));
  record(archive({ axisSets: {} }));
  record(archive({ axisSets: 'abc' }));
  record(new Uint8Array(0));
  record(strToU8('not a zip at all'));

  // Shapes a careless writer, or a hostile one, could produce.
  record(archive({ axisSets: [null] }));
  record(archive({ axisSets: [axisSet(1), null] }));
  record(archive({ axisSets: [0, false, '', 'str', [], {}] }), [0, 1, 2, 3, 4, 5]);
  record(archive({ axisSets: [axisSet(1)], datasets: [null] }));
  record(archive({ axisSets: [axisSet(1)], datasets: [5, 'x', [], { name: 7 }] }), [0]);
  for (const points of [5, 0, true, false, {}, 'ab', [null], [5, 'q', { xPx: '1', yPx: 2 }, { xPx: 1 }, { xPx: 3, yPx: 4 }], null, 1.5]) {
    record(archive({ axisSets: [axisSet(1)], datasets: [dataset(1, 1, pts([9, 9])), dataset(2, 1, points)] }), [0]);
  }
  record(archive({ axisSets: [axisSet(1, { name: '' }), axisSet(2, { name: 42 }), axisSet(3, { name: null })] }));
  record(archive(null, undefined, '{"axisSets":[{"id":1,"x1":{"value":1e308,"coord":{"xPx":1,"yPx":2}},"x2":{"value":-1e308,"coord":{"xPx":3,"yPx":2}},"y1":{"value":0,"coord":{"xPx":1,"yPx":2}},"y2":{"value":1,"coord":{"xPx":1,"yPx":9}}}],"datasets":[{"axisSetId":1,"points":[{"xPx":2,"yPx":5}]}]}'));
  record(archive(null, undefined, '{"axisSets":[{"id":1}],"axisSets":[{"id":2,"name":"dup"}]}'));

  // A damaged sibling entry, and a bomb.
  {
    const ok = archive(p1, { 'image.png': new Uint8Array(4096).fill(7) });
    const out = ok.slice();
    const hdr: number[] = [];
    for (let i = 0; i + 3 < out.length; i++) if (out[i] === 0x50 && out[i + 1] === 0x4b && out[i + 2] === 3 && out[i + 3] === 4) hdr.push(i);
    const at = hdr[1]!;
    const ds = at + 30 + (out[at + 26]! | (out[at + 27]! << 8)) + (out[at + 28]! | (out[at + 29]! << 8));
    for (let i = ds; i < Math.min(ds + 16, out.length); i++) out[i] ^= 0xff;
    record(out);
    const bomb = archive(p1, { 'image.png': new Uint8Array(64) });
    for (let i = 0; i + 3 < bomb.length; i++) {
      if (bomb[i] === 0x50 && bomb[i + 1] === 0x4b && bomb[i + 2] === 1 && bomb[i + 3] === 2) {
        const nameLen = bomb[i + 28]! | (bomb[i + 29]! << 8);
        const name = String.fromCharCode(...bomb.subarray(i + 46, i + 46 + nameLen));
        if (name === 'image.png') bomb.set([0, 0, 0, 0x40], i + 24);
      }
    }
    record(bomb);
  }

  // Seeded projects.
  const r = rng(1111);
  const val = () => (r() < 0.1 ? 0 : r() < 0.2 ? -(r() * 100) : Math.round(r() * 1e6) / 100);
  const coord = () => ({ xPx: Math.round(r() * 8000) / 10, yPx: Math.round(r() * 6000) / 10 });
  for (let k = 0; k < 60; k++) {
    const n = 1 + Math.floor(r() * 3);
    const sets = Array.from({ length: n }, (_, i) => ({
      id: i + 1,
      name: r() < 0.3 ? '' : `S${i}`,
      x1: { value: val(), coord: coord() }, x2: { value: val(), coord: coord() },
      y1: { value: val(), coord: coord() }, y2: r() < 0.1 ? undefined : { value: val(), coord: coord() },
      xIsLogScale: r() < 0.2, yIsLogScale: r() < 0.2, considerGraphTilt: r() < 0.5,
    }));
    const datasets = Array.from({ length: Math.floor(r() * 4) }, (_, i) => ({
      id: i, name: `d${i}`, axisSetId: r() < 0.2 ? undefined : 1 + Math.floor(r() * n),
      points: Array.from({ length: Math.floor(r() * 5) }, () => coord()),
    }));
    record(archive({ axisSets: sets, activeAxisSetId: 1 + Math.floor(r() * (n + 1)), datasets }, r() < 0.8 ? { 'image.png': PNG } : {}), [0, n - 1]);
  }
  g.write();
});
