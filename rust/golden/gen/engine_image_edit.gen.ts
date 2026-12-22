import { test } from 'vitest';
import path from 'node:path';
import {
  applyImageEditOp,
  clampCropRect,
  cropImage,
  editPointMap,
  maskRegion,
  paperColourAround,
  rotatedSize,
  rotateImageByAngle,
  straightenAngleFromPoints,
  withMasksBlanked,
  type ImageEdit,
  type ImageEditResult,
} from '../../../engine/imageEdit';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

const ROOT = path.resolve(__dirname, '../../..');

/** FNV-1a over bytes; the Rust test computes the same to compare a large image compactly. */
function fnv(values: ArrayLike<number>): number {
  let h = 2166136261;
  for (let i = 0; i < values.length; i++) {
    h ^= values[i]! >>> 0;
    h = Math.imul(h, 16777619) >>> 0;
  }
  return h;
}
const toHex = (data: ArrayLike<number>) => Array.from(data, (v) => v.toString(16).padStart(2, '0')).join('');

/** Small images are recorded whole (hex), large ones by hash. */
const pix = (data: ArrayLike<number>) => (data.length <= 4096 ? { hex: toHex(data) } : { hash: fnv(data), len: data.length });

/** Probe points at which a result's mapPoint is recorded. */
const PROBES: [number, number][] = [[0, 0], [0.5, 0.5], [3.25, 1.75], [-2, 7], [10.5, 4]];
function summary(res: ImageEditResult | null) {
  if (!res) return null;
  return { width: res.width, height: res.height, data: pix(res.data), map: PROBES.map(([x, y]) => res.mapPoint(x, y)) };
}

function synth(r: () => number, w: number, h: number, palette: boolean): Uint8ClampedArray {
  const d = new Uint8ClampedArray(w * h * 4);
  const cols = Array.from({ length: 3 }, () => [Math.floor(r() * 256), Math.floor(r() * 256), Math.floor(r() * 256), r() < 0.2 ? Math.floor(r() * 256) : 255]);
  for (let i = 0; i < w * h; i++) {
    if (palette) {
      const c = cols[Math.floor(r() * (r() < 0.7 ? 1 : 3))]!;
      d.set(c, i * 4);
    } else for (let k = 0; k < 4; k++) d[i * 4 + k] = Math.floor(r() * 256);
  }
  return d;
}

