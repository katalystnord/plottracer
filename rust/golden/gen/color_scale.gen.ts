import { test } from 'vitest';
import path from 'node:path';
import { readFileSync } from 'node:fs';
import { sampleColorBar, stripFromCorners, type ColorBarSample, type ColorBarStrip, type Point2D } from '../../../algorithms/colorBar';
import { checkColorScale, checkColorScaleValues, positionAtValue, readColor, valueAtParam, valueAtPosition, type ColorScale } from '../../../algorithms/colorScale';
import type { RGB } from '../../../algorithms/colorFilter';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

function fnv(bytes: ArrayLike<number>): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < bytes.length; i++) h = Math.imul(h ^ bytes[i]!, 0x01000193) >>> 0;
  return h >>> 0;
}

const ROOT = path.resolve(__dirname, '../../..');
const VALUES = [0, -0, 1, -1, 10, 100, 1000, 1e-3, -50, NaN, Infinity, -Infinity, 3.7, 1e300];

function strip(r: () => number): ColorBarStrip {
  const n = 20 + Math.floor(r() * 200);
  const len = r() < 0.1 ? 5 : 50 + r() * 500;
  const horizontal = r() < 0.6;
  const from = { x: 10 + r() * 20, y: 10 + r() * 20 };
  const to = horizontal ? { x: from.x + len, y: from.y + (r() < 0.2 ? r() * 10 : 0) } : { x: from.x, y: from.y + len };
  const kind = Math.floor(r() * 3);
  const samples: ColorBarSample[] = [];
  for (let i = 0; i < n; i++) {
    const t = i / (n - 1);
    const u = Math.floor(t * 64) / 63;
    const rgb: RGB = kind === 0 ? [Math.round(255 * u), Math.round(255 * u), Math.round(255 * u)]
      : kind === 1 ? [Math.round(255 * u), Math.round(255 * (1 - u)), 128]
        : [Math.round(127.5 + 127.5 * Math.cos(2 * Math.PI * u)), Math.round(127.5 + 127.5 * Math.sin(2 * Math.PI * u)), 60];
    samples.push({ t, rgb, noise: r() < 0.2 ? r() * 8 : 0 });
  }
  return { samples, from, to, thickness: 1 };
}

const along = (s: ColorBarStrip, t: number, off = 0): Point2D => ({ x: s.from.x + (s.to.x - s.from.x) * t + off, y: s.from.y + (s.to.y - s.from.y) * t - off });

function readings(scale: ColorScale, ts: number[], vs: number[], qs: RGB[]) {
  return {
    check: checkColorScale(scale),
    values: ts.map((t) => valueAtPosition(scale, t)),
    positions: vs.map((v) => positionAtValue(scale, v)),
    colors: qs.map((q) => readColor(scale, q)),
  };
}

