import { test } from 'vitest';
import path from 'node:path';
import { extendAcrossOutline, MAX_OUTLINE_PX } from '../../../algorithms/barOutline';
import { detectBlobs } from '../../../algorithms/blobDetect';
import { readPng, type DecodedImage } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

const ROOT = path.resolve(__dirname, '../../..');

function fnv(values: ArrayLike<number>): number {
  let h = 2166136261;
  for (let i = 0; i < values.length; i++) {
    h ^= values[i]! >>> 0;
    h = Math.imul(h, 16777619) >>> 0;
  }
  return h;
}
function colorMask(img: DecodedImage, rgb: number[], tol: number): Uint8Array {
  const m = new Uint8Array(img.width * img.height);
  for (let i = 0; i < m.length; i++) {
    const dr = img.data[i * 4]! - rgb[0]!, dg = img.data[i * 4 + 1]! - rgb[1]!, db = img.data[i * 4 + 2]! - rgb[2]!;
    m[i] = dr * dr + dg * dg + db * db <= tol * tol ? 1 : 0;
  }
  return m;
}
function inkColors(img: DecodedImage, k: number): number[][] {
  const counts = new Map<number, number>();
  for (let i = 0; i < img.width * img.height; i++) {
    const r = img.data[i * 4]!, g = img.data[i * 4 + 1]!, b = img.data[i * 4 + 2]!;
    if (Math.min(r, g, b) > 225) continue;
    const key = (r << 16) | (g << 8) | b;
    counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  return [...counts.entries()]
    .sort((a, b) => b[1] - a[1] || a[0] - b[0])
    .slice(0, k)
    .map(([c]) => [(c >> 16) & 255, (c >> 8) & 255, c & 255]);
}

/** The unit test's figure: `paper`, a gray `fill` block over columns [left, right) and rows [top, bottom), edged
 *  above and below by `outlineWidth` rows of `outline` when one is given. The Rust test draws the same. */
interface Recipe {
  width: number;
  height: number;
  top: number;
  bottom: number;
  left: number;
  right: number;
  fill: number;
  paper: number;
  outline: number | null;
  outlineWidth: number;
}
function figure(o: Recipe): Uint8ClampedArray {
  const data = new Uint8ClampedArray(o.width * o.height * 4);
  const put = (x: number, y: number, v: number) => {
    const i = (y * o.width + x) * 4;
    data[i] = v;
    data[i + 1] = v;
    data[i + 2] = v;
    data[i + 3] = 255;
  };
  for (let y = 0; y < o.height; y++) for (let x = 0; x < o.width; x++) put(x, y, o.paper);
  const ow = o.outline === null ? 0 : o.outlineWidth;
  for (let y = o.top - ow; y < o.bottom + ow; y++) {
    for (let x = o.left; x < o.right; x++) {
      if (y < 0 || y >= o.height) continue;
      put(x, y, y < o.top || y >= o.bottom ? o.outline! : o.fill);
    }
  }
  return data;
}

test('golden: algorithms/bar_outline', () => {
  const g = new Golden('bar_outline');
  const r = rng(71);
  const ri = (n: number) => Math.floor(r() * n);
  g.add('MAX_OUTLINE_PX', [], () => MAX_OUTLINE_PX);

  for (let i = 0; i < 300; i++) {
    const width = 20 + ri(40), height = 30 + ri(50);
    const top = ri(height), bottom = top + 1 + ri(height - top);
    const left = ri(width - 2), right = left + 2 + ri(width - left - 1);
    const recipe: Recipe = {
      width, height, top, bottom, left, right,
      fill: ri(256),
      paper: r() < 0.7 ? 255 : ri(256),
      outline: r() < 0.7 ? ri(256) : null,
      outlineWidth: 1 + ri(5),
    };
    const data = figure(recipe);
    const u = r();
    const jitter = () => (r() < 0.3 ? ri(3) - 1 : 0) + (r() < 0.15 ? 0.5 : 0);
    const box =
      u < 0.9
        ? { minX: left + jitter(), minY: top + jitter(), maxX: right + jitter(), maxY: bottom + jitter() }
        : u < 0.95
          ? { minX: NaN, minY: top, maxX: right, maxY: Infinity }
          : { minX: right, minY: top, maxX: left, maxY: bottom }; // empty across
    const axis = r() < 0.8 ? 'x' : 'y';
    const fillLuma = r() < 0.9 ? recipe.fill : [NaN, 0, 300][ri(3)]!;
    g.add('extendAcrossOutline', { recipe, box, axis, fillLuma }, () =>
      extendAcrossOutline(data, width, height, box, axis, fillLuma));
  }

  // The repository's figures: every blob of each ink color, extended across its stroke.
  for (const f of [
    'samples/bar-hatched-extraction-yield.png',
    'samples/bar-tensile-strength.png',
    'samples/bar-grouped-viability.png',
    'samples/bar-stacked-cost.png',
    'engine/__tests__/fixtures/errorbars/stata-grouped-bar.png',
  ]) {
    const img = readPng(path.join(ROOT, f));
    g.add('readPng', { png: f }, () => ({ width: img.width, height: img.height, hash: fnv(img.data) }));
    for (const rgb of inkColors(img, 3)) {
      const tol = 30;
      const fillLuma = 0.299 * rgb[0]! + 0.587 * rgb[1]! + 0.114 * rgb[2]!;
      for (const axis of ['x', 'y'] as const) {
        g.add('extendAcrossOutlinePng', { png: f, rgb, tol, axis, fillLuma }, () =>
          detectBlobs(colorMask(img, rgb, tol), img.width, img.height, { minDiameter: 2 }).map((b) =>
            extendAcrossOutline(img.data, img.width, img.height, b.bbox, axis, fillLuma)));
      }
    }
  }
  g.write();
});
