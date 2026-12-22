import { test } from 'vitest';
import path from 'node:path';
import { removeGridLinesOp, hexToRGB, type RGB } from '../../../algorithms/gridRemoval';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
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
const toHex = (data: ArrayLike<number>) => Array.from(data, (v) => v.toString(16).padStart(2, '0')).join('');

/** The repainted image as {width, height, keepZoom, hash of the bytes, how many bytes changed}. */
function summary(src: ArrayLike<number>, out: ReturnType<typeof removeGridLinesOp>) {
  let changed = 0;
  for (let i = 0; i < out.data.length; i++) if (out.data[i] !== src[i]) changed++;
  return { width: out.width, height: out.height, keepZoom: out.keepZoom, hash: fnv(out.data), changed };
}

test('golden: algorithms/grid_removal', () => {
  const g = new Golden('grid_removal');
  const r = rng(121);
  const ri = (n: number) => Math.floor(r() * n);

  // Synthetic images: a few gray and colored levels, with alpha.
  const tolerances = [10, 0, 1, 30, -5, NaN, Infinity, 2.5];
  for (let i = 0; i < 150; i++) {
    const w = 1 + ri(16), h = 1 + ri(16);
    const levels = Array.from({ length: 2 + ri(4) }, () => [ri(256), ri(256), ri(256)]);
    const data = new Uint8ClampedArray(w * h * 4);
    for (let k = 0; k < w * h; k++) {
      const c = levels[ri(levels.length)]!;
      for (let ch = 0; ch < 3; ch++) data[k * 4 + ch] = c[ch]! + (r() < 0.3 ? ri(7) - 3 : 0);
      data[k * 4 + 3] = r() < 0.8 ? 255 : ri(256);
    }
    const gridRGB = (r() < 0.8 ? [...levels[ri(levels.length)]!] : [r() * 255, 300, -4]) as RGB;
    const replaceRGB = (r() < 0.7 ? [255, 255, 255] : [ri(256), 254.5, [NaN, -3, 300, 1.5, 2.5][ri(5)]!]) as RGB;
    const tol = tolerances[ri(tolerances.length)]!;
    g.add('removeGridLinesOp', { pixels: toHex(data), width: w, height: h, gridRGB, replaceRGB, tol }, () => {
      const out = removeGridLinesOp(data, w, h, gridRGB, replaceRGB, tol);
      return { ...summary(data, out), data: toHex(out.data) };
    });
  }

  // The repository's figures: light grid grays and the spider web's ring color.
  for (const [f, grid, tol] of [
    ['samples/xy-stress-strain.png', [220, 220, 220], 10],
    ['samples/spider-material-profile.png', [0xdc, 0xdc, 0xdc], 10],
    ['samples/spider-material-profile.png', [0x9a, 0x9a, 0x9a], 25],
    ['samples/heatmap-weld-temperature.png', [200, 200, 200], 40],
    ['samples/polar-diffusion-rate.png', [230, 230, 230], 15],
  ] as [string, RGB, number][]) {
    const img = readPng(path.join(ROOT, f));
    g.add('readPng', { png: f }, () => ({ width: img.width, height: img.height, hash: fnv(img.data) }));
    g.add('removeGridLinesOpPng', { png: f, gridRGB: grid, replaceRGB: [255, 255, 255], tol }, () =>
      summary(img.data, removeGridLinesOp(img.data, img.width, img.height, grid, [255, 255, 255], tol)));
  }

  // hexToRGB: the unit tests' strings, then random near-misses and JavaScript's own whitespace set.
  const fixed = [
    '#c8c8c8', '#000000', '#ffffff', '#ccc', ' c8c8c8 ', '#e6e6e', '', '#', 'nonsense', 'zz112233', '#112233ff',
    '11#2233', '#12345', '#1234', '##ccc', '#CCC', 'AbCdEf', '\ufeff#abc\ufeff', '\u0085#abc', '\u3000#abc\u2029',
    '\t\n#abc\r\v\f', '#abc\u00a0', '#ab c', '#ａｂｃ', '#abcdeg', '0x123', '+12', '#-12',
  ];
  for (const s of fixed) g.add('hexToRGB', [s], () => hexToRGB(s));
  const alphabet = '0123456789abcdefABCDEFg#x \t';
  for (let i = 0; i < 200; i++) {
    const s = Array.from({ length: ri(9) }, () => alphabet[ri(alphabet.length)]).join('');
    g.add('hexToRGB', [s], () => hexToRGB(s));
  }
  g.write();
});
