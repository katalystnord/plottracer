import { test } from 'vitest';
import { readFileSync } from 'node:fs';
import { findErrorEnd, findErrorEnds, type RasterImage } from '../../../algorithms/errorBarFind';
import { paperColour } from '../../../algorithms/lineStyle';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

/** A synthetic figure as paint operations, rebuilt identically in tests/error_bar_find.rs (pixels whose center lies
 * inside a shape take its color, in order, over white). Distances use sqrt of squares on both sides. */
type Shape =
  | { k: 'disc'; cx: number; cy: number; r: number }
  | { k: 'ring'; cx: number; cy: number; r: number; w: number }
  | { k: 'vbar'; cx: number; y0: number; y1: number; half: number }
  | { k: 'hbar'; cy: number; x0: number; x1: number; half: number }
  | { k: 'rect'; x0: number; x1: number; y0: number; y1: number }
  | { k: 'hline'; y: number; half: number };
type Op = { shape: Shape; color: [number, number, number] };
function inside(s: Shape, x: number, y: number): boolean {
  switch (s.k) {
    case 'disc': return Math.sqrt((x - s.cx) * (x - s.cx) + (y - s.cy) * (y - s.cy)) <= s.r;
    case 'ring': return Math.abs(Math.sqrt((x - s.cx) * (x - s.cx) + (y - s.cy) * (y - s.cy)) - s.r) <= s.w;
    case 'vbar': return Math.abs(x - s.cx) <= s.half && y >= s.y0 && y <= s.y1;
    case 'hbar': return Math.abs(y - s.cy) <= s.half && x >= s.x0 && x <= s.x1;
    case 'rect': return x >= s.x0 && x <= s.x1 && y >= s.y0 && y <= s.y1;
    case 'hline': return Math.abs(y - s.y) <= s.half;
  }
}
function paint(w: number, h: number, ops: Op[]): RasterImage {
  const data = new Uint8ClampedArray(w * h * 4).fill(255);
  for (const { shape, color } of ops)
    for (let y = 0; y < h; y++)
      for (let x = 0; x < w; x++) if (inside(shape, x + 0.5, y + 0.5)) data.set([...color, 255], (y * w + x) * 4);
  return { data, width: w, height: h };
}

const FILES = [
  'samples/errorbar-failure-time-asymmetric.png',
  'samples/errorbar-tensile-cure.png',
  'engine/__tests__/fixtures/errorbars/r-barplot-skyblue.png',
  'engine/__tests__/fixtures/errorbars/sns-bar-sd.png',
  'engine/__tests__/fixtures/errorbars/stata-grouped-bar.png',
];

