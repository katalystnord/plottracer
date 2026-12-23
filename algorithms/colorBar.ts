/**
 * The colour bar - turning a cell's colour back into a POSITION on the key
 * (v2.2, heatmaps, phase 1).
 *
 * ⚑⚑ WHY THIS IS THE FIRST THING BUILT, AND WHY IT GETS THIS MUCH CARE. In a
 * heatmap the colour IS the value, so a colour error is a VALUE error - and it
 * is SILENT. On a bar chart a slightly-off colour still lands inside the
 * tolerance ball and finds the right bar; the number that comes out is still
 * the bar's. Here, a JPEG-shifted cell returns a slightly WRONG NUMBER with no
 * symptom anywhere: no missing point, no refusal, no visibly odd trace. Tenet
 * 1's worst shape.
 *
 * ⚑ SO THIS MODULE RETURNS A MEASUREMENT, NOT AN ANSWER. Every inversion comes
 * back with the evidence for itself:
 *
 *   distance ....... how far the queried colour sits OFF the ramp. Zero on a
 *                    clean PNG; a few counts under JPEG; large for a gridline,
 *                    a printed number or a significance asterisk that was never
 *                    on the key at all.
 *   tLow..tHigh .... the stretch of the key this colour CANNOT be told apart
 *                    from, at that measured colour error. This is the key's own
 *                    resolution, read off the key. It widens exactly where the
 *                    ramp is ill-conditioned - the ends of `jet`, where a large
 *                    value change makes a small colour change - so the figure's
 *                    own weakness shows up as a wider band instead of as a
 *                    confidently wrong number.
 *   rivals ......... OTHER, disjoint stretches equally consistent with this
 *                    colour. A cyclic map (`hsv`) has the same colour at both
 *                    ends, and there the position is not merely imprecise, it is
 *                    AMBIGUOUS. Two candidates is a fact about the figure; we
 *                    report it rather than pick.
 *
 * That is tenets 9 + 10: we record what the pixels support and let the
 * disagreement be visible. It is the same corroboration principle the bar
 * retake settled on, arriving early because here it is cheap.
 *
 * ⚑ THE UNCERTAINTY IS AN INTERVAL IN POSITION, NOT A DERIVATIVE - deliberately.
 * A band converts through ANY monotone scale (including the log colour bars that
 * are ordinary in older papers) by mapping its two ends, with no calculus and no
 * error propagation. It also degrades gracefully where a derivative blows up: on
 * a FLAT stretch of ramp the band simply gets wide, where `dt/dE` would be
 * infinite and would have to be laundered into a null on its way to the record
 * (see the curve-fit overflow: `null * x === 0`).
 *
 * ⚑ POSITION ONLY - this module never produces a value. Position → value is two
 * labelled ticks on the key, i.e. the ordinary axis machinery, log rule
 * included (`core/axes/logScale.ts`). Keeping that out of here is what makes the
 * colour bar just another axis rather than a special mechanism.
 *
 * ⚑ RGB EUCLIDEAN, NOT A PERCEPTUAL SPACE, and that is a considered choice. We
 * are not asking "do these look alike to a human" - we are matching a rendered
 * pixel against the ramp in the SAME rendering. The error we are chasing (8-bit
 * rounding, JPEG chroma quantisation, anti-aliasing) lives in RGB, and the rest
 * of the extraction stack already measures colour there (`colorFilter.ts`).
 *
 * Pure: bytes in, numbers out. No DOM, no engine imports, no `core/` imports.
 */

import type { RGB } from './colorFilter.js';

/** A point in image-pixel space. Local, so this file needs nothing from `core/`. */
export interface Point2D {
  x: number;
  y: number;
}

/**
 * The smallest colour difference we are willing to treat as real, as an RGB
 * Euclidean distance.
 *
 * A FLOOR, not a claim about any particular encoder: it is the width the
 * indistinguishable band gets when a cell matches the ramp EXACTLY (distance 0),
 * which is the common case on a PNG. Without it, a perfect match would report
 * zero uncertainty - which no measurement off an 8-bit image has ever had. Where
 * the measured error is larger, the measured error is used instead.
 */
export const COLOR_NOISE_FLOOR = 4;

/**
 * A strip shorter than this cannot be sampled meaningfully - there is nowhere
 * near enough of the ramp to invert against, and at this size the two clicks are
 * far more likely to be a mis-click than a key.
 */
export const MIN_STRIP_LENGTH_PX = 8;

/**
 * How much colour a strip must actually SPAN (the diagonal of the sampled
 * colours' RGB bounding box) before we accept it as a key.
 *
 * ⚑ This exists for one specific, likely user error: clicking the two ends
 * ACROSS the bar's width instead of ALONG its length. That gives a strip of one
 * flat colour, on which every cell in the figure inverts to the same meaningless
 * position - silently. Real published keys span hundreds of units here (viridis
 * runs dark purple to yellow); pure sensor/JPEG noise on a flat fill spans
 * around ten. The gap between those two populations is wide enough that this
 * threshold is not a tuning parameter.
 */
export const MIN_RAMP_SPREAD = 24;

/** One position along the key, and the colour found there. */
export interface ColorBarSample {
  /** Position along the strip, 0 at `from` and 1 at `to`. */
  t: number;
  rgb: RGB;
  /**
   * HOW MUCH THE BAND VARIES ACROSS ITS THICKNESS AT THIS POSITION - the scan's
   * own noise, measured off the figure rather than assumed.
   *
   * ⚑⚑ DAVID'S PROPOSAL, 2026-08-20: *"We can always get an estimate for the
   * tolerance needed from every colour key. The colour value is given as a band,
   * not a single pixel... do a measurement across the band and look at the
   * variations in that."* A printed key is one colour all the way across its
   * width at any point along it, so anything that varies across it is the scan,
   * the compression or the rendering - never the data.
   *
   * Measured: 0.0 on every clean fixture, at median, p90 and max. On the q35
   * JPEG, p90 = 33.4 - which is inside the 12..48 plateau found INDEPENDENTLY by
   * sweeping tolerances against the figures' published values. The key's own
   * measurement of itself and the ground truth agree, which is what let the
   * hand-set constant go.
   */
  noise: number;
}

