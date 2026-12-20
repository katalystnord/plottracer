/**
 * Finding an error bar's end from the image (v2.9, proposed 2026-12-19; not yet agreed with David).
 *
 * The drag gesture (errorCapture.ts) has the user point at each cap. This is the same measurement taken by walking
 * the figure: from a datum, along the line its value axis runs on screen, follow the stem the figure draws to where
 * it ends, and report that end. One side at a time; the caller asks for both.
 *
 * ⚑⚑ AN END IS REPORTED ONLY WHERE THE FIGURE DRAWS ONE (Tenet 9). There is no mirroring here and no default
 * length: a side with no stem beyond its marker, a stem lost in a bar of its own ink, or a stem that runs on into
 * other ink is ABSENT, with the reason, and the caller says so where the user will see it. The drag's mirrored cap is
 * a starting position for a person who is about to look; a finder that mirrored would be recording a reading nobody
 * took. Upstream WebPlotDigitizer's finder (#407) mirrors an unseen side and marks it; we record nothing there.
 *
 * HOW. At each step along the walk the ink is measured ACROSS it: a marker is wide, a stem narrow, a cap a short
 * wide run where the stem stops. So a bar is: ink from the datum, a stretch of narrow stem, then the end, at the
 * middle of the cap's thickness where there is a cap, else where the stem's ink falls below half. "Ink" is how far a
 * pixel lies from the paper toward the datum's own colour (a projection, so an anti-aliased edge counts by half and a
 * pale gridline of another colour barely counts); a stem drawn in another colour than its marker is found by a
 * second walk that counts any ink.
 *
 * Pixel space, like errorCapture.ts: nothing is asked of the axes but the direction, so it works on every type that
 * can carry error. Pure and headless: no DOM, no engine or core imports.
 */

export interface Point2D {
  x: number;
  y: number;
}

export interface RasterImage {
  data: Uint8ClampedArray | Uint8Array;
  width: number;
  height: number;
}

export type RGB = readonly [number, number, number];

export type ErrorEnd =
  | {
      kind: 'found';
      /** Image pixels: the middle of the cap's thickness, or where an uncapped stem's ink falls below half. */
      end: Point2D;
      capped: boolean;
    }
  | {
      kind: 'absent';
      /** no-stem: nothing narrow leaves the marker on this side; runs-on: the ink carries on past `maxLength` (into an
       * axis, a frame, another series), so where the bar stops cannot be told. */
      why: 'no-stem' | 'runs-on';
    };

/** How far, in px, ink across the walk is looked for on each side of the walk's line. */
const ACROSS = 14;
/** Step along the walk, px. */
const STEP = 0.25;
/** A stem is at most this wide, px, and narrower than half the marker. */
const STEM_MAX = 4.5;
/** The stem must run at least this far, px, to count as one (a marker's own edge is not a bar). */
const STEM_MIN_LENGTH = 3;
/** A marker is at most this long along the walk, px. */
const MARKER_MAX = 14;
/** The walk's line may drift this far sideways, px, to stay on a stem that is not exactly through the datum. */
const DRIFT = 2.5;

/** Bilinear sample of one channel set at image coordinates (pixel centers at +0.5). */
function sample(img: RasterImage, x: number, y: number): [number, number, number] {
  const u = Math.min(Math.max(x - 0.5, 0), img.width - 1);
  const v = Math.min(Math.max(y - 0.5, 0), img.height - 1);
  const x0 = Math.floor(u), y0 = Math.floor(v);
  const x1 = Math.min(x0 + 1, img.width - 1), y1 = Math.min(y0 + 1, img.height - 1);
  const fx = u - x0, fy = v - y0;
  const at = (xx: number, yy: number, c: number) => img.data[(yy * img.width + xx) * 4 + c]!;
  const out: [number, number, number] = [0, 0, 0];
  for (let c = 0; c < 3; c++) {
    out[c] = (at(x0, y0, c) * (1 - fx) + at(x1, y0, c) * fx) * (1 - fy) + (at(x0, y1, c) * (1 - fx) + at(x1, y1, c) * fx) * fy;
  }
  return out;
}

