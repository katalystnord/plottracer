/**
 * Pure image-editing pixel operations (checkpoint 62) -- rotate 90° and flip,
 * used by ui/'s Image-editing fold-out card. Each op returns the transformed
 * RGBA buffer plus its new dimensions AND a `mapPoint` function that carries any
 * point in the OLD image's pixel space (a calibration handle, a data point, a
 * measurement vertex) to its position in the NEW image -- so the whole document
 * stays aligned when the image is rotated/flipped, not just the raster.
 *
 * All four ops are isometries (they preserve pixel distances and areas), so a
 * Set-scale ratio and distance/area measurements stay valid across them; only
 * the geometry needs re-placing, which mapPoint handles.
 */

export type ImageEditOp = 'rotate-cw' | 'rotate-ccw' | 'flip-h' | 'flip-v';

export interface CropRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Clamp a (possibly out-of-bounds, possibly zero-size) crop rectangle to the
 * image, returning null if nothing usable remains -- so a stray click or an
 * off-image drag can't produce an empty or overflowing crop. */
export function clampCropRect(rect: CropRect, w: number, h: number): CropRect | null {
  const x0 = Math.max(0, Math.min(w, Math.round(Math.min(rect.x, rect.x + rect.width))));
  const y0 = Math.max(0, Math.min(h, Math.round(Math.min(rect.y, rect.y + rect.height))));
  const x1 = Math.max(0, Math.min(w, Math.round(Math.max(rect.x, rect.x + rect.width))));
  const y1 = Math.max(0, Math.min(h, Math.round(Math.max(rect.y, rect.y + rect.height))));
  const width = x1 - x0;
  const height = y1 - y0;
  if (width < 1 || height < 1) return null;
  return { x: x0, y: y0, width, height };
}

/** Crop the image to a clamped rectangle (checkpoint 63). Points shift by the
 * crop origin; a point outside the kept region maps to a negative coordinate
 * (it simply renders off-canvas), same "keep the data, let the geometry fall
 * where it may" stance as rotate/flip. */
export function cropImage(src: Uint8ClampedArray, w: number, h: number, rect: CropRect): ImageEditResult | null {
  const c = clampCropRect(rect, w, h);
  if (!c) return null;
  const dst = new Uint8ClampedArray(c.width * c.height * 4);
  for (let ry = 0; ry < c.height; ry++) {
    for (let rx = 0; rx < c.width; rx++) {
      const s = ((c.y + ry) * w + (c.x + rx)) * 4;
      const d = (ry * c.width + rx) * 4;
      dst[d] = src[s]!;
      dst[d + 1] = src[s + 1]!;
      dst[d + 2] = src[s + 2]!;
      dst[d + 3] = src[s + 3]!;
    }
  }
  return { data: dst, width: c.width, height: c.height, mapPoint: editPointMap({ kind: 'crop', fromWidth: w, fromHeight: h, rect: c }) };
}

/** Whether a map of the picture mirrors it: a flip does, a turn, a crop and a scale do not. */
export function isMirrored(map: (px: number, py: number) => { x: number; y: number }): boolean {
  const o = map(0, 0), i = map(1, 0), j = map(0, 1);
  return (i.x - o.x) * (j.y - o.y) - (i.y - o.y) * (j.x - o.x) < 0;
}

export interface ImageEditResult {
  data: Uint8ClampedArray;
  width: number;
  height: number;
  /** Old-image pixel -> new-image pixel. */
  mapPoint: (px: number, py: number) => { x: number; y: number };
}

/**
 * Rotate the image by an arbitrary angle (checkpoint 64 -- the fine-angle
 * deskew, distinct from the 90° `rotate-cw`/`rotate-ccw` ops). `deg` is
 * positive = clockwise on screen (image y grows downward). The canvas grows to
 * the rotated bounding box so no content is clipped; new corners that fall
 * outside the original raster are transparent. Sampled bilinearly so a small
 * deskew stays legible rather than aliasing. `mapPoint` is the exact affine
 * rotation about the image centre (not the pixel-sampled path), so calibration
 * handles / data points / measurement vertices rotate WITH the raster and keep
 * their geometric relationship -- a calibrated value is unchanged by a deskew,
 * same isometry guarantee as the 90° ops.
 */
