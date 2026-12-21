// Reduces a binary color mask to one point per scatter marker. detectBlobs
// finds the 8-connected groups of selected pixels with their centroid, size
// and bounding box, filtered by an equivalent-circle diameter window.
// markerCentres then recovers the marker itself (or markers) inside one blob
// when thin same-color lines such as error bars touch it and would drag the
// plain centroid, using a morphological opening with a chamfer disc.
// Pixel (x, y) is the square [x, x+1) by [y, y+1); positions use that space.
// Written from docs/cleanroom/spec/algorithms/blobDetect.md (clean-room rewrite, 2026-12-21)

import type { Point2D } from './segmentFill.js';

export interface Blob {
  centroid: Point2D;
  area: number;
  diameter: number;
  bbox: { minX: number; minY: number; maxX: number; maxY: number };
  members?: Int32Array;
}

export interface BlobDetectOptions {
  trackMembership?: boolean;
  minDiameter?: number;
  maxDiameter?: number;
}

/** Diameter of the circle with the same area as `n` pixels. */
const equivalentDiameter = (n: number): number => 2 * Math.sqrt(n / Math.PI);

/**
 * Calls `visit` with the cell indices of each 8-connected group of truthy
 * cells in a w-by-h grid, in raster order of each group's first cell.
 */
function forEachComponent(
  cells: ArrayLike<number>,
  w: number,
  h: number,
  visit: (indices: number[]) => void,
): void {
  const seen = new Uint8Array(w * h);
  const stack: number[] = [];
  for (let start = 0; start < w * h; start++) {
    if (!cells[start] || seen[start]) continue;
    const group: number[] = [];
    seen[start] = 1;
    stack.push(start);
    while (stack.length > 0) {
      const p = stack.pop()!;
      group.push(p);
      const px = p % w;
      const py = (p - px) / w;
      for (let ny = Math.max(0, py - 1); ny <= Math.min(h - 1, py + 1); ny++) {
        for (let nx = Math.max(0, px - 1); nx <= Math.min(w - 1, px + 1); nx++) {
          const q = ny * w + nx;
          if (cells[q] && !seen[q]) {
            seen[q] = 1;
            stack.push(q);
          }
        }
      }
    }
    visit(group);
  }
}

export function detectBlobs(
  mask: Uint8Array,
  width: number,
  height: number,
  opts: BlobDetectOptions = {},
): Blob[] {
  const minD = opts.minDiameter ?? 0;
  const maxD = opts.maxDiameter ?? Infinity;
  const blobs: Blob[] = [];
  forEachComponent(mask, width, height, (group) => {
    const n = group.length;
    const diameter = equivalentDiameter(n);
    // Written as a positive test so a NaN bound rejects everything.
    if (!(diameter >= minD && diameter <= maxD)) return;
    let sumX = 0, sumY = 0;
    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    for (const p of group) {
      const x = p % width;
      const y = (p - x) / width;
      sumX += x;
      sumY += y;
      if (x < minX) minX = x;
      if (x > maxX) maxX = x;
      if (y < minY) minY = y;
      if (y > maxY) maxY = y;
    }
    const blob: Blob = {
      centroid: { x: sumX / n + 0.5, y: sumY / n + 0.5 },
      area: n,
      diameter,
      bbox: { minX, minY, maxX: maxX + 1, maxY: maxY + 1 },
    };
    if (opts.trackMembership === true) blob.members = Int32Array.from(group).sort();
    blobs.push(blob);
  });
  return blobs;
}

/**
 * Chamfer 3-4 distance from every cell to the nearest source cell (straight
 * step 3, diagonal step 4, so two cells are 3*max(dx,dy) + min(dx,dy) apart).
 * A forward and a backward raster pass are exact for this metric.
 */