/** How much of `ink` a pixel holds, 0 (paper) to 1, by projection onto paper->ink; `ink` null counts any ink. */
function coverageFn(img: RasterImage, paper: RGB, ink: RGB | null): (x: number, y: number) => number {
  if (ink) {
    const d = [ink[0] - paper[0], ink[1] - paper[1], ink[2] - paper[2]];
    const dd = d[0]! * d[0]! + d[1]! * d[1]! + d[2]! * d[2]!;
    if (dd < 40 * 40) return () => 0; // the datum's colour is the paper's: nothing to follow by it
    return (x, y) => {
      const c = sample(img, x, y);
      const t = ((c[0] - paper[0]) * d[0]! + (c[1] - paper[1]) * d[1]! + (c[2] - paper[2]) * d[2]!) / dd;
      const k = Math.min(Math.max(t, 0), 1);
      // only colors on the way from the paper to the ink: a third color that happens to lie in that direction (white
      // against a bar's fill, read toward a gray stem) is not this ink
      const off = Math.hypot(c[0] - paper[0] - t * d[0]!, c[1] - paper[1] - t * d[1]!, c[2] - paper[2] - t * d[2]!);
      return off > 30 ? 0 : k;
    };
  }
  return (x, y) => {
    const c = sample(img, x, y);
    return Math.min(Math.hypot(c[0] - paper[0], c[1] - paper[1], c[2] - paper[2]) / 120, 1);
  };
}

