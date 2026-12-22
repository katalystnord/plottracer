import { readFileSync } from 'node:fs';
import { test } from 'vitest';
import { candleDirections, clusterCandleBodies, risingAppearance, sampleBackground, sampleCandleBody } from '../../../engine/candleDirection';
import type { RGB } from '../../../algorithms/colorFilter';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { truthCategoryEdges } from '../../../engine/__tests__/helpers/categoryWalk';
import { Golden, rng } from './_golden';

/** Integer checksum of the decoded pixels, compared against the Rust decoder. */
export function checksum(d: ArrayLike<number>): number {
  let h = 0;
  for (let i = 0; i < d.length; i++) h = (h * 31 + d[i]!) % 1000000007;
  return h;
}

test('golden: engine/candle_direction', () => {
  const g = new Golden('engine_candle_direction');
  const r = rng(106);
  const GREEN: RGB = [0, 128, 0], RED: RGB = [214, 39, 40], WHITE: RGB = [255, 255, 255], BLACK: RGB = [0, 0, 0];
  const palette: RGB[] = [GREEN, RED, WHITE, BLACK, [2, 130, 3], [0, 126, 1], [30, 30, 30], [240, 240, 240], [40, 40, 40], [200, 50, 60]];
  const rgb = (): RGB => (r() < 0.6 ? palette[Math.floor(r() * palette.length)]! : [Math.floor(r() * 256), Math.floor(r() * 256), Math.floor(r() * 256)]);
  const fixedLists: RGB[][] = [[], [GREEN], [GREEN, RED, GREEN, RED, RED], [GREEN, GREEN, GREEN], [GREEN, [2, 130, 3], [0, 126, 1]], [WHITE, BLACK, WHITE], [BLACK, BLACK, [30, 30, 30]]];
  const lists: RGB[][] = [...fixedLists];
  for (let i = 0; i < 150; i++) {
    const k = Math.floor(r() * 10);
    const two = [rgb(), rgb()];
    lists.push(Array.from({ length: k }, () => (r() < 0.8 ? two[Math.floor(r() * 2)]! : rgb())));
  }
  for (const l of lists) {
    g.add('clusterCandleBodies', [l], () => clusterCandleBodies(l));
    const bg = r() < 0.6 ? WHITE : rgb();
    for (const f of [false, true]) g.add('candleDirections', [l, bg, f], () => candleDirections(l, bg, f));
  }
  const pairs: [RGB, RGB, RGB][] = [[GREEN, RED, WHITE], [RED, GREEN, WHITE], [WHITE, BLACK, WHITE], [BLACK, WHITE, WHITE], [BLACK, [30, 30, 30], BLACK], [GREEN, GREEN, WHITE]];
  for (let i = 0; i < 150; i++) pairs.push([rgb(), rgb(), r() < 0.5 ? WHITE : rgb()]);
  for (const [a, b, bg] of pairs) g.add('risingAppearance', [[a, b], bg], () => risingAppearance([a, b], bg));

  // the shipped candlestick figure: its decoded pixels, its background, and its bodies
  const FIGURE = 'samples/candlestick-trading-week.png';
  const img = readPng(FIGURE);
  g.add('checksum', [FIGURE], () => ({ width: img.width, height: img.height, sum: checksum(img.data) }));
  g.add('sampleBackground', [FIGURE], () => sampleBackground(img.data, img.width, img.height));
  const TRUTH = JSON.parse(readFileSync('samples/candlestick-trading-week.truth.json', 'utf8'));
  const A = TRUTH.calibration.anchors;
  const days = TRUTH.series[0].points as { open: number; close: number }[];
  const yOf = (v: number) => A.p1.py + ((v - A.p1.value) * (A.p2.py - A.p1.py)) / (A.p2.value - A.p1.value);
  const [c1, c2] = truthCategoryEdges(A);
  const xOf = (i: number) => c1.px + ((i + 0.5) * (c2.px - c1.px)) / c2.value!;
  days.forEach((d, i) => {
    const lo = { x: xOf(i), y: yOf(Math.min(d.open, d.close)) }, hi = { x: xOf(i), y: yOf(Math.max(d.open, d.close)) };
    for (const hw of [12, 24, 0.5]) g.add('sampleCandleBody', [FIGURE, lo, hi, hw], () => sampleCandleBody(img.data, img.width, img.height, lo, hi, hw));
  });
  for (let i = 0; i < 80; i++) {
    const x = r() * 950 - 25, y1 = r() * 750 - 25, y2 = r() < 0.2 ? y1 : y1 + (r() - 0.5) * 60;
    const lo = { x, y: y1 }, hi = { x: x + (r() - 0.5) * 3, y: y2 };
    const hw = r() < 0.1 ? 0 : r() * 30;
    g.add('sampleCandleBody', [FIGURE, lo, hi, hw], () => sampleCandleBody(img.data, img.width, img.height, lo, hi, hw));
  }
  // small synthetic images (raw RGBA in the input), odd sizes included
  for (let i = 0; i < 40; i++) {
    const w = Math.floor(r() * 9), h = Math.floor(r() * 9);
    const data = Array.from({ length: w * h * 4 }, () => Math.floor(r() * 256));
    const u = new Uint8ClampedArray(data);
    g.add('sampleBackgroundRaw', [data, w, h], () => sampleBackground(u, w, h));
    const lo = { x: r() * w, y: r() * h }, hi = { x: r() * w, y: r() * h };
    const hw = r() * 6;
    g.add('sampleCandleBodyRaw', [data, w, h, lo, hi, hw], () => sampleCandleBody(u, w, h, lo, hi, hw));
  }
  g.write();
});