/**
 * A sampled colour key. The ONLY way to obtain one is `sampleColorBar`, which
 * refuses the unusable cases.
 *
 * ⚠️ THIS ONCE CLAIMED "the type has a second entrance the moment a project file
 * carries one", and a `checkLoadedStrip` was built in `engine/heatmapRun.ts` to
 * guard that entrance. The entrance never opened: the settled design stores the
 * key's GEOMETRY and re-samples the colours from the image on every load, so a
 * project file carries no strip and the load path comes through `sampleColorBar`
 * like every other path. The v2.2 audit found the guard with no caller and no
 * test and deleted it. `checkStripSamples` stays exported because it is the rule
 * `sampleColorBar` applies and it is worth testing directly - not because
 * anything else runs it.
 */
export interface ColorBarStrip {
  /** Ordered by `t` ascending. Positions where every pixel was transparent are
   * absent rather than guessed, so the spacing is not always uniform. */
  samples: readonly ColorBarSample[];
  from: Point2D;
  to: Point2D;
  /** How many pixels across the strip were combined per sample (1 = the line). */
  thickness: number;
}

/**
 * Why a strip was refused. Codes, not sentences: the sentence belongs where it
 * is shown. Each one must reach the user naming both the REQUIREMENT and its
 * CONSEQUENCE - "the two ends must lie along the bar's length; as clicked, every
 * cell would read the same value" - because a refusal that only says "invalid"
 * sends the user to fix something that is not broken.
 */
export type ColorBarRefusal =
  /** The two ends coincide, are closer than `MIN_STRIP_LENGTH_PX`, or are not
   * finite numbers. */
  | 'not-a-line'
  /** An end lies outside the image. */
  | 'off-image'
  /** Everything along the strip was fully transparent - there is no key here. */
  | 'no-pixels'
  /**
   * The key is drawn as a handful of DISCRETE BANDS rather than a continuous
   * ramp (significance levels, cluster IDs, land cover).
   *
   * ⚑⚑ A BANDED KEY IDENTIFIES A LABEL, NOT A VALUE. Inverting a cell's colour
   * against it lands on a plateau covering a whole range, and reporting the
   * middle of that range would be a number the figure never contains - the one
   * failure mode this module exists to prevent, since in a heatmap the colour
   * IS the value and a wrong one has no other symptom. Agreed as a v2.2 scope
   * refusal when the record was settled, and it must NAME why.
   */
  | 'discrete'
  /** The strip carries one flat colour (see `MIN_RAMP_SPREAD`) - most likely
   * clicked across the bar rather than along it. */
  | 'no-ramp';

export interface ColorBarStripResult {
  strip: ColorBarStrip | null;
  reason: ColorBarRefusal | null;
}

export interface SampleColorBarOptions {
  /**
   * Pixels across the strip to combine per sample, centred on the line. 1 reads
   * exactly the line the user pointed at; a wider window trades a little
   * position precision for a lot of noise rejection on a JPEG key. Combined by
   * MEDOID (below), so a border, a tick or a printed label clipping the window
   * is outvoted rather than averaged in.
   */
  thickness?: number;
}

/**
 * A percentile of an ASCENDING list, interpolated - and it never degenerates to
 * the maximum, which is the whole reason it exists.
 *
 * ⚑⚑ THE DEFECT IT REPLACES. Both callers used
 * `list[Math.min(len - 1, Math.floor(p * len))]`, and for every window of TEN OR
 * FEWER samples `floor(0.9 * len) === len - 1` - the maximum, exactly what the
 * comment claimed it was not. Production thickness is `round(0.6 x short side)`,
 * so a key bar 17px across or narrower fell in that range, which is most
 * published figures. Measured on a 7-thick band with ONE white border pixel:
 * noise 441.7, which then became the admission tolerance for an eighth of the
 * key. It failed both ways - colours nowhere near the ramp admitted, and
 * readable cells refused because the widened chunk matched in two places.
 *
 * ⚑ INDEXED ON `n - 1`, not `n`, so `p` addresses positions rather than counts
 * and the top element is only ever reached at `p = 1`. Interpolated between the
 * two neighbouring ranks so a small window still expresses a fraction instead of
 * snapping to whichever sample happens to sit at the rounded index.
 *
 * ⚠️ The measurement that justified the old formula was taken at thickness 31 -
 * the one width where it happened to work. A statistic has to be checked at the
 * sizes it will actually see.
 */
export function percentileOfSorted(sorted: readonly number[], p: number): number {
  if (sorted.length === 0) return 0;
  if (sorted.length === 1) return sorted[0]!;
  const at = p * (sorted.length - 1);
  const lo = Math.floor(at);
  const hi = Math.ceil(at);
  const frac = at - lo;
  return sorted[lo]! + (sorted[hi]! - sorted[lo]!) * frac;
}

/**
 * How much of a sampled window is allowed to be something other than the thing
 * being measured, before it stops being contamination and becomes the reading.
 *
 * ⚑ A QUARTER, and it is a statement about the SUBJECT rather than a tuning
 * knob: a border line, a tick crossing the bar, an anti-aliased frame edge are
 * each a pixel or two of a band that is at least seven across. A window a third
 * of which disagrees with itself is not a clean band with a flaw in it - it is a
 * bad sample, and the strip must say so rather than hide it behind a percentile.
 */
export const CONTAMINATION_ALLOWANCE = 0.25;