/** One walk with one notion of ink. */
function walk(img: RasterImage, datum: Point2D, dir: Point2D, maxLength: number, cov: (x: number, y: number) => number): ErrorEnd {
  const n = { x: -dir.y, y: dir.x };
  let offset = 0; // sideways drift of the stem's center from the walk's line
  const widths: number[] = [];
  const centers: number[] = [];
  let lastOn = -1;
  let started = false;
  for (let i = 0; i * STEP <= maxLength; i++) {
    const t = i * STEP;
    const at = (s: number) => cov(datum.x + dir.x * t + n.x * s, datum.y + dir.y * t + n.y * s);
    // the ink across, at 0.5 px spacing, and the run containing the tracked center
    let best = -1, bestS = offset;
    for (let s = offset - 1; s <= offset + 1; s += 0.5) {
      const c = at(s);
      // among equal ink, the position nearest the walk's own line: across a marker's solid top every position is
      // full, and taking the first would walk the tracked center off sideways, away from the stem beyond it
      if (c > best + 1e-6 || (c >= best - 1e-6 && Math.abs(s) < Math.abs(bestS))) { best = Math.max(best, c); bestS = s; }
    }
    const on = best >= 0.5;
    if (on) {
      if (Math.abs(bestS) <= DRIFT) offset = bestS;
      let w = 0;
      for (let s = offset; s <= offset + ACROSS && at(s) >= 0.5; s += 0.5) w += 0.5;
      for (let s = offset - 0.5; s >= offset - ACROSS && at(s) >= 0.5; s -= 0.5) w += 0.5;
      widths[i] = w;
      centers[i] = best;
      lastOn = i;
      started = true;
    } else {
      widths[i] = 0;
      centers[i] = best;
      // a hollow or white-filled marker: paper at the datum, ink further out
      if (!started && t <= 12) continue;
      // inside a hollow marker's ring the walk crosses the ring, then paper, then reaches the stem: a gap that close
      // to the datum is the ring's inside, not the bar's end
      if (started && t <= 12 && (i - lastOn) * STEP <= 6) continue;
      // a gap of more than a pixel ends the bar
      if (started && (i - lastOn) * STEP > 1) break;
      if (!started) return { kind: 'absent', why: 'no-stem' };
    }
  }
  if (!started) return { kind: 'absent', why: 'no-stem' };
  if (lastOn * STEP >= maxLength - 1) return { kind: 'absent', why: 'runs-on' };

  // the marker: the widest ink near the datum; the stem: a stretch narrower than both STEM_MAX and half the marker
  const markerWidth = Math.max(...widths.slice(0, Math.min(widths.length, Math.round(12 / STEP))));
  // with no marker wider than a stem where the walk starts (a bar's own end, a stem seen inside a bar), any ink up to
  // STEM_MAX wide is stem
  const narrow = markerWidth > STEM_MAX ? Math.min(STEM_MAX, Math.max(markerWidth / 2, 1)) : STEM_MAX;
  // ⚑ The stem starts where the marker ends, and a marker is short: wide ink running on past MARKER_MAX is a bar's
  // fill (or a line), not a marker, and a narrow run beyond it (a category tick under the baseline, measured on a
  // seaborn bar chart 2026-12-20) is not this datum's error bar.
  const firstNarrow = widths.findIndex((wd, i) => i <= lastOn && wd > 0 && wd <= narrow);
  if (firstNarrow < 0 || firstNarrow * STEP > MARKER_MAX) return { kind: 'absent', why: 'no-stem' };
  let run = 0, stemRun = 0;
  const stemWidths: number[] = [];
  for (let i = 0; i <= lastOn; i++) {
    if (widths[i]! > 0 && widths[i]! <= narrow) {
      run++;
      stemWidths.push(widths[i]!);
    } else run = 0;
    stemRun = Math.max(stemRun, run);
  }
  if (stemRun * STEP < STEM_MIN_LENGTH) return { kind: 'absent', why: 'no-stem' };
  stemWidths.sort((a, b) => a - b);
  const stemWidth = stemWidths[stemWidths.length >> 1]!;

  // the cap: a wide run at the far end, at least two stems wide and the stem plus 2 px (Stata draws a 4 px cap on a
  // 1 px stem; David's grouped bar chart, 2026-12-20)
  const capWide = Math.max(2 * stemWidth, stemWidth + 2);
  let capHi = -1, capLo = -1;
  // ⚑ never back past where the stem starts: on a whisker shorter than the search (6 px, from a bar's top edge), the
  // search reached the bar's own outline at the start and recorded the bar's top as the cap
  for (let i = lastOn; i > firstNarrow && (lastOn - i) * STEP <= stemWidth + 4; i--) {
    if (widths[i]! >= capWide) {
      if (capHi < 0) capHi = i;
      capLo = i;
    } else if (capHi >= 0) break;
  }
  if (capHi >= 0) {
    const t = ((capLo + capHi) / 2) * STEP;
    return { kind: 'found', capped: true, end: { x: datum.x + dir.x * t + n.x * offset, y: datum.y + dir.y * t + n.y * offset } };
  }
  // uncapped: where the stem's center ink falls through half, between the last step on and the next
  const c0 = centers[lastOn]!, c1 = centers[lastOn + 1] ?? 0;
  const frac = c0 > c1 ? (c0 - 0.5) / (c0 - c1) : 0;
  const t = (lastOn + Math.min(Math.max(frac, 0), 1)) * STEP;
  return { kind: 'found', capped: false, end: { x: datum.x + dir.x * t + n.x * offset, y: datum.y + dir.y * t + n.y * offset } };
}

/** The datum's own ink colour: the pixel at its center, or (a hollow marker) the first ink out along the walk. */
function inkAt(img: RasterImage, datum: Point2D, dir: Point2D, paper: RGB): RGB | null {
  for (let t = 0; t <= 12; t += 0.5) {
    const c = sample(img, datum.x + dir.x * t, datum.y + dir.y * t);
    if (Math.hypot(c[0] - paper[0], c[1] - paper[1], c[2] - paper[2]) >= 80) return [c[0], c[1], c[2]];
  }
  return null;
}

/**
 * Where the error bar on one side of `datum` ends, walking along `dir` (a unit vector in image pixels), or why there
 * is none. `maxLength` bounds the walk (the data area's edge, say): a bar reaching it is reported as running on.
 */
