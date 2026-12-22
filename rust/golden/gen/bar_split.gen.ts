import { test } from 'vitest';
import path from 'node:path';
import { splitRunAtDividers, reconcileWithExpected, runColumnsFromMembers, type RunColumn } from '../../../algorithms/barSplit';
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

test('golden: algorithms/bar_split', () => {
  const g = new Golden('bar_split');
  const r = rng(81);
  const ri = (n: number) => Math.floor(r() * n);

  for (let i = 0; i < 400; i++) {
    // A run of touching bars: steps of height, sometimes a gap, sometimes contaminated edge columns.
    const columns: RunColumn[] = [];
    let at = ri(10);
    for (let b = 0; b < 1 + ri(5); b++) {
      const width = 1 + ri(15), top = ri(80), bottom = 100 + ri(3);
      if (r() < 0.2) at += ri(6);
      for (let k = 0; k < width; k++, at++) {
        const noisy = r() < 0.1;
        columns.push({ at: at + (r() < 0.05 ? 0.5 : 0), min: noisy ? ri(100) : top, max: noisy ? 100 + ri(5) : bottom });
      }
    }
    for (let k = columns.length - 1; k > 0; k--) {
      if (r() < 0.3) {
        const j = ri(k + 1);
        [columns[k], columns[j]] = [columns[j]!, columns[k]!];
      }
    }
    const u = r();
    const n = u < 0.05 ? ri(2) : 2 + ri(6);
    let d = ri(5) - 2;
    const dividers: number[] = [];
    for (let k = 0; k < n; k++) {
      dividers.push(d + (r() < 0.2 ? 0.5 : 0));
      d += r() < 0.05 ? -3 : 1 + ri(20);
    }
    if (r() < 0.05 && dividers.length) dividers[ri(dividers.length)] = NaN;
    const minColumns = [undefined, 0, 1, 2, 3, 5][ri(6)];
    const options = minColumns === undefined ? (r() < 0.5 ? undefined : {}) : { minColumns };
    g.add('splitRunAtDividers', { columns, dividers, options }, () => splitRunAtDividers(columns, dividers, options));
    const report = splitRunAtDividers(columns, dividers, options);
    const expected = ri(8);
    g.add('reconcileWithExpected', { found: report.pieces.length, emptyBands: report.emptyBands, expected }, () =>
      reconcileWithExpected(report, expected));
  }

  // runColumnsFromMembers on synthetic member lists.
  for (let i = 0; i < 100; i++) {
    const width = 1 + ri(30);
    const members = Array.from({ length: ri(40) }, () => ri(width * 30));
    const axis = r() < 0.5 ? 'x' : 'y';
    g.add('runColumnsFromMembers', { members, width, axis }, () => runColumnsFromMembers(members, width, axis));
  }

  // The repository's figures: each blob's columns, and the run split at evenly spaced dividers across its box.
  for (const f of ['samples/bar-grouped-viability.png', 'samples/bar-tensile-strength.png', 'samples/histogram-pore-size.png']) {
    const img = readPng(path.join(ROOT, f));
    g.add('readPng', { png: f }, () => ({ width: img.width, height: img.height, hash: fnv(img.data) }));
    for (const rgb of inkColors(img, 3)) {
      const tol = 30;
      const blobs = detectBlobs(colorMask(img, rgb, tol), img.width, img.height, { trackMembership: true, minDiameter: 4 });
      for (const axis of ['x', 'y'] as const) {
        g.add('splitBlobsPng', { png: f, rgb, tol, axis }, () =>
          blobs.map((b) => {
            const cols = runColumnsFromMembers(b.members!, img.width, axis);
            const lo = axis === 'x' ? b.bbox.minX : b.bbox.minY, hi = axis === 'x' ? b.bbox.maxX : b.bbox.maxY;
            const dividers = [0, 1, 2, 3].map((k) => lo + ((hi - lo) * k) / 3);
            return { columns: { n: cols.length, hash: fnv(cols.flatMap((c) => [c.at, c.min, c.max])) }, split: splitRunAtDividers(cols, dividers) };
          }));
      }
    }
  }
  g.write();
});
