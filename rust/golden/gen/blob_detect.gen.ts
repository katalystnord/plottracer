import { test } from 'vitest';
import path from 'node:path';
import { detectBlobs, markerCentres, type Blob, type BlobDetectOptions } from '../../../algorithms/blobDetect';
import { readPng, type DecodedImage } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

const ROOT = path.resolve(__dirname, '../../..');

/** FNV-1a over 32-bit words; the Rust test computes the same to compare a large array compactly. */
function fnv(values: ArrayLike<number>): number {
  let h = 2166136261;
  for (let i = 0; i < values.length; i++) {
    h ^= values[i]! >>> 0;
    h = Math.imul(h, 16777619) >>> 0;
  }
  return h;
}

/** A blob with its members (possibly thousands) replaced by their count and hash. */
const summary = (b: Blob) => ({ ...b, members: b.members ? { n: b.members.length, hash: fnv(b.members) } : undefined });

/** The pixels within Euclidean `tol` of `rgb`: the mask recipe the Rust test rebuilds. */
function colorMask(img: DecodedImage, rgb: number[], tol: number): Uint8Array {
  const m = new Uint8Array(img.width * img.height);
  for (let i = 0; i < m.length; i++) {
    const dr = img.data[i * 4]! - rgb[0]!, dg = img.data[i * 4 + 1]! - rgb[1]!, db = img.data[i * 4 + 2]! - rgb[2]!;
    m[i] = dr * dr + dg * dg + db * db <= tol * tol ? 1 : 0;
  }
  return m;
}

/** The commonest exact colors that are not near-white, as the series colors a user would pick. */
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

/** A synthetic mask: discs (markers), some with thin lines through them (error bars), rectangles and specks. */
function synthMask(r: () => number, w: number, h: number): Uint8Array {
  const ri = (n: number) => Math.floor(r() * n);
  const m = new Uint8Array(w * h);
  const set = (x: number, y: number) => {
    if (x >= 0 && y >= 0 && x < w && y < h) m[y * w + x] = 1;
  };
  for (let k = 0; k < 1 + ri(6); k++) {
    const kind = r();
    const cx = ri(w), cy = ri(h);
    if (kind < 0.5) {
      const rad = 1 + r() * 6;
      for (let y = Math.floor(cy - rad); y <= cy + rad; y++)
        for (let x = Math.floor(cx - rad); x <= cx + rad; x++)
          if ((x - cx) ** 2 + (y - cy) ** 2 <= rad * rad) set(x, y);
      if (r() < 0.6) {
        const len = 3 + ri(15);
        const thick = 1 + ri(2);
        const vertical = r() < 0.5;
        for (let s = -len; s <= len; s++)
          for (let t = 0; t < thick; t++) (vertical ? set(cx + t, cy + s) : set(cx + s, cy + t));
      }
    } else if (kind < 0.8) {
      const bw = 1 + ri(12), bh = 1 + ri(12);
      for (let y = cy; y < cy + bh; y++) for (let x = cx; x < cx + bw; x++) set(x, y);
    } else {
      for (let s = 0; s < 6; s++) if (r() < 0.5) set(cx + ri(3), cy + ri(3));
    }
  }
  return m;
}

test('golden: algorithms/blob_detect', () => {
  const g = new Golden('blob_detect');
  const r = rng(21);
  const ri = (n: number) => Math.floor(r() * n);
  const pick = <T>(xs: T[]): T => xs[ri(xs.length)]!;

  // detectBlobs and markerCentres on synthetic masks.
  for (let i = 0; i < 260; i++) {
    const w = 1 + ri(45), h = 1 + ri(45);
    const mask = synthMask(r, w, h);
    const opts: BlobDetectOptions = {};
    if (r() < 0.7) opts.trackMembership = r() < 0.8;
    const minD = pick([undefined, 0, 2, 3.5, NaN, 1.2]);
    const maxD = pick([undefined, Infinity, 5, 20, NaN, 9]);
    if (minD !== undefined) opts.minDiameter = minD;
    if (maxD !== undefined) opts.maxDiameter = maxD;
    const bits = Array.from(mask).join('');
    g.add('detectBlobs', { mask: bits, width: w, height: h, opts }, () => detectBlobs(mask, w, h, opts).map(summary));
    const mc: { radius?: number; keep?: number; minDiameter?: number } = {};
    const radius = pick([undefined, 1, 2, 3, 0.5, 1.5]);
    const keep = pick([undefined, 0.8, 0.5, 1, 0.95]);
    const mcMin = pick([undefined, 0, 3, 2.2]);
    if (radius !== undefined) mc.radius = radius;
    if (keep !== undefined) mc.keep = keep;
    if (mcMin !== undefined) mc.minDiameter = mcMin;
    g.add('markerCentres', { mask: bits, width: w, height: h, mc }, () =>
      detectBlobs(mask, w, h, { trackMembership: true }).map((b) => markerCentres(b, w, mc)));
  }

  // A blob without members, or with none, is its own centroid.
  const bare: Blob = { centroid: { x: 3.25, y: 7.5 }, area: 4, diameter: 2.25, bbox: { minX: 2, minY: 6, maxX: 4, maxY: 9 } };
  g.add('markerCentresBare', { blob: bare, width: 10 }, () => markerCentres(bare, 10));
  const empty: Blob = { ...bare, members: new Int32Array(0) };
  g.add('markerCentresBare', { blob: empty, width: 10 }, () => markerCentres(empty, 10));

  // The repository's figures, masked by their own ink colors.
  const files = [
    'samples/scatter-crosslink-modulus.png',
    'samples/errorbar-tensile-cure.png',
    'samples/bar-hatched-extraction-yield.png',
    'samples/bar-grouped-viability.png',
    'samples/histogram-pore-size.png',
    'samples/map-collection-sites.png',
    'engine/__tests__/fixtures/errorbars/r-barplot-skyblue.png',
  ];
  for (const f of files) {
    const img = readPng(path.join(ROOT, f));
    g.add('readPng', { png: f }, () => ({ width: img.width, height: img.height, hash: fnv(img.data) }));
    for (const rgb of inkColors(img, 3)) {
      const tol = 30;
      const mask = colorMask(img, rgb, tol);
      g.add('detectBlobsPng', { png: f, rgb, tol, opts: { trackMembership: true, minDiameter: 2 } }, () =>
        detectBlobs(mask, img.width, img.height, { trackMembership: true, minDiameter: 2 }).map(summary));
      g.add('markerCentresPng', { png: f, rgb, tol, mc: {} }, () =>
        detectBlobs(mask, img.width, img.height, { trackMembership: true, minDiameter: 2 }).map((b) => markerCentres(b, img.width)));
    }
  }
  g.write();
});