export function findErrorEnd(img: RasterImage, datum: Point2D, dir: Point2D, paper: RGB, maxLength: number): ErrorEnd {
  const len = Math.hypot(dir.x, dir.y);
  if (!(len > 0)) return { kind: 'absent', why: 'no-stem' };
  const d = { x: dir.x / len, y: dir.y / len };
  const own = inkAt(img, datum, d, paper);
  const byOwn = own ? walk(img, datum, d, maxLength, coverageFn(img, paper, own)) : null;
  if (byOwn && byOwn.kind === 'found') return byOwn;
  // a stem in another color than its marker (a black bar on a colored marker): followed by its own ink, the first
  // color along the walk that is neither the marker's nor the paper's
  if (own) {
    for (let t = 1; t <= MARKER_MAX + 4; t += 0.5) {
      const c = sample(img, datum.x + d.x * t, datum.y + d.y * t);
      const far = (q: RGB) => Math.hypot(c[0] - q[0], c[1] - q[1], c[2] - q[2]);
      if (far(own) < 80 || far(paper) < 80) continue;
      const byStem = walk(img, datum, d, maxLength, coverageFn(img, paper, [c[0], c[1], c[2]]));
      if (byStem.kind === 'found') return byStem;
      break;
    }
  }
  const byAny = walk(img, datum, d, maxLength, coverageFn(img, paper, null));
  if (byAny.kind === 'found') return byAny;
  return byOwn ?? byAny;
}

/**
 * Both ends of one bar: `dir` and its opposite, each bounded by its own `max`. Where one side is found and the other
 * is not, the other is walked once more by the found bar's own ink, against the fill its walk starts in: a black
 * error bar drawn down into a colored bar has a stem of its own color there, which a walk by the bar's color (the
 * datum's ink) or by any ink (the bar is ink too) cannot see.
 */
export function findErrorEnds(img: RasterImage, datum: Point2D, dir: Point2D, paper: RGB, maxForward: number, maxBack: number): [ErrorEnd, ErrorEnd] {
  const len = Math.hypot(dir.x, dir.y);
  if (!(len > 0)) return [{ kind: 'absent', why: 'no-stem' }, { kind: 'absent', why: 'no-stem' }];
  const fwd = { x: dir.x / len, y: dir.y / len };
  const back = { x: -fwd.x, y: -fwd.y };
  const ends: [ErrorEnd, ErrorEnd] = [findErrorEnd(img, datum, fwd, paper, maxForward), findErrorEnd(img, datum, back, paper, maxBack)];
  for (const [found, missing, d, max] of [[0, 1, back, maxBack], [1, 0, fwd, maxForward]] as const) {
    const f = ends[found];
    if (f.kind !== 'found' || ends[missing].kind === 'found') continue;
    // the stem's own ink, 2 px back from its end toward the datum: an uncapped end is where the ink falls through half
    const toward = found === 0 ? fwd : back;
    // ⚑ the strongest pixel across it, not the bilinear value at the walk's line: a 1 px stem on a pixel boundary
    // sampled there is half paper (Stata's gray whisker read as [181, 197, 193], too pale to see inside the bar)
    const across = { x: -toward.y, y: toward.x };
    let stemInk = sample(img, f.end.x - toward.x * 2, f.end.y - toward.y * 2);
    for (let o = -2; o <= 2; o += 0.5) {
      const c = sample(img, f.end.x - toward.x * 2 + across.x * o, f.end.y - toward.y * 2 + across.y * o);
      const dist = (q: number[]) => Math.hypot(q[0]! - paper[0], q[1]! - paper[1], q[2]! - paper[2]);
      if (dist(c) > dist(stemInk)) stemInk = c;
    }
    // the fill beside the stem, not on it: a few px into the walk and 6 px to either side, whichever differs more
    // from the stem's ink
    const side = { x: -d.y, y: d.x };
    const beside = [6, -6].map((o) => sample(img, datum.x + d.x * 3 + side.x * o, datum.y + d.y * 3 + side.y * o));
    const far = (c: number[]) => Math.hypot(c[0]! - stemInk[0], c[1]! - stemInk[1], c[2]! - stemInk[2]);
    const fill = far(beside[0]!) >= far(beside[1]!) ? beside[0]! : beside[1]!;
    // 40, as coverageFn's own floor: Stata's gray whisker is 49 from the blue fill it crosses
    if (Math.hypot(stemInk[0] - fill[0], stemInk[1] - fill[1], stemInk[2] - fill[2]) < 40) continue;
    const again = walk(img, datum, d, max, coverageFn(img, fill, stemInk));
    if (again.kind === 'found') ends[missing] = again;
  }
  return ends;
}