function chamferDistance(isSource: Uint8Array, w: number, h: number): Float64Array {
  const d = new Float64Array(w * h);
  for (let i = 0; i < d.length; i++) d[i] = isSource[i] ? 0 : Infinity;
  const relax = (i: number, x: number, y: number, dx: number, dy: number, cost: number) => {
    const nx = x + dx;
    const ny = y + dy;
    if (nx < 0 || nx >= w || ny < 0 || ny >= h) return;
    const v = d[ny * w + nx]! + cost;
    if (v < d[i]!) d[i] = v;
  };
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = y * w + x;
      relax(i, x, y, -1, 0, 3);
      relax(i, x, y, -1, -1, 4);
      relax(i, x, y, 0, -1, 3);
      relax(i, x, y, 1, -1, 4);
    }
  }
  for (let y = h - 1; y >= 0; y--) {
    for (let x = w - 1; x >= 0; x--) {
      const i = y * w + x;
      relax(i, x, y, 1, 0, 3);
      relax(i, x, y, 1, 1, 4);
      relax(i, x, y, 0, 1, 3);
      relax(i, x, y, -1, 1, 4);
    }
  }
  return d;
}

export function markerCentres(
  blob: Blob,
  width: number,
  opts: { radius?: number; keep?: number; minDiameter?: number } = {},
): Point2D[] {
  const radius = opts.radius ?? 2;
  const keep = opts.keep ?? 0.8;
  const minDiameter = opts.minDiameter ?? 0;
  const members = blob.members;
  const fallback = [blob.centroid];
  if (!members || members.length === 0) return fallback;

  // A local grid around the members with a one-cell empty border, so the
  // nearest pixel outside the blob is always inside the grid.
  let loX = Infinity, loY = Infinity, hiX = -Infinity, hiY = -Infinity;
  for (const m of members) {
    const x = m % width;
    const y = (m - x) / width;
    loX = Math.min(loX, x);
    hiX = Math.max(hiX, x);
    loY = Math.min(loY, y);
    hiY = Math.max(hiY, y);
  }
  const gx = loX - 1;
  const gy = loY - 1;
  const w = hiX - loX + 3;
  const h = hiY - loY + 3;
  const inBlob = new Uint8Array(w * h);
  for (const m of members) {
    const x = m % width;
    const y = (m - x) / width;
    inBlob[(y - gy) * w + (x - gx)] = 1;
  }

  // Erosion: deep pixels are farther than the disc radius from the outside.
  const outside = inBlob.map((v) => (v ? 0 : 1));
  const toOutside = chamferDistance(outside, w, h);
  const reach = 3 * radius;
  const deep = new Uint8Array(w * h);
  let deepCount = 0;
  for (let i = 0; i < deep.length; i++) {
    if (inBlob[i] && toOutside[i]! > reach) {
      deep[i] = 1;
      deepCount++;
    }
  }
  if (deepCount === 0) return fallback;

  // Dilation back, restricted to the blob: the opened set.
  const toDeep = chamferDistance(deep, w, h);
  const opened = new Uint8Array(w * h);
  let openedCount = 0;
  for (let i = 0; i < opened.length; i++) {
    if (inBlob[i] && toDeep[i]! <= reach) {
      opened[i] = 1;
      openedCount++;
    }
  }
  // The opening barely changed the blob: a lone marker, keep its centroid.
  if (openedCount >= keep * members.length) return fallback;

  // Offsets from the bbox corner keep the sums small; the mean is the same.
  const X0 = Math.floor(blob.bbox.minX) - 1;
  const Y0 = Math.floor(blob.bbox.minY) - 1;
  const centres: Point2D[] = [];
  forEachComponent(opened, w, h, (part) => {
    const n = part.length;
    if (!(equivalentDiameter(n) >= minDiameter)) return;
    let sx = 0, sy = 0;
    for (const i of part) {
      const lx = i % w;
      const ly = (i - lx) / w;
      sx += lx + gx - X0;
      sy += ly + gy - Y0;
    }
    centres.push({ x: X0 + sx / n + 0.5, y: Y0 + sy / n + 0.5 });
  });
  return centres.length > 0 ? centres : fallback;
}
