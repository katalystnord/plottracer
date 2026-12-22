import fs from 'node:fs';
import { test } from 'vitest';
import { fileMarkerSeries, onDrawnMarkers, readMarkerSeries, type MarkerSeriesSession } from '../../../engine/markerSeries';
import { clampCropRect, paperColourAround, withMasksBlanked } from '../../../engine/imageEdit';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import type { Point2D } from '../../../algorithms/segmentFill';
import { Golden, rng } from './_golden';

const DIR = 'algorithms/__tests__/fixtures/markers';
type Box = { x0: number; y0: number; x1: number; y1: number };
const asBox = (b: readonly number[]): Box => ({ x0: b[0]!, y0: b[1]!, x1: b[2]!, y1: b[3]! });

function checksum(d: ArrayLike<number>): number {
  let h = 0;
  for (let i = 0; i < d.length; i++) h = (h * 31 + d[i]!) % 1000000007;
  return h;
}

/** A session that only records what it was asked, the same in the Rust test. */
class Recorder implements MarkerSeriesSession {
  log: unknown[] = [];
  active = 0;
  constructor(public ds: { name: string; pointCount: number }[]) {}
  getDatasetInfos() { return this.ds.map((d, index) => ({ index, name: d.name, pointCount: d.pointCount })); }
  getActiveDatasetIndex() { return this.active; }
  setActiveDataset(i: number) { this.log.push(['setActiveDataset', i]); this.active = i; }
  clearPoints() { this.log.push(['clearPoints']); this.ds[this.active]!.pointCount = 0; }
  addDataset() { this.ds.push({ name: `Series ${this.ds.length + 1}`, pointCount: 0 }); this.log.push(['addDataset']); return this.ds.length - 1; }
  renameDataset(i: number, name: string) {
    this.log.push(['renameDataset', i, name]);
    if (this.ds.some((d, k) => k !== i && d.name.trim() === name.trim())) return `A series called "${name}" already exists.`;
    this.ds[i]!.name = name;
    return null;
  }
  setDatasetColor(i: number, rgb: [number, number, number]) { this.log.push(['setDatasetColor', i, rgb]); }
  addSegmentFillPoints(points: readonly Point2D[]) { this.log.push(['addSegmentFillPoints', points.length]); this.ds[this.active]!.pointCount += points.length; return points.length; }
  giveBackName(i: number, opts?: { relationsStay?: boolean }) { this.log.push(['giveBackName', i, opts?.relationsStay ?? false]); }
}

test('golden: engine/marker_series', () => {
  const g = new Golden('engine_marker_series');
  const r = rng(308);
  const names = ['scatter-mpl-filled3', 'scatter-mpl-open3', 'scatter-mpl-filled3-dense', 'scatter-mpl-mixed4', 'scatter-mpl-filled3-small', 'scatter-gg-filled3', 'scatter-r-open4', 'scatter-mpl-grey3', 'scatter-mpl-strokes4'];
  for (const name of names) {
    const fig = JSON.parse(fs.readFileSync(`${DIR}/${name}.json`, 'utf8'));
    const path = `${DIR}/${name}.png`;
    const img = readPng(path);
    g.add('checksum', [path], () => ({ width: img.width, height: img.height, sum: checksum(img.data) }));
    const L = fig.legend as number[];
    const rect = { x: L[0]! - 4, y: L[1]! - 4, width: L[2]! - L[0]! + 8, height: L[3]! - L[1]! + 8 };
    const c = clampCropRect(rect, img.width, img.height);
    const paper = c ? paperColourAround(img.data, img.width, img.height, c) : null;
    const seen = withMasksBlanked(new Uint8ClampedArray(img.data), img.width, img.height, [rect]);
    const blank = c ? { ...c, rgb: [paper![0], paper![1], paper![2]] } : null;
    const B = fig.box as number[];
    const region = { x: B[0]!, y: B[1]!, width: B[2]! - B[0]!, height: B[3]! - B[1]! };
    const series = fig.series as { ink: [number, number, number]; sample: number[] }[];
    const sampleSets: (Box | null)[][] = [
      series.map((s) => asBox(s.sample)),
      [asBox(series[0]!.sample), asBox(series[0]!.sample), ...(series[2] ? [asBox(series[2].sample)] : [])],
      [asBox(series[0]!.sample), null, ...(series[2] ? [asBox(series[2].sample)] : [])],
      [asBox(series[0]!.sample), { x0: 1, y0: 1, x1: 4, y1: 4 }],
    ];
    if (series.length > 3) sampleSets.push([series[0]!, series[2]!, series[3]!].map((s) => asBox(s.sample)));
    for (const samples of sampleSets) {
      for (const masked of [true, false]) {
        const input = { path, blank: masked ? blank : null, target: series[0]!.ink, region: masked ? region : null, minDiameter: 3, samples };
        g.add('readMarkerSeries', [input], () => readMarkerSeries({
          data: masked ? seen : img.data, legendData: img.data, width: img.width, height: img.height,
          target: series[0]!.ink, region: masked ? region : undefined, minDiameter: 3, samples,
        }));
      }
    }
  }
  // onDrawnMarkers
  const fixed: [Point2D[][], [number, number][]][] = [
    [[[{ x: 10.4, y: 10.6 }], [{ x: 30.3, y: 29.8 }, { x: 33, y: 31 }]], [[10, 10], [30, 30], [33.5, 30.5]]],
    [[[], []], [[1, 1]]],
    [[[{ x: 1, y: 1 }]], []],
  ];
  for (const [p, d] of fixed) g.add('onDrawnMarkers', [p, d], () => onDrawnMarkers(p, d));
  for (let i = 0; i < 100; i++) {
    const p = Array.from({ length: Math.floor(r() * 4) }, () => Array.from({ length: Math.floor(r() * 5) }, () => ({ x: Math.round(r() * 50), y: Math.round(r() * 50) })));
    const d = Array.from({ length: Math.floor(r() * 8) }, (): [number, number] => [Math.round(r() * 50) + 0.5, Math.round(r() * 50)]);
    g.add('onDrawnMarkers', [p, d], () => onDrawnMarkers(p, d));
  }
  // fileMarkerSeries, against a recording session
  const pick = <T,>(xs: T[]): T => xs[Math.floor(r() * xs.length)]!;
  for (let i = 0; i < 150; i++) {
    const ds = Array.from({ length: 1 + Math.floor(r() * 4) }, (_, k) => ({ name: pick(['A', 'B', ' B ', 'C', `Series ${k + 1}`]), pointCount: pick([0, 0, 3, 10]) }));
    const nm = Array.from({ length: 1 + Math.floor(r() * 4) }, () => pick(['A', 'B', 'C', 'D', 'Series 2']));
    const into = Math.floor(r() * ds.length);
    const perEntry = r() < 0.2 ? null : nm.map(() => Array.from({ length: pick([0, 0, 1, 3]) }, () => ({ x: r() * 10, y: r() * 10 })));
    const colour: [number, number, number] = [Math.floor(r() * 256), 0, 255];
    const input = { ds: ds.map((d) => ({ ...d })), into, names: nm, colour, perEntry };
    g.add('fileMarkerSeries', [input], () => {
      const s = new Recorder(ds.map((d) => ({ ...d })));
      const out = fileMarkerSeries(s, { into, names: nm, colour, perEntry });
      return { out, log: s.log, ds: s.ds };
    });
  }
  g.write();
});