/** Euclidean distance between two colours in RGB. */
export function colorDistance(a: RGB, b: RGB): number {
  const dr = a[0] - b[0];
  const dg = a[1] - b[1];
  const db = a[2] - b[2];
  return Math.sqrt(dr * dr + dg * dg + db * db);
}

/**
 * The most representative colour of a set: the member with the smallest total
 * distance to the others.
 *
 * ⚑ A MEDOID, NOT A MEAN OR A PER-CHANNEL MEDIAN, and the difference matters
 * here. Both of those can return a colour that is not in the set and not on the
 * ramp - averaging across a cell border invents a blend that sits BETWEEN two
 * positions on the key, which then inverts to a position the figure never
 * asserted. A medoid is always a colour that was actually printed.
 *
 * Returns null for an empty set. O(n²), and n is a strip's thickness.
 */
export function medoidColor(colors: readonly RGB[]): RGB | null {
  if (colors.length === 0) return null;
  let best = colors[0]!;
  let bestTotal = Infinity;
  for (const candidate of colors) {
    let total = 0;
    for (const other of colors) total += colorDistance(candidate, other);
    if (total < bestTotal) {
      bestTotal = total;
      best = candidate;
    }
  }
  return best;
}

/** The diagonal of the sampled colours' RGB bounding box - how much colour the
 * strip spans. Zero for a flat strip. Its only caller has already established
 * that there are at least two samples. */
function rampSpread(samples: readonly ColorBarSample[]): number {
  const lo: [number, number, number] = [255, 255, 255];
  const hi: [number, number, number] = [0, 0, 0];
  for (const s of samples) {
    for (let c = 0; c < 3; c++) {
      const v = s.rgb[c]!;
      if (v < lo[c]!) lo[c] = v;
      if (v > hi[c]!) hi[c] = v;
    }
  }
  return colorDistance(lo, hi);
}

/**
 * Whether two clicked ends can be a strip at all, judged on GEOMETRY ALONE.
 *
 * ⚑ Separate from `sampleColorBar` because it has to run where there is no
 * image to sample: the calibration walk can refuse a degenerate pair of clicks
 * the moment they are made, long before a colour is read through them. One rule,
 * two entrances - the alternative is the calibration card and the sampler each
 * carrying their own idea of what a strip is, and drifting.
 */
export function checkStripGeometry(from: Point2D, to: Point2D): ColorBarRefusal | null {
  if (
    !Number.isFinite(from.x) ||
    !Number.isFinite(from.y) ||
    !Number.isFinite(to.x) ||
    !Number.isFinite(to.y)
  ) {
    return 'not-a-line';
  }
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  if (Math.sqrt(dx * dx + dy * dy) < MIN_STRIP_LENGTH_PX) return 'not-a-line';
  return null;
}

/**
 * The check `sampleColorBar` applies to what it read, exported so the load path
 * can apply the identical one to a strip that arrives from a project file.
 * Returns null when the samples are usable.
 */
export function checkStripSamples(samples: readonly ColorBarSample[]): ColorBarRefusal | null {
  if (samples.length < 2) return 'no-pixels';
  if (rampSpread(samples) < MIN_RAMP_SPREAD) return 'no-ramp';
  if (samples.length >= MIN_SAMPLES_TO_JUDGE_BANDING && countColorLevels(samples) <= MAX_DISCRETE_LEVELS) {
    return 'discrete';
  }
  return null;
}

/** The step below which two samples count as the same colour, measured against
 * the key's OWN spread rather than an absolute RGB distance. */
function levelTolerance(samples: readonly ColorBarSample[]): number {
  return rampSpread(samples) / LEVELS_A_RAMP_MUST_RESOLVE;
}

/**
 * How many distinct colours the strip actually shows, walking it end to end and
 * counting a new level whenever the colour leaves the current one by more than
 * the noise floor.
 *
 * ⚑ MEASURED, not assumed, and the fixtures set the threshold: the four real
 * matplotlib keys shipped here come out at 108, 171, 195 and - on a q35 JPEG -
 * 239 and 260 levels. A published banded key has a handful. Two orders of
 * magnitude apart, so `MAX_DISCRETE_LEVELS` sits far from both: it does not
 * have to be tuned, only to fall in the gap.
 *
 * ⚑⚑ THE STEP IS MEASURED AGAINST THE KEY'S OWN SPREAD, and a MONOCHROME key is
 * why (David: *"Non-colour / monochrome heatmaps are going to be a problem
 * though"*). Counting against a fixed RGB distance conflates two different
 * things: a key with FEW colours, and a key with CLOSE ones. A greyscale ramp
 * over a narrow range - say 100…160 - moves a fraction of an RGB unit per
 * sample, so an absolute floor would see one long plateau and call a perfectly
 * ordinary monochrome key "banded", refusing a figure the tool can read.
 * Relative to its own spread it resolves the same ~64 levels a full-range ramp
 * does, while a six-band key still shows six however wide its colours are.
 * Low CONTRAST is not the same as few LEVELS, and only the second is a reason
 * to refuse.
 */
export function countColorLevels(samples: readonly ColorBarSample[]): number {
  const tolerance = levelTolerance(samples);
  let levels = 0;
  let current: RGB | null = null;
  for (const s of samples) {
    if (current === null || colorDistance(s.rgb, current) > tolerance) {
      levels++;
      current = s.rgb;
    }
  }
  return levels;
}

/** How finely a continuous ramp is expected to resolve its own range. A key
 * spanning any colour distance at all is a ramp if it walks that distance in
 * many small steps, and bands if it jumps it in a few. */
const LEVELS_A_RAMP_MUST_RESOLVE = 64;

/** Above this many distinct colours the key is a ramp, not a set of bands. The
 * least any real fixture shows is 108. */
const MAX_DISCRETE_LEVELS = 20;

/** Below this many samples the strip is too short to judge - a 30px key has few
 * levels because it has few pixels, not because it is banded. */