test('golden: algorithms/color_scale', () => {
  const g = new Golden('color_scale');
  const r = rng(16);
  const pick = () => (r() < 0.5 ? VALUES[Math.floor(r() * VALUES.length)]! : (r() - 0.3) * 10 ** Math.floor(r() * 6 - 2));
  for (let i = 0; i < 300; i++) {
    const a = pick(), b = r() < 0.1 ? a : pick(), log = r() < 0.5;
    g.add('checkColorScaleValues', { a, b, log }, () => checkColorScaleValues(a, b, log));
    const t = r() < 0.1 ? [NaN, Infinity][Math.floor(r() * 2)]! : (r() - 0.2) * 1.5;
    const ta = r() < 0.05 ? NaN : r(), tb = r() < 0.1 ? ta : r() < 0.1 ? ta + 0.004 : r();
    g.add('valueAtParam', { t, ta, tb, va: a, vb: b, log }, () => valueAtParam(t, ta, tb, a, b, log));
  }
  for (let i = 0; i < 120; i++) {
    const s = strip(r);
    const t1 = r() < 0.1 ? 0 : r(), t2 = r() < 0.1 ? t1 : r() < 0.1 ? t1 + 0.0005 : r();
    const log = r() < 0.4;
    const v1 = log ? (r() < 0.1 ? -1 : 10 ** Math.floor(r() * 4)) : pick();
    const v2 = log ? (r() < 0.1 ? 0 : 10 ** Math.floor(r() * 4 + 1)) : pick();
    const scale: ColorScale = { strip: s, ticks: [{ point: along(s, t1, r() < 0.3 ? 3 : 0), value: v1 }, { point: r() < 0.05 ? { x: NaN, y: 0 } : along(s, t2), value: v2 }], log };
    const ts = [0, 1, r(), -0.2, 1.3, NaN];
    const vs = [v1, v2, pick(), pick()];
    const qs: RGB[] = [s.samples[Math.floor(r() * s.samples.length)]!.rgb, s.samples[0]!.rgb, [Math.floor(r() * 256), Math.floor(r() * 256), Math.floor(r() * 256)]];
    g.add('scale', { scale, ts, vs, queries: qs }, () => readings(scale, ts, vs, qs));
  }

  // A log key whose labelled ticks sit a couple of pixels apart: far along the key the exponent leaves the doubles,
  // and readColor must give no reading, or leave such a rival out (v2.9.1; before, Math.min read null as 0).
  for (let i = 0; i < 12; i++) {
    const s = strip(r);
    const len = Math.hypot(s.to.x - s.from.x, s.to.y - s.from.y);
    const t1 = 0.4 + r() * 0.2, t2 = t1 + (1.5 + r()) / len;
    const scale: ColorScale = { strip: s, ticks: [{ point: along(s, t1), value: 1 }, { point: along(s, t2), value: 10 ** (1 + Math.floor(r() * 3)) }], log: true };
    const ts = [0, 1, t1, 0.9];
    const vs = [1, 1e300, 1e-300];
    const qs: RGB[] = [s.samples[0]!.rgb, s.samples[s.samples.length - 1]!.rgb, s.samples[Math.floor(s.samples.length / 2)]!.rgb];
    g.add('scale', { scale, ts, vs, queries: qs }, () => readings(scale, ts, vs, qs));
  }

  // The repository's keys, sampled from the image on both sides, with the figure's own labelled ticks.
  const fixtures: { path: string; from: Point2D; to: Point2D; thickness: number; ticks: [Point2D, number][]; cells: Point2D[]; log: boolean }[] = [];
  for (const s of ['heatmap-weld-temperature', 'heatmap-timecourse', 'heatmap-assay-log']) {
    const t = JSON.parse(readFileSync(path.join(ROOT, `samples/${s}.truth.json`), 'utf8'));
    const a = t.calibration.anchors;
    const c = stripFromCorners({ x: a.k1.px, y: a.k1.py }, { x: a.k2.px, y: a.k2.py })!;
    fixtures.push({ path: `samples/${s}.png`, from: c.from, to: c.to, thickness: c.thickness, ticks: [[{ x: a.kv1.px, y: a.kv1.py }, a.kv1.value], [{ x: a.kv2.px, y: a.kv2.py }, a.kv2.value]], cells: [], log: !!t.axes.value.log });
  }
  const cb = JSON.parse(readFileSync(path.join(ROOT, 'engine/__tests__/fixtures/colorbars/truth.json'), 'utf8'));
  for (const f of cb.figures) {
    fixtures.push({
      path: `engine/__tests__/fixtures/colorbars/${f.file}`, from: f.key.from, to: f.key.to, thickness: Math.max(1, Math.round(f.key.height_px * 0.6)),
      ticks: f.key.ticks.map((k: { x: number; y: number; value: number }) => [{ x: k.x, y: k.y }, k.value]), cells: (f.cells ?? []).map((c: { x: number; y: number }) => ({ x: c.x, y: c.y })), log: false,
    });
  }
  for (const f of fixtures) {
    const img = readPng(path.join(ROOT, f.path));
    g.add('png', { path: f.path }, () => ({ width: img.width, height: img.height, hash: fnv(img.data) }));
    const res = sampleColorBar(img.data, img.width, img.height, f.from, f.to, { thickness: f.thickness });
    if (!res.strip) throw new Error(`${f.path}: ${res.reason}`);
    const at = (p: Point2D): RGB => { const o = (Math.round(p.y) * img.width + Math.round(p.x)) * 4; return [img.data[o]!, img.data[o + 1]!, img.data[o + 2]!]; };
    const qs = [...f.cells.map(at), ...Array.from({ length: 6 }, () => at({ x: Math.floor(r() * img.width), y: Math.floor(r() * img.height) }))];
    const scale: ColorScale = { strip: res.strip, ticks: [{ point: f.ticks[0]![0], value: f.ticks[0]![1] }, { point: f.ticks[1]![0], value: f.ticks[1]![1] }], log: f.log };
    const ts = [0, 0.25, 0.5, 1];
    const vs = [f.ticks[0]![1], f.ticks[1]![1], 50, 0];
    g.add('fixture', { path: f.path, from: f.from, to: f.to, thickness: f.thickness, ticks: scale.ticks, log: f.log, ts, vs, queries: qs }, () => readings(scale, ts, vs, qs));
  }
  g.write();
});