test('golden: engine/imageEdit', () => {
  const g = new Golden('engine_image_edit');
  const r = rng(62);
  const ri = (n: number) => Math.floor(r() * n);

  // clampCropRect: negative sizes, out-of-bounds, fractional, NaN.
  const specials = [NaN, 0, -0, 0.5, -0.5, 1.4999, 2.5, -3, 100, Infinity];
  for (let i = 0; i < 300; i++) {
    const v = () => (r() < 0.15 ? specials[ri(specials.length)]! : (r() - 0.3) * 40);
    const rect = { x: v(), y: v(), width: v(), height: v() };
    const w = 1 + ri(30), h = 1 + ri(30);
    g.add('clampCropRect', [rect, w, h], () => clampCropRect(rect, w, h));
  }

  const editOps = ['rotate-cw', 'rotate-ccw', 'flip-h', 'flip-v'] as const;
  for (let i = 0; i < 60; i++) {
    const w = 1 + ri(9), h = 1 + ri(9);
    const img = synth(r, w, h, false);
    const src = { w, h, hex: toHex(img) };
    for (const op of editOps) g.add('applyImageEditOp', [op, src], () => summary(applyImageEditOp(op, img, w, h)));
    const rect = { x: ri(w + 4) - 2, y: ri(h + 4) - 2, width: ri(w + 4) - 2, height: ri(h + 4) - 2 };
    g.add('cropImage', [src, rect], () => summary(cropImage(img, w, h, rect)));
    const deg = [0, 90, 180, 270, -90, 45, 0.7, -3.2, 12.5, 360, 1e-9][ri(11)]! + (r() < 0.3 ? (r() - 0.5) * 30 : 0);
    g.add('rotateImageByAngle', [src, deg], () => summary(rotateImageByAngle(img, w, h, deg)));
  }

  // paperColourAround / maskRegion / withMasksBlanked on paletted images (so a mode exists), ties included.
  for (let i = 0; i < 80; i++) {
    const w = 2 + ri(14), h = 2 + ri(14);
    const img = synth(r, w, h, r() < 0.8);
    const src = { w, h, hex: toHex(img) };
    const rect = () => ({ x: ri(w + 2) - 1, y: ri(h + 2) - 1, width: ri(w + 2) - 1, height: ri(h + 2) - 1 });
    const a = rect();
    const ring = r() < 0.5 ? undefined : ri(5);
    g.add('paperColourAround', [src, a, ring], () => paperColourAround(img, w, h, a, ring));
    g.add('maskRegion', [src, a], () => summary(maskRegion(img, w, h, a)));
    const regions = Array.from({ length: ri(4) }, rect);
    g.add('withMasksBlanked', [src, regions], () => pix(withMasksBlanked(img, w, h, regions)));
  }

  for (let i = 0; i < 200; i++) {
    const w = 1 + ri(2000), h = 1 + ri(2000);
    const deg = r() < 0.3 ? [0, 90, 180, 270, -45, 30, 1e-12][ri(7)]! : (r() - 0.5) * 720;
    g.add('rotatedSize', [w, h, deg], () => rotatedSize(w, h, deg));
    const edits: ImageEdit[] = [
      { kind: 'crop', fromWidth: w, fromHeight: h, rect: { x: ri(50), y: ri(50), width: 5, height: 5 } },
      { kind: editOps[ri(4)]!, fromWidth: w, fromHeight: h },
      { kind: 'rotate', deg, fromWidth: w, fromHeight: h },
    ];
    for (const e of edits) {
      const p: [number, number] = [(r() - 0.2) * w, (r() - 0.2) * h];
      g.add('editPointMap', [e, p], () => editPointMap(e)(p[0], p[1]));
    }
    const p1 = { x: r() < 0.1 ? 5 : r() * 100, y: r() < 0.1 ? 5 : r() * 100 };
    const p2 = r() < 0.1 ? { ...p1 } : { x: r() < 0.1 ? p1.x : r() * 100, y: r() < 0.1 ? p1.y : r() * 100 };
    g.add('straightenAngleFromPoints', [p1, p2], () => straightenAngleFromPoints(p1, p2));
  }

  // Real figures: a byte checksum (so the Rust decoder is checked against readPng.ts), every op and a deskew.
  for (const file of ['samples/bar-tensile-strength.png', 'samples/pie-filler-composition.png', 'engine/__tests__/fixtures/errorbars/r-barplot-skyblue.png']) {
    const img = readPng(path.join(ROOT, file));
    const { width: w, height: h, data } = img;
    g.add('pngChecksum', [file], () => ({ width: w, height: h, hash: fnv(data) }));
    for (const op of editOps) g.add('applyImageEditOp', [op, { file }], () => summary(applyImageEditOp(op, data, w, h)));
    for (const deg of [1.5, -7, 90, 180]) g.add('rotateImageByAngle', [{ file }, deg], () => summary(rotateImageByAngle(data, w, h, deg)));
    const rect = { x: w * 0.6, y: h * 0.1, width: w * 0.3, height: h * 0.25 };
    g.add('cropImage', [{ file }, rect], () => summary(cropImage(data, w, h, rect)));
    g.add('maskRegion', [{ file }, rect], () => summary(maskRegion(data, w, h, rect)));
    g.add('paperColourAround', [{ file }, rect, undefined], () => paperColourAround(data, w, h, rect));
  }
  g.write();
});