const MIN_SAMPLES_TO_JUDGE_BANDING = 60;

/**
 * Read the key: walk the line from `from` to `to` across an RGBA image, one
 * sample per pixel step, and record the colour at each position.
 *
 * `src` is a flat RGBA byte array (`ImageData.data`'s shape). Fully transparent
 * pixels are not part of the figure and are skipped; a position where the whole
 * cross-section is transparent is DROPPED rather than filled in, which is why
 * samples carry their own `t`.
 */
/**
 * The strip a user DREW, from two opposite corners of the coloured bar.
 *
 * ⚑⚑ CORNERS ARE A TARGET A PERSON CAN ACTUALLY HIT. David, after failing to
 * calibrate a key: *"it is really hard to know where to click on the key… ideally
 * corners of the strip should be clickable, ideally opposite corners."* The old
 * pair of clicks asked for two points ALONG the bar's centreline - a line nothing
 * is drawn on, so there was nothing to aim at and no way to tell a good click
 * from a bad one. A rectangle's corner is printed, unambiguous and either hit or
 * missed.
 *
 * ⚑ AND IT MEASURES THE THICKNESS, which was a hardcoded 5 px. The bar's short
 * side is right there in the gesture, so the sampling window becomes a property
 * of the figure instead of a guess - on a thin key 5 px sampled outside the ink,
 * and on a thick one it threw away most of the evidence.
 *
 * ⚑ INSET FROM THE SHORT SIDES, because a colour key is normally drawn with a
 * black frame and a corner click lands ON it. Sampling the full height would mix
 * the frame into every reading - the same reason `readHeatmap` insets a cell.
 * The LONG axis is not inset: the ramp's ends are what the ends of the bar are.
 */
export function stripFromCorners(
  a: Point2D,
  b: Point2D
): { from: Point2D; to: Point2D; thickness: number } | null {
  if (![a.x, a.y, b.x, b.y].every((v) => Number.isFinite(v))) return null;
  const x0 = Math.min(a.x, b.x);
  const x1 = Math.max(a.x, b.x);
  const y0 = Math.min(a.y, b.y);
  const y1 = Math.max(a.y, b.y);
  const w = x1 - x0;
  const h = y1 - y0;
  // The ramp runs along the LONGER side: a colour key is a long thin rectangle,
  // and which way it lies is a property of the figure, not something to declare.
  const horizontal = w >= h;
  const shortSide = horizontal ? h : w;
  const thickness = Math.max(1, Math.round(shortSide * STRIP_INSET_FRACTION));
  return horizontal
    ? { from: { x: x0, y: (y0 + y1) / 2 }, to: { x: x1, y: (y0 + y1) / 2 }, thickness }
    : { from: { x: (x0 + x1) / 2, y: y0 }, to: { x: (x0 + x1) / 2, y: y1 }, thickness };
}

/** How much of the bar's short side to sample across, leaving its drawn frame
 * outside the window. */
const STRIP_INSET_FRACTION = 0.6;

/** Pixels read across a key; of a thicker one, evenly spaced ones. */
const MOST_ACROSS = 256;

export function sampleColorBar(
  src: Uint8ClampedArray | Uint8Array,
  width: number,
  height: number,
  from: Point2D,
  to: Point2D,
  options: SampleColorBarOptions = {}
): ColorBarStripResult {
  const thickness = Math.max(1, Math.round(options.thickness ?? 1));

  const geometry = checkStripGeometry(from, to);
  if (geometry !== null) return { strip: null, reason: geometry };

  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const length = Math.sqrt(dx * dx + dy * dy);

  const inside = (p: Point2D): boolean =>
    p.x >= 0 && p.y >= 0 && p.x <= width - 1 && p.y <= height - 1;
  if (!inside(from) || !inside(to)) return { strip: null, reason: 'off-image' };

  // Unit vector across the strip, for the thickness window.
  const px = -dy / length;
  const py = dx / length;
  // Past this many pixels across, both ends are off the image wherever the strip lies.
  const widest = 2 * (width + height);
  const across = thickness > widest ? widest + (thickness % 2 === 1 ? 1 : 0) : thickness;
  const half = (across - 1) / 2;
  // The settled color is compared with every other pixel across, so a box drawn over a whole figure took minutes.
  const every = Math.max(1, Math.ceil(across / MOST_ACROSS));

  const steps = Math.round(length);
  const samples: ColorBarSample[] = [];
  const window: RGB[] = [];

  for (let i = 0; i <= steps; i++) {
    const t = i / steps;
    const cx = from.x + dx * t;
    const cy = from.y + dy * t;
    window.length = 0;
    for (let k = 0; k < across; k += every) {
      const off = k - half;
      const x = Math.round(cx + px * off);
      const y = Math.round(cy + py * off);
      if (x < 0 || y < 0 || x >= width || y >= height) continue;
      const idx = (y * width + x) * 4;
      if (src[idx + 3] === 0) continue; // transparent -> not part of the figure
      window.push([src[idx]!, src[idx + 1]!, src[idx + 2]!]);
    }
    const rgb = medoidColor(window);
    // ⚑ Free, in the loop that already gathered the window: the widest departure
    // from the colour we settled on, across the band's thickness, right here.
    if (rgb !== null) {
      // ⚑⚑ ROBUST, AND NOW ACTUALLY SO. The two clicks that set the key are made
      // by hand, so a BORDER LINE - or the anti-aliased edge of one - lands
      // inside the band often. The COLOUR survives that because a medoid ignores
      // a minority; the noise must survive it for the same reason, because this
      // number becomes the admission tolerance for an eighth of the key.
      // ⚠️ The first attempt at this claimed to be robust and was not: its index
      // collapsed onto the MAXIMUM for any window of ten or fewer samples, which
      // is the ordinary case at production thickness. See `percentileOfSorted`.
      const spread = window.map((c) => colorDistance(c, rgb)).sort((a, b) => a - b);
      const noise = percentileOfSorted(spread, 1 - CONTAMINATION_ALLOWANCE);
      samples.push({ t, rgb, noise });
    }
  }

  const reason = checkStripSamples(samples);
  if (reason !== null) return { strip: null, reason };
  return { strip: { samples, from, to, thickness }, reason: null };
}

