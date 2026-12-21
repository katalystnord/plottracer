import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import { findErrorEnd, findErrorEnds, type RasterImage } from '../errorBarFind.js';
import { paperColour } from '../lineStyle.js';
import { readPng } from '../../engine/__tests__/helpers/readPng.js';

/**
 * Finding an error bar's end from the image (algorithms/errorBarFind.ts). Each case is one figure and what the walk
 * reports for it; an end is reported only where the figure draws one.
 */

type RGB = [number, number, number];
const WHITE: RGB = [255, 255, 255];
const BLUE: RGB = [0x1f, 0x4e, 0x79];
const BLACK: RGB = [20, 20, 20];
const PALE: RGB = [225, 225, 225];
const UP = { x: 0, y: -1 };
const DOWN = { x: 0, y: 1 };

function canvas(w: number, h: number): RasterImage & { data: Uint8ClampedArray } {
  return { data: new Uint8ClampedArray(w * h * 4).fill(255), width: w, height: h };
}
/** Paint pixels whose center lies inside. */
function paint(img: RasterImage & { data: Uint8ClampedArray }, colour: RGB, inside: (x: number, y: number) => boolean) {
  for (let y = 0; y < img.height; y++)
    for (let x = 0; x < img.width; x++) if (inside(x + 0.5, y + 0.5)) img.data.set([...colour, 255], (y * img.width + x) * 4);
}
const disc = (cx: number, cy: number, r: number) => (x: number, y: number) => Math.hypot(x - cx, y - cy) <= r;
const vbar = (cx: number, y0: number, y1: number, half = 0.75) => (x: number, y: number) => Math.abs(x - cx) <= half && y >= y0 && y <= y1;
const hcap = (cx: number, cy: number, half = 6, thick = 0.75) => (x: number, y: number) => Math.abs(x - cx) <= half && Math.abs(y - cy) <= thick;

describe('an error bar is measured where the figure draws it', () => {
  it('given a round marker with a capped bar 80 px up and 20 px down, both ends are at the middle of their caps', () => {
    const img = canvas(100, 200);
    paint(img, BLUE, vbar(50, 20, 120));
    paint(img, BLUE, hcap(50, 20));
    paint(img, BLUE, hcap(50, 120));
    paint(img, BLUE, disc(50, 100, 5));
    const up = findErrorEnd(img, { x: 50, y: 100 }, UP, WHITE, 150);
    const down = findErrorEnd(img, { x: 50, y: 100 }, DOWN, WHITE, 150);
    expect(up).toMatchObject({ kind: 'found', capped: true });
    expect(down).toMatchObject({ kind: 'found', capped: true });
    if (up.kind === 'found') expect(Math.abs(up.end.y - 20)).toBeLessThan(0.3);
    if (down.kind === 'found') expect(Math.abs(down.end.y - 120)).toBeLessThan(0.3);
  });

  it('given a bar with no caps, the end is where the stem stops, and it says uncapped', () => {
    const img = canvas(100, 200);
    paint(img, BLUE, vbar(50, 40, 100));
    paint(img, BLUE, disc(50, 100, 5));
    const up = findErrorEnd(img, { x: 50, y: 100 }, UP, WHITE, 150);
    expect(up).toMatchObject({ kind: 'found', capped: false });
    if (up.kind === 'found') expect(Math.abs(up.end.y - 40)).toBeLessThan(0.6);
  });

  it('given a bar drawn only upward, the lower side is absent, not mirrored', () => {
    const img = canvas(100, 200);
    paint(img, BLUE, vbar(50, 30, 100));
    paint(img, BLUE, hcap(50, 30));
    paint(img, BLUE, disc(50, 100, 5));
    expect(findErrorEnd(img, { x: 50, y: 100 }, DOWN, WHITE, 90)).toEqual({ kind: 'absent', why: 'no-stem' });
  });

  it('given a marker with no bar at all, both sides are absent', () => {
    const img = canvas(100, 200);
    paint(img, BLUE, disc(50, 100, 5));
    expect(findErrorEnd(img, { x: 50, y: 100 }, UP, WHITE, 90).kind).toBe('absent');
    expect(findErrorEnd(img, { x: 50, y: 100 }, DOWN, WHITE, 90).kind).toBe('absent');
  });

  it('given a hollow marker, the bar beyond its ring is still found', () => {
    const img = canvas(100, 200);
    paint(img, BLUE, vbar(50, 30, 94));
    paint(img, BLUE, hcap(50, 30));
    paint(img, BLUE, (x, y) => Math.abs(Math.hypot(x - 50, y - 100) - 5.5) <= 1);
    const up = findErrorEnd(img, { x: 50, y: 100 }, UP, WHITE, 90);
    expect(up).toMatchObject({ kind: 'found', capped: true });
    if (up.kind === 'found') expect(Math.abs(up.end.y - 30)).toBeLessThan(0.3);
  });

  it('given a black bar on a blue marker, the bar is found though it is not the marker colour', () => {
    const img = canvas(100, 200);
    paint(img, BLACK, vbar(50, 30, 100));
    paint(img, BLACK, hcap(50, 30));
    paint(img, BLUE, disc(50, 100, 5));
    const up = findErrorEnd(img, { x: 50, y: 100 }, UP, WHITE, 90);
    expect(up).toMatchObject({ kind: 'found', capped: true });
    if (up.kind === 'found') expect(Math.abs(up.end.y - 30)).toBeLessThan(0.3);
  });

  it('given a pale gridline across the stem, the bar carries on past it to its cap', () => {
    const img = canvas(100, 200);
    paint(img, PALE, (_x, y) => Math.abs(y - 60) <= 0.6);
    paint(img, BLUE, vbar(50, 30, 100));
    paint(img, BLUE, hcap(50, 30));
    paint(img, BLUE, disc(50, 100, 5));
    const up = findErrorEnd(img, { x: 50, y: 100 }, UP, WHITE, 90);
    expect(up).toMatchObject({ kind: 'found', capped: true });
    if (up.kind === 'found') expect(Math.abs(up.end.y - 30)).toBeLessThan(0.3);
  });

  it('given a bar whose lower half is hidden in a bar of its own colour, the lower side is absent', () => {
    const img = canvas(120, 220);
    paint(img, BLACK, (x, y) => Math.abs(x - 60) <= 20 && y >= 100 && y <= 200); // the bar, its top at y = 100
    paint(img, BLACK, vbar(60, 60, 100));
    paint(img, BLACK, hcap(60, 60));
    expect(findErrorEnd(img, { x: 60, y: 100 }, UP, WHITE, 90)).toMatchObject({ kind: 'found', capped: true });
    expect(findErrorEnd(img, { x: 60, y: 100 }, DOWN, WHITE, 110).kind).toBe('absent');
  });

  it('given a stem that runs on to the edge of the area looked at, it is absent: where it stops cannot be told', () => {
    const img = canvas(100, 200);
    paint(img, BLUE, vbar(50, 0, 100));
    paint(img, BLUE, disc(50, 100, 5));
    expect(findErrorEnd(img, { x: 50, y: 100 }, UP, WHITE, 60)).toEqual({ kind: 'absent', why: 'runs-on' });
  });
});

