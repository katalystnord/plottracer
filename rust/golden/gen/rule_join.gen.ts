import { test } from 'vitest';
import path from 'node:path';
import { joinAcrossRule } from '../../../algorithms/ruleJoin';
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

test('golden: algorithms/rule_join', () => {
  const g = new Golden('rule_join');
  const r = rng(61);
  const ri = (n: number) => Math.floor(r() * n);
  let nextMember = 0;
  const mk = (minX: number, minY: number, maxX: number, maxY: number, withMembers: boolean): Blob => {
    const area = Math.max(1, (maxX - minX) * (maxY - minY));
    const b: Blob = {
      centroid: { x: (minX + maxX) / 2 + r() - 0.5, y: (minY + maxY) / 2 + r() - 0.5 },
      area,
      diameter: 2 * Math.sqrt(area / Math.PI),
      bbox: { minX, minY, maxX, maxY },
    };
    if (withMembers) b.members = Int32Array.from({ length: 1 + ri(3) }, () => nextMember++);
    return b;
  };

  for (let i = 0; i < 400; i++) {
    const at = 100 + ri(100) + (r() < 0.3 ? 0.5 : 0);
    const tol = [0, 1, 2, 3, 2.5][ri(5)]!;
    const withMembers = r() < 0.7;
    const blobs: Blob[] = [];
    for (let k = 0; k < 1 + ri(6); k++) {
      const x0 = ri(300), w = 10 + ri(30);
      const u = r();
      if (u < 0.5) {
        // A severed span: one piece above the rule, one below, each within a few pixels of it.
        const up = at - ri(5), down = at + ri(5);
        blobs.push(mk(x0, up - 10 - ri(60), x0 + w, up, withMembers && r() < 0.9));
        blobs.push(mk(x0 + ri(5) - 2, down, x0 + w + ri(5) - 2, down + 10 + ri(60), withMembers));
      } else if (u < 0.6) {
        // One piece above, TWO candidates below of the same width: the first match wins.
        blobs.push(mk(x0, at - 10 - ri(60), x0 + w, at - ri(3), withMembers));
        blobs.push(mk(x0, at + ri(3), x0 + w, at + 10 + ri(60), withMembers));
        blobs.push(mk(x0 + ri(3) - 1, at + ri(3), x0 + w + ri(3) - 1, at + 10 + ri(60), withMembers));
      } else if (u < 0.7) {
        blobs.push(mk(x0, at - ri(80) - 5, x0 + w, at - ri(4), withMembers)); // above only
      } else if (u < 0.85) {
        blobs.push(mk(x0, at + ri(4), x0 + w, at + 5 + ri(80), withMembers)); // below only
      } else {
        blobs.push(mk(x0, at - 30, x0 + w, at + 30, withMembers)); // straddles it
      }
    }
    for (let k = blobs.length - 1; k > 0; k--) {
      const j = ri(k + 1);
      [blobs[k], blobs[j]] = [blobs[j]!, blobs[k]!];
    }
    const axis = r() < 0.5 ? 'x' : 'y';
    if (axis === 'y') for (const b of blobs) {
      b.bbox = { minX: b.bbox.minY, minY: b.bbox.minX, maxX: b.bbox.maxY, maxY: b.bbox.maxX };
      b.centroid = { x: b.centroid.y, y: b.centroid.x };
    }
    const rule = { atPixel: at, tolerancePx: tol };
    g.add('joinAcrossRule', { blobs, axis, rule }, () => {
      const out = joinAcrossRule(blobs, axis, rule);
      return { blobs: out.blobs.map(summary), joined: out.joined };
    });
  }

  // The repository's figures, at rules placed on the blobs' own edges.
  for (const f of ['samples/bar-floating-temperature.png', 'samples/bar-grouped-viability.png', 'samples/candlestick-trading-week.png']) {
    const img = readPng(path.join(ROOT, f));
    g.add('readPng', { png: f }, () => ({ width: img.width, height: img.height, hash: fnv(img.data) }));
    for (const rgb of inkColors(img, 3)) {
      const tol = 30;
      const blobs = detectBlobs(colorMask(img, rgb, tol), img.width, img.height, { trackMembership: true, minDiameter: 2 });
      if (blobs.length === 0) continue;
      for (let k = 0; k < 3; k++) {
        const b = blobs[ri(blobs.length)]!;
        const axis = k === 2 ? 'y' : 'x';
        const rule = { atPixel: (axis === 'x' ? b.bbox.maxY : b.bbox.maxX) + ri(3), tolerancePx: 1 + ri(4) };
        g.add('joinAcrossRulePng', { png: f, rgb, tol, axis, rule }, () => {
          const out = joinAcrossRule(blobs, axis, rule);
          return { blobs: out.blobs.map(summary), joined: out.joined };
        });
      }
    }
  }
  g.write();
});