/**
 * Where a clicked point falls along the strip, as a position in the same 0..1
 * frame the samples use. Values outside 0..1 mean the click was past an end.
 *
 * ⚑ THIS IS HOW A LABELLED TICK BECOMES A NUMBER. Position → value needs two
 * points on the key whose values the figure prints; the user clicks them, and
 * this projects each click onto the strip so the pair can be interpolated. It is
 * a projection rather than a distance because the click will never land exactly
 * on the line the strip was sampled along, and the component ACROSS the strip
 * carries no information - a tick clicked 3px above the bar is the same tick.
 *
 * Returns null for a degenerate strip, which `sampleColorBar` cannot produce.
 */
export function positionOnStrip(
  /**
   * ⚑ Only the two ENDS are read, so the parameter is widened to them. The
   * heatmap's key cursor has to project a pointer onto the same line - both to
   * CONSTRAIN the drag on screen and to report the position for the record - and
   * two projections that must agree is exactly the shape this project keeps
   * getting bitten by. One function, both jobs.
   */
  strip: ColorBarStrip | { from: Point2D; to: Point2D },
  point: Point2D
): number | null {
  const dx = strip.to.x - strip.from.x;
  const dy = strip.to.y - strip.from.y;
  const len2 = dx * dx + dy * dy;
  if (len2 === 0 || !Number.isFinite(point.x) || !Number.isFinite(point.y)) return null;
  return ((point.x - strip.from.x) * dx + (point.y - strip.from.y) * dy) / len2;
}

/**
 * The ink the key carries at a position along it - the key read FORWARDS.
 *
 * ⚑⚑ WHY THIS EXISTS, and it is a rule rather than a convenience. David,
 * 2026-08-15: *"the colour / tint ALWAYS == a number. The number is the
 * important bit (from the calibration). The colour we show is only its
 * REPRESENTATION."* So every colour this app DRAWS for a value must come from
 * here, and never from the pixel that was sampled. `invertColor` is the
 * measuring direction (ink → number); this is the drawing direction
 * (number → ink), and keeping them as one model is what lets the figure, the
 * colour key and the output matrix agree by construction instead of by
 * inspection.
 *
 * ⚑ IT ALSO REMOVES A REAL CONFLATION. A cell whose ink sat OFF the ramp used to
 * be drawn in that off-ramp colour - a colour corresponding to NO VALUE anywhere
 * on the key. Rendering `key(value)` cannot produce one; how far the ink sat off
 * the ramp stays reported, as evidence, in its own column.
 *
 * INTERPOLATED between the bracketing samples, not snapped to the nearer one:
 * snapping would quantise the drawn colour to the key's own sampling pitch, so
 * two cells a hair apart in value would be drawn identically - the confusion the
 * mirroring exists to remove.
 *
 * CLAMPED past either end, because the key has no ink beyond itself. A cell can
 * sit past an end (a clipped figure, or a value typed outside the key's span)
 * and it must still be drawn; the end's own colour is the only honest answer,
 * where an extrapolated one would show a colour the figure does not contain.
 */
export function colorAtPosition(
  strip: ColorBarStrip | { samples: readonly ColorBarSample[] },
  t: number
): RGB | null {
  const s = strip.samples;
  if (s.length === 0 || !Number.isFinite(t)) return null;
  const first = s[0]!;
  const last = s[s.length - 1]!;
  if (t <= first.t) return first.rgb;
  if (t >= last.t) return last.rgb;
  // ⚑ By POSITION, not by index. `sampleColorBar` DROPS fully transparent
  // positions rather than guessing them, so `samples` is not a uniform grid and
  // stepping through it by index would place every colour after a gap wrong.
  let hi = 1;
  while (hi < s.length - 1 && s[hi]!.t < t) hi++;
  const a = s[hi - 1]!;
  const b = s[hi]!;
  const span = b.t - a.t;
  // Two samples recorded at the same position: no interval to divide by, and
  // either one is as good an answer as the other.
  if (span <= 0) return a.rgb;
  const f = (t - a.t) / span;
  return [
    Math.round(a.rgb[0] + (b.rgb[0] - a.rgb[0]) * f),
    Math.round(a.rgb[1] + (b.rgb[1] - a.rgb[1]) * f),
    Math.round(a.rgb[2] + (b.rgb[2] - a.rgb[2]) * f),
  ];
}

/**
 * One stretch of the key that a queried colour is consistent with.
 *
 * `t` is the best position within it; `tLow..tHigh` is how far that reading
 * could move without the colour changing by more than the error we already
 * measured on this very pixel. The band is the honest error bar: it is derived
 * from the key's own ramp, not from an assumed tolerance.
 */
export interface ColorBarBand {
  t: number;
  tLow: number;
  tHigh: number;
  /** RGB distance from the queried colour to the ramp, at `t`. */
  distance: number;
}

export interface ColorBarReading extends ColorBarBand {
  /**
   * Other, disjoint stretches equally consistent with the queried colour,
   * nearest-first. Empty for a well-conditioned monotone ramp. Non-empty means
   * the position is AMBIGUOUS, not merely imprecise - the reading must not be
   * recorded as a number without the user resolving it.
   */
  rivals: readonly ColorBarBand[];
}

/**
 * Distance from `rgb` to the segment `a`→`b` in RGB space, and where along it
 * (`u`, clamped to 0..1) the closest point sits.
 *
 * ⚑ `a` and `b` are never the same colour, so there is no degenerate case to
 * guard. The only caller projects onto the segments LEAVING a plateau, and a
 * neighbour holding the plateau's colour would hold its distance too and hence
 * be part of it.
 */