export function rotateImageByAngle(src: Uint8ClampedArray, w: number, h: number, deg: number): ImageEditResult {
  const phi = (deg * Math.PI) / 180;
  const cos = Math.cos(phi);
  const sin = Math.sin(phi);
  // ⚑ CEIL A ROUNDING ERROR AND YOU LOSE THE OUTER RING (fixed 2026-07-31).
  // At 180 degrees cos is -1 and sin is 1.22e-16, so |w*cos| + |h*sin| for a
  // 5x5 image is 5.0000000000000006 -- and `Math.ceil` of that is SIX. The
  // canvas then grows a pixel in each direction, which shifts its centre by
  // half a pixel, so the source no longer tiles the destination: the inverse
  // map sends the outermost row AND column outside the source, and a 5x5
  // rotated 180 degrees came back as a 4x4 image padded with blanks. Real
  // data loss, silent, and it applies to 180/270 (and any angle whose exact
  // bounding box is a whole number).
  //
  // Subtracting a sub-pixel epsilon before the ceil absorbs the float noise
  // while leaving every genuine fraction alone: 5.0000000000000006 -> 5, but
  // a real 5.0000001 still ceils to 6, and 45 degrees still grows by root two.
  const { width: nw, height: nh } = rotatedSize(w, h, deg);
  const cx = w / 2;
  const cy = h / 2;
  const ncx = nw / 2;
  const ncy = nh / 2;
  const dst = new Uint8ClampedArray(nw * nh * 4);

  for (let Y = 0; Y < nh; Y++) {
    for (let X = 0; X < nw; X++) {
      // Inverse map (dest -> source): rotate by -phi about the new centre.
      const ux = X + 0.5 - ncx;
      const uy = Y + 0.5 - ncy;
      const sx = ux * cos + uy * sin + cx - 0.5;
      const sy = -ux * sin + uy * cos + cy - 0.5;
      const d = (Y * nw + X) * 4;
      // ⚑ TOLERANCE, not an exact bounds test (2026-07-31). cos(pi/2) is
      // 6.12e-17, not 0, so at a right angle an EDGE pixel's inverse-mapped
      // coordinate lands a rounding error outside [0, w-1] -- measured at
      // -1.5e-16 -- and an exact `< 0` test threw that pixel away as
      // out-of-source, blanking the outermost row or column of a 90/180/270
      // deskew. Found by cross-checking this general path against the integer
      // rotate-cw op, which disagreed on exactly one corner pixel. EDGE_EPS is
      // far below a pixel, so a genuinely outside sample is still refused (and
      // still transparent); only float noise is absorbed. The clamp then keeps
      // the bilinear taps in range, which is what makes accepting the sample
      // safe.
      const EDGE_EPS = 1e-6;
      if (sx < -EDGE_EPS || sx > w - 1 + EDGE_EPS || sy < -EDGE_EPS || sy > h - 1 + EDGE_EPS) {
        dst[d] = dst[d + 1] = dst[d + 2] = dst[d + 3] = 0;
        continue;
      }
      const sxc = Math.min(w - 1, Math.max(0, sx));
      const syc = Math.min(h - 1, Math.max(0, sy));
      const x0 = Math.floor(sxc);
      const y0 = Math.floor(syc);
      const x1 = Math.min(w - 1, x0 + 1);
      const y1 = Math.min(h - 1, y0 + 1);
      // From the CLAMPED coordinates, so a sample absorbed by EDGE_EPS above
      // gets a weight of exactly 0 rather than a tiny negative one.
      const fx = sxc - x0;
      const fy = syc - y0;
      for (let c = 0; c < 4; c++) {
        const p00 = src[(y0 * w + x0) * 4 + c]!;
        const p10 = src[(y0 * w + x1) * 4 + c]!;
        const p01 = src[(y1 * w + x0) * 4 + c]!;
        const p11 = src[(y1 * w + x1) * 4 + c]!;
        const top = p00 + (p10 - p00) * fx;
        const bot = p01 + (p11 - p01) * fx;
        dst[d + c] = top + (bot - top) * fy;
      }
    }
  }

  return { data: dst, width: nw, height: nh, mapPoint: editPointMap({ kind: 'rotate', deg, fromWidth: w, fromHeight: h }) };
}

/** The canvas a rotation by `deg` grows to (the rotated bounding box). */
export function rotatedSize(w: number, h: number, deg: number): { width: number; height: number } {
  const phi = (deg * Math.PI) / 180;
  const cos = Math.cos(phi);
  const sin = Math.sin(phi);
  const CEIL_EPS = 1e-9; // see rotateImageByAngle: a rounding error must not ceil into an extra pixel
  return {
    width: Math.max(1, Math.ceil(Math.abs(w * cos) + Math.abs(h * sin) - CEIL_EPS)),
    height: Math.max(1, Math.ceil(Math.abs(w * sin) + Math.abs(h * cos) - CEIL_EPS)),
  };
}

