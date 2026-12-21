import { test } from 'vitest';
import path from 'node:path';
import { colorFilter, maskToRGBA, type ColorFilterMode, type FilterRegion, type RGB } from '../../../algorithms/colorFilter';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

/** FNV-1a over bytes: lets a fixture-sized mask be compared without writing it out. */
function fnv(bytes: ArrayLike<number>): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < bytes.length; i++) h = Math.imul(h ^ bytes[i]!, 0x01000193) >>> 0;
  return h >>> 0;
}

const ROOT = path.resolve(__dirname, '../../..');
const FIXTURES = [
  'samples/heatmap-weld-temperature.png',
  'samples/heatmap-assay-log.png',
  'samples/contour-potential-energy.png',
  'engine/__tests__/fixtures/colorbars/heatmap-jet-jpeg.png',
];

test('golden: algorithms/color_filter', () => {
  const g = new Golden('color_filter');
  const r = rng(11);
  const int = (n: number) => Math.floor(r() * n);

  // The PNG decoder must agree with readPng.ts before any image case means anything.
  for (const f of FIXTURES) {
    const img = readPng(path.join(ROOT, f));
    g.add('png', { path: f }, () => ({ width: img.width, height: img.height, hash: fnv(img.data) }));
  }

  // The unit tests' own small images, and seeded random ones biased toward edge cases.
  const palette = [0, 1, 128, 200, 254, 255];
  for (let i = 0; i < 300; i++) {
    const w = 1 + int(6), h = 1 + int(5);
    let len = w * h * 4;
    if (r() < 0.08) len -= 1 + int(Math.min(len, 9)); // a short buffer
    const src = Array.from({ length: Math.max(0, len) }, () => (r() < 0.5 ? palette[int(palette.length)]! : int(256)));
    if (r() < 0.3) for (let k = 3; k < src.length; k += 4) if (r() < 0.3) src[k] = 0;
    const target: RGB = r() < 0.2
      ? [src[0] ?? 0, src[1] ?? 0, src[2] ?? 0]
      : [int(256), int(256), r() < 0.1 ? int(256) + 0.5 : int(256)];
    const tolerances = [0, 1, 30, 40, 60, 100, 442, -40, NaN, Infinity, 12.5];
    const tolerance = r() < 0.6 ? tolerances[int(tolerances.length)]! : r() * 300;
    const mode: ColorFilterMode = r() < 0.5 ? 'foreground' : 'background';
    let region: FilterRegion | undefined;
    if (r() < 0.5) {
      const v = () => (r() < 0.1 ? [NaN, -Infinity, Infinity, -2][int(4)]! : (r() - 0.2) * 8);
      region = { x: v(), y: v(), width: v(), height: v() };
    }
    const input = { src, width: w, height: h, target, tolerance, mode, region };
    g.add('colorFilter', input, () => colorFilter(new Uint8ClampedArray(src), w, h, target, tolerance, mode, region));
  }

  for (let i = 0; i < 80; i++) {
    const w = 1 + int(5), h = 1 + int(4);
    const mask = Array.from({ length: Math.max(0, w * h + int(5) - 2) }, () => (r() < 0.5 ? 0 : int(3)));
    const rgba: [number, number, number, number] = [int(256), r() < 0.1 ? 300 : int(256), r() < 0.1 ? -5 : int(256), r() < 0.1 ? 2.5 : int(256)];
    g.add('maskToRGBA', { mask, width: w, height: h, rgba }, () => maskToRGBA(new Uint8Array(mask), w, h, rgba));
  }

  // The repository's own figures: count and a hash of the mask.
  for (const f of FIXTURES) {
    const img = readPng(path.join(ROOT, f));
    for (let i = 0; i < 4; i++) {
      const x = int(img.width), y = int(img.height);
      const o = (y * img.width + x) * 4;
      const target: RGB = [img.data[o]!, img.data[o + 1]!, img.data[o + 2]!];
      const tolerance = [0, 20, 60][int(3)]!;
      const mode: ColorFilterMode = i % 2 ? 'background' : 'foreground';
      const region = i === 3 ? { x: 40.5, y: 30.2, width: 300.7, height: 200.4 } : undefined;
      g.add('colorFilterImage', { path: f, target, tolerance, mode, region }, () => {
        const res = colorFilter(img.data, img.width, img.height, target, tolerance, mode, region);
        return { count: res.count, hash: fnv(res.mask) };
      });
    }
  }
  g.write();
});