function projectOntoSegment(rgb: RGB, a: RGB, b: RGB): { u: number; distance: number } {
  const vx = b[0] - a[0];
  const vy = b[1] - a[1];
  const vz = b[2] - a[2];
  const len2 = vx * vx + vy * vy + vz * vz;
  const wx = rgb[0] - a[0];
  const wy = rgb[1] - a[1];
  const wz = rgb[2] - a[2];
  const u = Math.min(1, Math.max(0, (wx * vx + wy * vy + wz * vz) / len2));
  const closest: RGB = [a[0] + vx * u, a[1] + vy * u, a[2] + vz * u];
  return { u, distance: colorDistance(rgb, closest) };
}

/**
 * Invert a colour against a sampled key: where on the bar is this colour, how
 * far off the ramp is it, how precisely is it placed, and is that placement
 * unique?
 *
 * Returns null only for a strip with fewer than two samples, which
 * `sampleColorBar` cannot produce - it is the guard for the strip's other
 * entrance.
 */
export function invertColor(strip: ColorBarStrip, rgb: RGB): ColorBarReading | null {
  const samples = strip.samples;
  const n = samples.length;
  if (n < 2) return null;

  const d = new Float64Array(n);
  let best = 0;
  for (let i = 0; i < n; i++) {
    d[i] = colorDistance(rgb, samples[i]!.rgb);
    if (d[i]! < d[best]!) best = i;
  }

  // ⚑⚑ A COLOUR OCCUPIES A STRETCH OF THE KEY, NOT A POINT, AND THE READING IS
  // ITS MIDDLE. A colormap is a lookup table - matplotlib's are 256 entries -
  // so a key drawn 550px long repeats every colour over about two pixels, and a
  // large figure or a coarse map makes those plateaus much wider. Taking the
  // FIRST tied position (what `argmin` does, and what this did first) biases
  // every single reading to the LOW end of its plateau. Measured on the jet
  // fixture: a systematic 0.6-0.8 °C under-read on a 160 °C range, in the same
  // direction for every cell, from a colour that matched the key EXACTLY. A
  // constant signed bias is the worst kind - averaging cells does not remove it.
  const plateau = tiedRun(d, best);
  let t = (samples[plateau.lo]!.t + samples[plateau.hi]!.t) / 2;
  let distance = d[best]!;

  // Refine BETWEEN samples: the true position generally falls between two pixels
  // of the key. Only the segments leaving the plateau can improve on it - inside
  // the plateau every colour is identical, so there is nothing to interpolate.
  for (const j of [plateau.lo - 1, plateau.hi]) {
    if (j < 0 || j + 1 >= n) continue;
    const lo = samples[j]!;
    const hi = samples[j + 1]!;
    const p = projectOntoSegment(rgb, lo.rgb, hi.rgb);
    if (p.distance < distance) {
      distance = p.distance;
      t = lo.t + (hi.t - lo.t) * p.u;
    }
  }

  // Which OTHER positions is this colour equally consistent with?
  //
  // ⚑ THE MISMATCH HAS TO BE SPLIT INTO TWO COMPONENTS, and only one of them is
  // uncertainty about POSITION. `distance` is the part that points OFF the ramp
  // - contamination, JPEG, a border blended in - and it is common to every
  // position; no amount of sliding along the key removes it. What separates one
  // position from another is the remaining component ALONG the ramp, which by
  // Pythagoras is `sqrt(d² − distance²)`. A position is not excluded when that
  // along-ramp part is no larger than the error we already measured on this very
  // pixel (floored, so an exact match does not claim zero uncertainty).
  //
  // ⚑ Testing `d[i] <= distance` instead - the obvious first form of this, and
  // the one written here first - is DEGENERATE: `distance` is by construction
  // the minimum over the whole key, so nothing but the winner can ever satisfy
  // it and every band collapses to a point. That is the dangerous direction. A
  // contaminated cell would have reported the tightest confidence of all.
  // ⚑⚑ AND THE KEY'S OWN STEP IS A FLOOR TOO. The lookup table that makes a
  // plateau also sets a hard limit on precision: two values inside one entry are
  // printed identically, so no inversion can separate them. Worse, the key and
  // the cells are TWO renderings of that table and their bin boundaries need not
  // line up - measured on the jet fixture, a cell whose colour matched the key
  // exactly still sat up to a full entry away from where the key put it. A band
  // narrower than one step of the key would therefore exclude the right answer
  // while reporting distance 0, which is the confidently-wrong reading this
  // module exists to prevent. This is measured off the key, not assumed: it is
  // the colour distance from the plateau to the next DIFFERENT colour on it.
  const step = localStep(samples, plateau);
  const alongTolerance = Math.max(distance, COLOR_NOISE_FLOOR, step);
  const tolerance = Math.sqrt(distance * distance + alongTolerance * alongTolerance);

  const bands: { band: ColorBarBand; i0: number; i1: number }[] = [];
  let runStart = -1;
  for (let i = 0; i <= n; i++) {
    const within = i < n && d[i]! <= tolerance;
    if (within && runStart < 0) runStart = i;
    if (!within && runStart >= 0) {
      bands.push({ band: bandFromRun(samples, d, runStart, i - 1, tolerance), i0: runStart, i1: i - 1 });
      runStart = -1;
    }
  }

  // ⚑ The winner is the band holding the NEAREST SAMPLE, not the band whose
  // span happens to contain the refined `t`. Those differ where two bands abut
  // after interpolation, and picking by span would silently swap a reading for
  // its rival.
  const winnerIndex = bands.findIndex((b) => best >= b.i0 && best <= b.i1);
  // The refined position can beat every sampled one (the colour sits between two
  // pixels of the key on a steep ramp), leaving no sample under tolerance. The
  // reading is then a point, not a band - reported as such rather than widened
  // to something we did not measure.
  if (winnerIndex < 0) return { t, tLow: t, tHigh: t, distance, rivals: [] };

  const winner = bands[winnerIndex]!.band;
  const rivals = bands
    .filter((_, i) => i !== winnerIndex)
    .map((b) => b.band)
    .sort((a, b) => a.distance - b.distance);
  return { t, tLow: winner.tLow, tHigh: winner.tHigh, distance, rivals };
}