/** One image edit as the project records it (v2.7 V19): enough, with nothing
 * else, to carry a point from the image before the edit to the image after. */
export type ImageEdit =
  | { kind: 'crop'; fromWidth: number; fromHeight: number; rect: CropRect }
  | { kind: ImageEditOp; fromWidth: number; fromHeight: number }
  | { kind: 'rotate'; deg: number; fromWidth: number; fromHeight: number };

/**
 * Old-image point -> new-image point for one recorded edit. ⚑ THE ONLY PLACE
 * THIS ARITHMETIC LIVES: every op's `mapPoint` is this function, and so is the
 * placement of anything read from a PDF's drawing (engine/drawingPlacement.ts),
 * so the record can never describe a different edit from the one that ran.
 *
 * Coordinates are CONTINUOUS: pixel i spans [i, i+1) (see imageEditRaster.test).
 * ⚑ FIXED 2026-10-15: the 90° ops and the flips used to map with the pixel-INDEX
 * formulas (h-1-y), which is right for an index and one pixel wrong for a
 * continuous point, so after a rotate or flip every handle and point sat a
 * pixel off its ink on one axis. Found by V19's tests, which follow the ink.
 */
export function editPointMap(e: ImageEdit): (px: number, py: number) => { x: number; y: number } {
  const w = e.fromWidth;
  const h = e.fromHeight;
  switch (e.kind) {
    case 'crop':
      return (px, py) => ({ x: px - e.rect.x, y: py - e.rect.y });
    case 'rotate-cw':
      return (px, py) => ({ x: h - py, y: px });
    case 'rotate-ccw':
      return (px, py) => ({ x: py, y: w - px });
    case 'flip-h':
      return (px, py) => ({ x: w - px, y: py });
    case 'flip-v':
      return (px, py) => ({ x: px, y: h - py });
    case 'rotate': {
      const phi = (e.deg * Math.PI) / 180;
      const cos = Math.cos(phi);
      const sin = Math.sin(phi);
      const { width: nw, height: nh } = rotatedSize(w, h, e.deg);
      return (px, py) => {
        const dx = px - w / 2;
        const dy = py - h / 2;
        return { x: dx * cos - dy * sin + nw / 2, y: dx * sin + dy * cos + nh / 2 };
      };
    }
  }
}

/**
 * The rotation (degrees, clockwise-positive) that makes the vector p1->p2
 * horizontal and pointing right -- used by "Auto-straighten" to level a scan
 * off the two calibration points that are meant to lie on the horizontal axis.
 * Returns 0 for a degenerate (zero-length) pair.
 */
export function straightenAngleFromPoints(p1: { x: number; y: number }, p2: { x: number; y: number }): number {
  const vx = p2.x - p1.x;
  const vy = p2.y - p1.y;
  if (vx === 0 && vy === 0) return 0;
  return (Math.atan2(-vy, vx) * 180) / Math.PI;
}

export function applyImageEditOp(op: ImageEditOp, src: Uint8ClampedArray, w: number, h: number): ImageEditResult {
  const rotate = op === 'rotate-cw' || op === 'rotate-ccw';
  const nw = rotate ? h : w;
  const nh = rotate ? w : h;
  const dst = new Uint8ClampedArray(nw * nh * 4);

  const dest = (x: number, y: number): { nx: number; ny: number } => {
    switch (op) {
      case 'rotate-cw':
        return { nx: h - 1 - y, ny: x };
      case 'rotate-ccw':
        return { nx: y, ny: w - 1 - x };
      case 'flip-h':
        return { nx: w - 1 - x, ny: y };
      case 'flip-v':
        return { nx: x, ny: h - 1 - y };
    }
  };

  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const { nx, ny } = dest(x, y);
      const s = (y * w + x) * 4;
      const d = (ny * nw + nx) * 4;
      dst[d] = src[s]!;
      dst[d + 1] = src[s + 1]!;
      dst[d + 2] = src[s + 2]!;
      dst[d + 3] = src[s + 3]!;
    }
  }

  return { data: dst, width: nw, height: nh, mapPoint: editPointMap({ kind: op, fromWidth: w, fromHeight: h }) };
}

/**
 * The colour the figure's paper is, measured on the ring of pixels immediately
 * OUTSIDE a rectangle.
 *
 * ⚑ MEASURED, NOT ASSUMED (tenet 9). "Figures are white" is an assumption that
 * is wrong on every journal that tints its panels, on a grey-backed plot area
 * and on a screenshot taken from a slide. The pixels next to the thing being
 * masked already say what the paper under it is, so we read them instead of
 * declaring it. Modal rather than mean: a mean of white paper and a black frame
 * line is grey, a colour neither present nor plausible, and a trace would then
 * find a grey rectangle where the legend used to be.
 */
