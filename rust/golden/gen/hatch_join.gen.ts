import { test } from 'vitest';
import path from 'node:path';
import { joinAcrossHatch } from '../../../algorithms/hatchJoin';
import { detectBlobs, type Blob } from '../../../algorithms/blobDetect';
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
const summary = (b: Blob) => ({ ...b, members: b.members ? { n: b.members.length, hash: fnv(b.members) } : undefined });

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

test('golden: algorithms/hatch_join', () => {
  const g = new Golden('hatch_join');
  const r = rng(51);
  const ri = (n: number) => Math.floor(r() * n);
  let nextMember = 0;

  const mk = (minX: number, minY: number, maxX: number, maxY: number, fill: number, withMembers: boolean): Blob => {
    const area = Math.max(1, Math.round((maxX - minX) * (maxY - minY) * fill));
    const b: Blob = {
      centroid: { x: (minX + maxX) / 2 + (r() - 0.5), y: (minY + maxY) / 2 + (r() - 0.5) },
      area,
      diameter: 2 * Math.sqrt(area / Math.PI),
      bbox: { minX, minY, maxX, maxY },
    };
    if (withMembers) b.members = Int32Array.from({ length: 1 + ri(4) }, () => nextMember++);
    return b;
  };

  for (let i = 0; i < 300; i++) {
    const withMembers = r() < 0.5 ? true : r() < 0.5;
    const blobs: Blob[] = [];
    const kinds = 1 + ri(4);
    for (let k = 0; k < kinds; k++) {
      const x0 = ri(400), y0 = ri(300), bw = 10 + ri(40);
      const u = r();
      if (u < 0.4) {
        // Horizontal hatch: slabs with small, nearly regular gaps.
        const n = 2 + ri(8), run = 5 + ri(30), gap = ri(11);
        for (let s = 0; s < n; s++) {
          const jitter = r() < 0.3 ? ri(9) - 4 : 0;
          const top = y0 + s * (run + gap) + jitter;
          blobs.push(mk(x0 + (r() < 0.2 ? ri(5) - 2 : 0), top, x0 + bw, top + run, 0.9 + r() * 0.1, withMembers && r() < 0.95));
        }
      } else if (u < 0.65) {
        // Diagonal hatch: strips whose boxes overlap heavily.
        const n = 2 + ri(5), bh = 30 + ri(80);
        for (let s = 0; s < n; s++) {
          const off = ri(6);
          blobs.push(mk(x0 + off, y0 + ri(8), x0 + bw - ri(6), y0 + bh - ri(8), 0.3 + r() * 0.6, withMembers));
        }
      } else if (u < 0.85) {
        // Separate bars side by side.
        for (let s = 0; s < 2 + ri(4); s++) blobs.push(mk(x0 + s * (bw + 5), y0 + ri(50), x0 + s * (bw + 5) + bw, y0 + 120, 1, withMembers));
      } else {
        // Noise.
        for (let s = 0; s < 2 + ri(6); s++) {
          const x = x0 + ri(60), y = y0 + ri(60);
          blobs.push(mk(x, y, x + 1 + ri(30), y + 1 + ri(30), r() * 0.5, withMembers));
        }
      }
    }
    // Shuffle so input order is not construction order.
    for (let k = blobs.length - 1; k > 0; k--) {
      const j = ri(k + 1);
      [blobs[k], blobs[j]] = [blobs[j]!, blobs[k]!];
    }
    const axis = r() < 0.5 ? 'x' : 'y';
    if (axis === 'y') for (const b of blobs) {
      b.bbox = { minX: b.bbox.minY, minY: b.bbox.minX, maxX: b.bbox.maxY, maxY: b.bbox.maxX };
      b.centroid = { x: b.centroid.y, y: b.centroid.x };
    }
    const u = r();
    const dividers =
      u < 0.5 ? undefined : u < 0.6 ? [0, 500] : Array.from({ length: 3 + ri(10) }, (_, k) => k * (20 + ri(60)) + ri(5));
    g.add('joinAcrossHatch', { blobs, axis, dividers }, () => {
      const out = joinAcrossHatch(blobs, axis, dividers);
      return { blobs: out.blobs.map(summary), joined: out.joined };
    });
  }

  // Large diagonal clusters with members, where the order the cluster is gathered in decides the members' order.
  for (let i = 0; i < 40; i++) {
    const blobs: Blob[] = [];
    const x0 = ri(100), y0 = ri(100), bw = 30 + ri(20), bh = 60 + ri(40);
    for (let s = 0; s < 4 + ri(8); s++) {
      const dx = ri(10), dy = ri(10);
      blobs.push(mk(x0 + dx, y0 + dy, x0 + bw - ri(10) + dx, y0 + bh - ri(10) + dy, 0.5 + r() * 0.5, true));
    }
    for (let k = blobs.length - 1; k > 0; k--) {
      const j = ri(k + 1);
      [blobs[k], blobs[j]] = [blobs[j]!, blobs[k]!];
    }
    g.add('joinAcrossHatch', { blobs, axis: 'x', dividers: undefined }, () => {
      const out = joinAcrossHatch(blobs, 'x');
      return { blobs: out.blobs.map(summary), joined: out.joined };
    });
  }

  // Chained strips: each overlaps only its neighbors, so the cluster is gathered over several steps and the
  // order of that walk decides the merged members' order.
  for (let i = 0; i < 30; i++) {
    const blobs: Blob[] = [];
    const x0 = ri(100), y0 = ri(100), bw = 20 + ri(20), bh = 60 + ri(40), step = Math.round(bw * 0.3);
    for (let s = 0; s < 3 + ri(6); s++) blobs.push(mk(x0 + s * step, y0, x0 + s * step + bw, y0 + bh, 0.9, true));
    for (let k = blobs.length - 1; k > 0; k--) {
      const j = ri(k + 1);
      [blobs[k], blobs[j]] = [blobs[j]!, blobs[k]!];
    }
    g.add('joinAcrossHatch', { blobs, axis: 'y', dividers: undefined }, () => {
      const out = joinAcrossHatch(blobs, 'y');
      return { blobs: out.blobs.map(summary), joined: out.joined };
    });
  }

  // The unit tests' shredded bar.
  const shredded = (pieces: number, gap = 5, run = 27, top = 100) =>
    Array.from({ length: pieces }, (_, i) => {
      const minY = top + i * (run + gap), maxY = minY + run, area = 40 * run;
      return { centroid: { x: 120, y: (minY + maxY) / 2 }, area, diameter: 2 * Math.sqrt(area / Math.PI), bbox: { minX: 100, minY, maxX: 140, maxY } } as Blob;
    });
  for (const n of [1, 2, 3, 8]) {
    const blobs = shredded(n);
    g.add('joinAcrossHatch', { blobs, axis: 'x', dividers: undefined }, () => {
      const out = joinAcrossHatch(blobs, 'x');
      return { blobs: out.blobs.map(summary), joined: out.joined };
    });
  }

  // The repository's figures: blobs of each ink color, joined both ways, with and without dividers.
  for (const f of [
    'samples/bar-hatched-extraction-yield.png',
    'samples/bar-grouped-viability.png',
    'samples/histogram-pore-size.png',
    'engine/__tests__/fixtures/vector/bars-grouped.png',
  ]) {
    const img = readPng(path.join(ROOT, f));
    g.add('readPng', { png: f }, () => ({ width: img.width, height: img.height, hash: fnv(img.data) }));
    for (const rgb of inkColors(img, 3)) {
      const tol = 30;
      const blobs = detectBlobs(colorMask(img, rgb, tol), img.width, img.height, { trackMembership: true, minDiameter: 2 });
      for (const axis of ['x', 'y'] as const) {
        for (const dividers of [undefined, Array.from({ length: 9 }, (_, k) => (k * img.width) / 8)]) {
          g.add('joinAcrossHatchPng', { png: f, rgb, tol, axis, dividers }, () => {
            const out = joinAcrossHatch(blobs, axis, dividers);
            return { blobs: out.blobs.map(summary), joined: out.joined };
          });
        }
      }
    }
  }
  g.write();
});