/**
 * WHERE ON THE KEY THIS COLOUR IS. A LOOKUP, NOT AN ESTIMATE.
 *
 * ⚑⚑ THE COLOUR AXIS IS AN AXIS LIKE ANY OTHER. David, 2026-08-20: *"Heatmaps
 * are JUST LIKE EVERY OTHER TYPE OF GRAPH. They only happen to have a third
 * dimension, that is visualised and measured in COLOUR SPACE, that we calibrate
 * just like any other axis."* An X axis does not report how far off it you were,
 * does not return a confidence band, and does not offer rival positions. Neither
 * does this one. The only thing that differs is the lookup itself: on X the
 * position is a projection onto a line, and here the range is a curve through
 * three dimensions, so finding the position is a search.
 *
 * ⚑ A FIGURE IS DRAWN FROM A COLORMAP - a lookup table of N discrete entries -
 * and the key beside it is that same table, printed. Measured on this repo's
 * fixtures before this was written: **every cell colour of both clean figures is
 * EXACTLY present in its own key**, 40 of 40, and each key holds ~254 distinct
 * colours, which is the 256-entry table showing through. There is nothing to
 * estimate. On the q35 JPEG only 2 of 20 match, and the key itself carries 490
 * distinct colours where a colormap has 256 - the scan smeared both.
 *
 * ⚑ THE TOLERANCE IS SET, NOT DERIVED, and it is the same test every other type
 * uses to decide "is this pixel this colour" (`colorFilter.ts`: `dr² + dg² +
 * db² <= tolerance²`). David: *"With some specific and set degree of tolerance.
 * Else everything real breaks down, because of fuzziness."*
 *
 * ⚑⚑ TOLERANCE DECIDES IN OR OUT; THE PLATEAU DECIDES WHERE. A key drawn 550px
 * long repeats each colormap entry over about two pixels, so a matched colour
 * occupies a RUN. Its reading is the run's middle: taking the first tied
 * position was measured on the jet fixture as a systematic 0.6-0.8 degree
 * under-read across a 160 degree range, in the same direction for every cell,
 * from colours that matched the key exactly. A constant signed bias is the worst
 * kind, because averaging cells does not remove it. Widening the tolerance never
 * moves the reading - it only admits or rejects.
 *
 * Null means NOT MEASURABLE, and it is the honest answer in both its cases:
 *   · nothing on the range is within tolerance - the colour is not on this key;
 *   · the range holds it in more than one separate place - so there is no single
 *     position. A published colormap is injective, so this cannot arise from a
 *     clean read; it means the scan, the compression or the sampling has
 *     degraded the colour until it no longer identifies one value.
 */
export function lookupColor(strip: ColorBarStrip, rgb: RGB, sampleNoise = 0): number | null {
  const s = strip.samples;
  if (s.length < 2) return null;

  // ⚑⚑ BOTH SIDES OF THE COMPARISON ARE NOISY, AND BOTH ARE MEASURED. The key
  // measures how much it varies across its own band; `sampleNoise` is the same
  // measurement taken on the thing being looked up - the cell's own spread. The
  // same scan degraded them INDEPENDENTLY, so admitting on the key's noise alone
  // under-admits: measured on the q35 JPEG, cells the published values say are
  // readable failed to look up.
  //
  // ⚠️⚠️ BUT THE SAMPLE'S HALF IS BOUNDED BY THE KEY'S, and without that bound it
  // ran exactly backwards: the more contaminated a cell, the WIDER its own
  // admission test became. A grey "n/a" cell with a cross through it, a stippled
  // significance cell, a cell carrying a printed label - each has a large spread,
  // and the tolerance grew until some colour on the ramp fell inside it and a
  // confident number came out for a cell that carries no value. Measured: pure
  // red, ~205 from a grey ramp, admitted at `sampleNoise` 400.
  //
  // ⚑ THE BOUND IS MEASURED, NOT CHOSEN. The same scan degraded both sides, so
  // what the KEY varies by is what a legitimately-perturbed colour can be off
  // by. A sample varying far more than the key does is not noisy - it is
  // carrying something that is not the colour, which is the fact `uniformity`
  // exists to report. Contamination is evidence, never allowance.
  //
  // ⚠️ AND IT IS THE ONLY REFUSAL LEFT: `d[best] > tol[best]` is the whole
  // off-key test now that the estimator's `distance` evidence is gone, so the
  // one thing that widened it silently disarmed everything.
  const key = keyTolerance(s);
  const tol = new Float64Array(s.length);
  for (let i = 0; i < s.length; i++) tol[i] = key[i]! + Math.min(sampleNoise, key[i]!);

  const d = new Float64Array(s.length);
  let best = 0;
  for (let i = 0; i < s.length; i++) {
    d[i] = colorDistance(rgb, s[i]!.rgb);
    if (d[i]! < d[best]!) best = i;
  }
  // Not on the range at all.
  if (d[best]! > tol[best]!) return null;

  // More than one separate stretch of the range holds it: no single position.
  let runs = 0;
  for (let i = 0; i < s.length; i++) {
    const within = d[i]! <= tol[i]!;
    const prev = i > 0 && d[i - 1]! <= tol[i - 1]!;
    if (within && !prev) runs++;
  }
  if (runs !== 1) return null;

  // The colormap entry's own plateau, read at its middle.
  const plateau = tiedRun(d, best);
  return (s[plateau.lo]!.t + s[plateau.hi]!.t) / 2;
}