test('golden: algorithms/error_bar_find', () => {
  const g = new Golden('error_bar_find');
  const r = rng(14);
  const WHITE: [number, number, number] = [255, 255, 255];
  const BLUE: [number, number, number] = [0x1f, 0x4e, 0x79];
  const BLACK: [number, number, number] = [20, 20, 20];
  const PALE: [number, number, number] = [225, 225, 225];
  const UP = { x: 0, y: -1 }, DOWN = { x: 0, y: 1 };

  // --- the unit tests' synthetic figures
  const synth = (w: number, h: number, ops: Op[], datum: { x: number; y: number }, dir: { x: number; y: number }, max: number, max2?: number) => {
    const img = paint(w, h, ops);
    g.add('findErrorEnd', [{ w, h, ops }, datum, dir, WHITE, max], () => findErrorEnd(img, datum, dir, WHITE, max));
    if (max2 !== undefined) g.add('findErrorEnds', [{ w, h, ops }, datum, dir, WHITE, max, max2], () => findErrorEnds(img, datum, dir, WHITE, max, max2));
  };
  const vbar = (cx: number, y0: number, y1: number, half = 0.75): Shape => ({ k: 'vbar', cx, y0, y1, half });
  const hcap = (cx: number, cy: number, half = 6, thick = 0.75): Shape => ({ k: 'hbar', cy, x0: cx - half, x1: cx + half, half: thick });
  const disc = (cx: number, cy: number, r: number): Shape => ({ k: 'disc', cx, cy, r });
  const capped: Op[] = [{ shape: vbar(50, 20, 120), color: BLUE }, { shape: hcap(50, 20), color: BLUE }, { shape: hcap(50, 120), color: BLUE }, { shape: disc(50, 100, 5), color: BLUE }];
  synth(100, 200, capped, { x: 50, y: 100 }, UP, 150, 150);
  synth(100, 200, capped, { x: 50, y: 100 }, DOWN, 150);
  synth(100, 200, [{ shape: vbar(50, 40, 100), color: BLUE }, { shape: disc(50, 100, 5), color: BLUE }], { x: 50, y: 100 }, UP, 150, 150);
  const onlyUp: Op[] = [{ shape: vbar(50, 30, 100), color: BLUE }, { shape: hcap(50, 30), color: BLUE }, { shape: disc(50, 100, 5), color: BLUE }];
  synth(100, 200, onlyUp, { x: 50, y: 100 }, DOWN, 90, 90);
  synth(100, 200, [{ shape: disc(50, 100, 5), color: BLUE }], { x: 50, y: 100 }, UP, 90, 90);
  synth(100, 200, [{ shape: vbar(50, 30, 94), color: BLUE }, { shape: hcap(50, 30), color: BLUE }, { shape: { k: 'ring', cx: 50, cy: 100, r: 5.5, w: 1 }, color: BLUE }], { x: 50, y: 100 }, UP, 90, 90);
  synth(100, 200, [{ shape: vbar(50, 30, 100), color: BLACK }, { shape: hcap(50, 30), color: BLACK }, { shape: disc(50, 100, 5), color: BLUE }], { x: 50, y: 100 }, UP, 90, 90);
  synth(100, 200, [{ shape: { k: 'hline', y: 60, half: 0.6 }, color: PALE }, ...onlyUp], { x: 50, y: 100 }, UP, 90, 90);
  const hidden: Op[] = [{ shape: { k: 'rect', x0: 40, x1: 80, y0: 100, y1: 200 }, color: BLACK }, { shape: vbar(60, 60, 100), color: BLACK }, { shape: hcap(60, 60), color: BLACK }];
  synth(120, 220, hidden, { x: 60, y: 100 }, UP, 90, 110);
  synth(120, 220, hidden, { x: 60, y: 100 }, DOWN, 110);
  synth(100, 200, [{ shape: vbar(50, 0, 100), color: BLUE }, { shape: disc(50, 100, 5), color: BLUE }], { x: 50, y: 100 }, UP, 60, 60);
  for (const bar of [BLACK, BLUE]) {
    const ops: Op[] = [{ shape: { k: 'rect', x0: 40, x1: 80, y0: 120, y1: 200 }, color: BLUE }, { shape: vbar(60, 80, 150), color: bar }, { shape: hcap(60, 80), color: bar }, { shape: hcap(60, 150), color: bar }];
    synth(120, 220, ops, { x: 60, y: 120 }, UP, 110, 80);
  }
  synth(120, 220, [{ shape: { k: 'rect', x0: 40, x1: 80, y0: 120, y1: 200 }, color: BLUE }], { x: 60, y: 120 }, UP, 110, 80);
  synth(100, 200, capped, { x: 50, y: 100 }, { x: 0, y: 0 }, 150, 150);
  // seeded synthetic figures: random markers, stems, caps, colors, hollow rings, tilted walks
  const colors: [number, number, number][] = [BLUE, BLACK, PALE, [200, 30, 30], [120, 120, 120], [250, 250, 250], [30, 160, 60]];
  for (let i = 0; i < 120; i++) {
    const cx = 30 + Math.round(r() * 4) / 2, cy = 60 + Math.round(r() * 40);
    const up = Math.round(r() * 50), down = Math.round(r() * 30);
    const half = 0.4 + r() * 2.5;
    const ops: Op[] = [];
    if (r() < 0.3) ops.push({ shape: { k: 'rect', x0: cx - 15, x1: cx + 15, y0: cy, y1: 150 }, color: colors[Math.floor(r() * colors.length)]! });
    if (r() < 0.2) ops.push({ shape: { k: 'hline', y: cy - Math.round(r() * 40), half: 0.6 }, color: PALE });
    const stem = colors[Math.floor(r() * colors.length)]!;
    ops.push({ shape: vbar(cx, cy - up, cy + down, half), color: stem });
    if (r() < 0.6) ops.push({ shape: hcap(cx, cy - up, 2 + r() * 6, 0.5 + r()), color: stem });
    if (r() < 0.6) ops.push({ shape: hcap(cx, cy + down, 2 + r() * 6, 0.5 + r()), color: stem });
    const mk = colors[Math.floor(r() * colors.length)]!;
    if (r() < 0.3) ops.push({ shape: { k: 'ring', cx, cy, r: 3 + r() * 4, w: 0.5 + r() }, color: mk });
    else if (r() < 0.8) ops.push({ shape: disc(cx, cy, 2 + r() * 6), color: mk });
    const t = r() < 0.6 ? 0 : (r() - 0.5) * 0.4;
    const dir = { x: Math.sin(t), y: -Math.cos(t) };
    const datum = { x: cx + Math.round((r() - 0.5) * 4) / 2, y: cy + Math.round((r() - 0.5) * 4) / 2 };
    const max = r() < 0.15 ? 5 + r() * 20 : 40 + r() * 80;
    synth(60, 160, ops, datum, dir, max, 30 + r() * 100);
  }

  // --- the repository's figures: a checksum first, so the Rust decoder is shown to read the same pixels
  const imgs = new Map<string, RasterImage>();
  for (const f of FILES) {
    const img = readPng(f);
    imgs.set(f, img);
    let sum = 0;
    for (let i = 0; i < img.data.length; i++) sum += img.data[i]! * ((i % 251) + 1);
    g.add('checksum', [f], () => ({ width: img.width, height: img.height, sum }));
  }
  const paperOf = (f: string) => { const im = imgs.get(f)!; return paperColour(im.data, im.width, im.height); };
  const reach = (im: RasterImage, p: { x: number; y: number }, d: { x: number; y: number }) => {
    let t = Infinity;
    if (d.x > 1e-9) t = Math.min(t, (im.width - p.x) / d.x);
    if (d.x < -1e-9) t = Math.min(t, -p.x / d.x);
    if (d.y > 1e-9) t = Math.min(t, (im.height - p.y) / d.y);
    if (d.y < -1e-9) t = Math.min(t, -p.y / d.y);
    return Math.max(0, Math.min(t, Math.hypot(im.width, im.height)));
  };
  const real = (f: string, datum: { x: number; y: number }, dir: { x: number; y: number }) => {
    const im = imgs.get(f)!, paper = paperOf(f);
    const mf = reach(im, datum, dir), mb = reach(im, datum, { x: -dir.x, y: -dir.y });
    g.add('findErrorEnds', [f, datum, dir, paper, mf, mb], () => findErrorEnds(im, datum, dir, paper, mf, mb));
  };
  // the asymmetric figure's truth (as the unit test): both ends of all seven bars, also one side at a time at 500
  {
    const f = FILES[0]!;
    const t = JSON.parse(readFileSync('samples/errorbar-failure-time-asymmetric.truth.json', 'utf8'));
    const a = t.calibration.anchors;
    const px = (x: number) => a.x1.px + ((x - a.x1.value) / (a.x2.value - a.x1.value)) * (a.x2.px - a.x1.px);
    const py = (y: number) => a.y1.py + ((y - a.y1.value) / (a.y2.value - a.y1.value)) * (a.y2.py - a.y1.py);
    const im = imgs.get(f)!, paper = paperOf(f);
    for (const p of t.series[0].points as { x: number; y: number }[]) {
      const d = { x: px(p.x), y: py(p.y) };
      for (const dir of [UP, DOWN]) g.add('findErrorEnd', [f, d, dir, paper, 500], () => findErrorEnd(im, d, dir, paper, 500));
      real(f, d, UP);
    }
  }
  // seaborn: each bar's top middle
  {
    const fx = JSON.parse(readFileSync('engine/__tests__/fixtures/errorbars/sns-bar-sd.json', 'utf8'));
    for (const b of fx.bars) real(FILES[3]!, { x: b.top[0], y: b.top[1] }, UP);
  }
  // Stata: every bar's top middle (the unit test's measured outlines)
  for (const [x0, top, x1] of [[44, 101, 69], [170, 101, 194], [295, 96, 320], [69, 75, 94], [195, 80, 220], [320, 67, 345], [94, 96, 119], [220, 95, 245], [345, 97, 371]]) {
    real(FILES[4]!, { x: (x0! + x1!) / 2, y: top! }, UP);
  }
  // seeded datums on ink in every figure, walked along the axes and slightly tilted
  for (const f of FILES) {
    const im = imgs.get(f)!, paper = paperOf(f);
    let made = 0;
    for (let tries = 0; made < 90 && tries < 100000; tries++) {
      const x = Math.floor(r() * im.width), y = Math.floor(r() * im.height);
      const k = (y * im.width + x) * 4;
      if (Math.hypot(im.data[k]! - paper[0], im.data[k + 1]! - paper[1], im.data[k + 2]! - paper[2]) < 80) continue;
      made++;
      const t = r() < 0.7 ? 0 : (r() - 0.5) * 0.2;
      const base = [UP, DOWN, { x: 1, y: 0 }, { x: -1, y: 0 }][Math.floor(r() * 4)]!;
      const dir = { x: base.x * Math.cos(t) - base.y * Math.sin(t), y: base.x * Math.sin(t) + base.y * Math.cos(t) };
      const datum = { x: x + 0.5, y: y + 0.5 };
      if (r() < 0.5) real(f, datum, dir);
      else { const m = 20 + r() * 300; g.add('findErrorEnd', [f, datum, dir, paper, m], () => findErrorEnd(im, datum, dir, paper, m)); }
    }
  }
  g.write();
});