describe('on a real figure', () => {
  it('given errorbar-failure-time-asymmetric, all fourteen ends are found at their caps, within 1.5 px of the truth', () => {
    const t = JSON.parse(readFileSync('samples/errorbar-failure-time-asymmetric.truth.json', 'utf8'));
    const img = readPng('samples/errorbar-failure-time-asymmetric.png');
    const a = t.calibration.anchors;
    const px = (x: number) => a.x1.px + ((x - a.x1.value) / (a.x2.value - a.x1.value)) * (a.x2.px - a.x1.px);
    const py = (y: number) => a.y1.py + ((y - a.y1.value) / (a.y2.value - a.y1.value)) * (a.y2.py - a.y1.py);
    const paper = paperColour(img.data, img.width, img.height);
    for (const p of t.series[0].points as { x: number; y: number; yUpper: number; yLower: number }[]) {
      const d = { x: px(p.x), y: py(p.y) };
      for (const [dir, want] of [[UP, py(p.yUpper)], [DOWN, py(p.yLower)]] as const) {
        const e = findErrorEnd(img, d, dir, paper, 500);
        expect(e.kind, `x = ${p.x}`).toBe('found');
        if (e.kind === 'found') {
          expect(e.capped).toBe(true);
          expect(Math.abs(e.end.y - want), `x = ${p.x}`).toBeLessThan(1.5);
        }
      }
    }
  });
});

describe('an error bar on a bar chart, walked from the middle of the bar\'s top', () => {
  /** A blue bar x 40..80, top at y 120, baseline at y 200. */
  function barChart(bar: RGB) {
    const img = canvas(120, 220);
    paint(img, BLUE, (x, y) => x >= 40 && x <= 80 && y >= 120 && y <= 200);
    paint(img, bar, vbar(60, 80, 150));
    paint(img, bar, hcap(60, 80));
    paint(img, bar, hcap(60, 150));
    return img;
  }

  it('given a black error bar drawn down into the blue bar, both ends are found at their caps', () => {
    const [up, down] = findErrorEnds(barChart(BLACK), { x: 60, y: 120 }, UP, WHITE, 110, 80);
    expect(up).toMatchObject({ kind: 'found', capped: true });
    expect(down).toMatchObject({ kind: 'found', capped: true });
    if (up.kind === 'found') expect(Math.abs(up.end.y - 80)).toBeLessThan(0.3);
    if (down.kind === 'found') expect(Math.abs(down.end.y - 150)).toBeLessThan(0.3);
  });

  it('given an error bar in the bar\'s own blue, the upper end is found and the lower, hidden in the bar, is absent', () => {
    const [up, down] = findErrorEnds(barChart(BLUE), { x: 60, y: 120 }, UP, WHITE, 110, 80);
    expect(up).toMatchObject({ kind: 'found', capped: true });
    expect(down.kind).toBe('absent');
  });

  it('given a bar with no error bar at all, both sides are absent', () => {
    const img = canvas(120, 220);
    paint(img, BLUE, (x, y) => x >= 40 && x <= 80 && y >= 120 && y <= 200);
    const [up, down] = findErrorEnds(img, { x: 60, y: 120 }, UP, WHITE, 110, 80);
    expect(up.kind).toBe('absent');
    expect(down.kind).toBe('absent');
  });
});