/**
 * How far a colour may sit from THIS key and still be a colour on it, measured
 * from the key itself, per stretch of it.
 *
 * ⚑⚑ NO CONSTANT TO PICK. A printed key is one colour all the way across its
 * width at any point along its length, so whatever varies ACROSS it is the scan,
 * the compression or the rendering - never the data. `sampleColorBar` measures
 * that at every position while it is already gathering the window; this turns it
 * into the admission test.
 *
 * ⚑ CHUNKED, because the noise is not the same everywhere. Measured on the q35
 * JPEG fixture, p90 per eighth of the key: 38 33 32 33 36 32 27 31 - a 27..38
 * swing around a global 33. A single figure is wrong at both ends of a key whose
 * compression tracks local contrast. Clean keys are flat 0 throughout.
 *
 * ⚑ p90 RATHER THAN THE MAXIMUM, so one stray pixel - a tick mark crossing the
 * bar, a border caught by a generous thickness - cannot open the tolerance up for
 * the whole chunk.
 *
 * ⚑ `COLOR_NOISE_FLOOR` IS THE FLOOR, and it is the one this file already
 * defines for exactly this: the smallest colour difference worth treating as
 * real off an 8-bit image. On a clean key the measured noise is 0, and matching
 * would otherwise be bit-exact - which these fixtures survive (40 of 40 cells
 * match exactly) but a figure whose cells and key were rendered in separate
 * passes would not.
 */
function keyTolerance(samples: readonly ColorBarSample[]): Float64Array {
  const CHUNKS = 8;
  const out = new Float64Array(samples.length);
  for (let c = 0; c < CHUNKS; c++) {
    const lo = Math.floor((c * samples.length) / CHUNKS);
    const hi = Math.floor(((c + 1) * samples.length) / CHUNKS);
    if (hi <= lo) continue;
    const noises = samples.slice(lo, hi).map((x) => x.noise).sort((a, b) => a - b);
    const p90 = noises[Math.min(noises.length - 1, Math.floor(0.9 * noises.length))]!;
    const tol = Math.max(p90, COLOR_NOISE_FLOOR);
    for (let i = lo; i < hi; i++) out[i] = tol;
  }
  return out;
}

/**
 * The contiguous stretch around `index` whose samples are all EXACTLY as good a
 * match as `index` itself - the colormap's lookup-table plateau.
 *
 * Exact equality is the right test and not a floating-point hazard: two samples
 * that hold the same RGB triple produce the same distance from the same query
 * by the same arithmetic. Colours that merely differ by a count are not ties and
 * must not be swallowed - they are what the band is for.
 */
function tiedRun(d: Float64Array, firstIndex: number): { lo: number; hi: number } {
  // ⚑ FORWARD ONLY, and that is a contract rather than an oversight. Both
  // callers find their minimum with a strict `<`, so `firstIndex` is the FIRST
  // position attaining it and nothing before it can tie. A backward walk was
  // written here at first and could never take a single step.
  const target = d[firstIndex]!;
  let hi = firstIndex;
  while (hi < d.length - 1 && d[hi + 1] === target) hi++;
  return { lo: firstIndex, hi };
}

/**
 * How big one step of the key is here: the colour distance from a plateau to the
 * nearest DIFFERENT colour beside it. The key's own resolution, in the key's own
 * units, measured at the position being read rather than assumed for the whole
 * ramp - a colormap's step varies enormously along its length.
 *
 * Zero when the strip carries no other colour at all, which `checkStripSamples`
 * has already refused.
 */
function localStep(
  samples: readonly ColorBarSample[],
  plateau: { lo: number; hi: number }
): number {
  const here = samples[plateau.lo]!.rgb;
  let step = Infinity;
  if (plateau.lo > 0) step = Math.min(step, colorDistance(here, samples[plateau.lo - 1]!.rgb));
  if (plateau.hi < samples.length - 1)
    step = Math.min(step, colorDistance(here, samples[plateau.hi + 1]!.rgb));
  return Number.isFinite(step) ? step : 0;
}

/**
 * Turn a contiguous run of under-tolerance samples into a band, with its edges
 * interpolated to where the distance actually crosses the tolerance. A run that
 * reaches the end of the strip stops there: the key does not continue, so
 * neither does the band.
 */
function bandFromRun(
  samples: readonly ColorBarSample[],
  d: Float64Array,
  i0: number,
  i1: number,
  tolerance: number
): ColorBarBand {
  let bestIndex = i0;
  for (let i = i0; i <= i1; i++) if (d[i]! < d[bestIndex]!) bestIndex = i;
  // The same plateau rule as the main reading: a rival's position is the middle
  // of the colours that tie, not the first of them.
  const tied = tiedRun(d, bestIndex);

  const edge = (inner: number, outer: number): number => {
    const dInner = d[inner]!;
    const dOuter = d[outer]!;
    // `dOuter > tolerance >= dInner` by construction - the run is maximal, so
    // the sample just outside it is strictly above the tolerance the run was cut
    // at. The difference is therefore never zero and needs no guard.
    const f = (tolerance - dInner) / (dOuter - dInner);
    return samples[inner]!.t + (samples[outer]!.t - samples[inner]!.t) * f;
  };

  return {
    // `tied` cannot reach outside `i0..i1`: everything beyond the run is
    // strictly above the tolerance, hence strictly above `d[bestIndex]`, hence
    // not tied with it. No clamp is needed.
    t: (samples[tied.lo]!.t + samples[tied.hi]!.t) / 2,
    tLow: i0 > 0 ? edge(i0, i0 - 1) : samples[i0]!.t,
    tHigh: i1 < samples.length - 1 ? edge(i1, i1 + 1) : samples[i1]!.t,
    distance: d[bestIndex]!,
  };
}