export function paperColourAround(
  src: Uint8ClampedArray,
  w: number,
  h: number,
  rect: CropRect,
  ring = 3
): [number, number, number] {
  const c = clampCropRect(rect, w, h);
  const counts = new Map<number, number>();
  if (c) {
    const x0 = Math.max(0, c.x - ring);
    const y0 = Math.max(0, c.y - ring);
    const x1 = Math.min(w, c.x + c.width + ring);
    const y1 = Math.min(h, c.y + c.height + ring);
    for (let y = y0; y < y1; y += 1) {
      for (let x = x0; x < x1; x += 1) {
        const inside = x >= c.x && x < c.x + c.width && y >= c.y && y < c.y + c.height;
        if (inside) continue;
        const s = (y * w + x) * 4;
        const key = (src[s]! << 16) | (src[s + 1]! << 8) | src[s + 2]!;
        counts.set(key, (counts.get(key) ?? 0) + 1);
      }
    }
  }
  let best = -1;
  let bestCount = 0;
  for (const [key, n] of counts) {
    if (n > bestCount) {
      bestCount = n;
      best = key;
    }
  }
  // Nothing to read (the rectangle covers the whole image, or it is degenerate):
  // white is the only answer left, and it is the one a reader would guess.
  if (best < 0) return [255, 255, 255];
  return [(best >> 16) & 255, (best >> 8) & 255, best & 255];
}

/**
 * The figure as every reader sees it: the picture with each masked area blanked out in the paper colour around it
 * (v2.7). A mask is a rectangle over the figure, not paint (David, 2026-11-01): the picture is never changed, so a
 * masked area can be moved or removed and the pixels under it come back. Each area gets the paint `maskRegion`
 * applied for good until v2.7, with its paper colour measured on the picture itself.
 * Returns the picture itself when nothing is masked.
 */
export function withMasksBlanked(
  src: Uint8ClampedArray,
  w: number,
  h: number,
  regions: readonly CropRect[]
): Uint8ClampedArray {
  if (regions.length === 0) return src;
  const out = new Uint8ClampedArray(src);
  for (const r of regions) {
    const c = clampCropRect(r, w, h);
    if (!c) continue;
    const [pr, pg, pb] = paperColourAround(src, w, h, c);
    for (let y = c.y; y < c.y + c.height; y += 1) {
      for (let x = c.x; x < c.x + c.width; x += 1) {
        const d = (y * w + x) * 4;
        out[d] = pr;
        out[d + 1] = pg;
        out[d + 2] = pb;
        out[d + 3] = 255;
      }
    }
  }
  return out;
}

/**
 * ⚑⚑ MASK AN AREA OF THE FIGURE - paint it out with the paper colour around it.
 *
 * David, 2026-09-12, after a legend drawn INSIDE the plot box kept being read as
 * data by trace after trace: *"the legend on the graph still keeps on causing
 * issues. Can it be masked?"* A legend's swatches are the series' own ink, at
 * the series' own size, inside the plot area - so no colour filter, no size
 * test and no plot-box gate can tell them from the bars they describe. The only
 * thing that can is the person looking at the figure, and this is how they say
 * it.
 *
 * ⚑ AN IMAGE EDIT, NOT A SETTING ON ONE MECHANISM. The legend is not in the way
 * of the colour trace in particular: it is in the way of the colour trace, the
 * bar detect, the blob detect, the flood fill and the OCR band, each of which
 * reads raw pixels through a door of its own. Masking the pixels once means
 * every one of them honours it without being taught to, and it rides the same
 * undo, the same snapshot and the same save as a crop. Tenet 10.
 *
 * ⚑ The image keeps its size and every point stays where it is (identity
 * mapPoint), unlike a crop - masking removes EVIDENCE, not geometry.
 */
export function maskRegion(
  src: Uint8ClampedArray,
  w: number,
  h: number,
  rect: CropRect
): ImageEditResult | null {
  const c = clampCropRect(rect, w, h);
  if (!c) return null;
  const [r, g, b] = paperColourAround(src, w, h, c);
  const dst = new Uint8ClampedArray(src);
  for (let y = c.y; y < c.y + c.height; y += 1) {
    for (let x = c.x; x < c.x + c.width; x += 1) {
      const d = (y * w + x) * 4;
      dst[d] = r;
      dst[d + 1] = g;
      dst[d + 2] = b;
      dst[d + 3] = 255;
    }
  }
  return { data: dst, width: w, height: h, mapPoint: (px, py) => ({ x: px, y: py }) };
}
