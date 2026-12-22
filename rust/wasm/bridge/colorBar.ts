/**
 * algorithms/colorBar.ts with its work done by plottracer-core (algorithms::color_bar). Same exports and types;
 * the rustSwap plugin puts this file in the module's place.
 */
import type {
  ColorBarBand,
  ColorBarReading,
  ColorBarRefusal,
  ColorBarSample,
  ColorBarStrip,
  ColorBarStripResult,
  Point2D,
  SampleColorBarOptions,
} from '../../../algorithms/colorBar';
import type { RGB } from '../../../algorithms/colorFilter';
import { bytesOf } from './marshal';
import * as w from './wasm';

export type {
  ColorBarBand,
  ColorBarReading,
  ColorBarRefusal,
  ColorBarSample,
  ColorBarStrip,
  ColorBarStripResult,
  Point2D,
  SampleColorBarOptions,
} from '../../../algorithms/colorBar';
export { COLOR_NOISE_FLOOR, CONTAMINATION_ALLOWANCE, MIN_RAMP_SPREAD, MIN_STRIP_LENGTH_PX } from '../../../algorithms/colorBar';

/** A key's samples, five numbers each: `[t, r, g, b, noise]`. */
export function samplesIn(samples: readonly ColorBarSample[]): Float64Array {
  const out = new Float64Array(samples.length * 5);
  samples.forEach((s, i) => out.set([s.t, s.rgb[0], s.rgb[1], s.rgb[2], s.noise], i * 5));
  return out;
}

function samplesOut(flat: ArrayLike<number>): ColorBarSample[] {
  const out: ColorBarSample[] = [];
  for (let o = 0; o < flat.length; o += 5) out.push({ t: flat[o]!, rgb: [flat[o + 1]!, flat[o + 2]!, flat[o + 3]!], noise: flat[o + 4]! });
  return out;
}

const rgbIn = (c: RGB): Float64Array => new Float64Array([c[0], c[1], c[2]]);
const optOut = (r: ArrayLike<number>): number | null => (r.length === 1 ? r[0]! : null);

export function percentileOfSorted(sorted: readonly number[], p: number): number {
  return w.percentileOfSorted(Float64Array.from(sorted), p);
}

export function colorDistance(a: RGB, b: RGB): number {
  return w.colorDistance(rgbIn(a), rgbIn(b));
}

export function medoidColor(colors: readonly RGB[]): RGB | null {
  const flat = new Float64Array(colors.length * 3);
  colors.forEach((c, i) => flat.set(c, i * 3));
  const i = w.medoidColor(flat);
  return i < 0 ? null : colors[i]!;
}

export function checkStripGeometry(from: Point2D, to: Point2D): ColorBarRefusal | null {
  return (w.checkStripGeometry(from.x, from.y, to.x, to.y) as ColorBarRefusal | undefined) ?? null;
}

export function checkStripSamples(samples: readonly ColorBarSample[]): ColorBarRefusal | null {
  return (w.checkStripSamples(samplesIn(samples)) as ColorBarRefusal | undefined) ?? null;
}

export function countColorLevels(samples: readonly ColorBarSample[]): number {
  return w.countColorLevels(samplesIn(samples));
}

export function stripFromCorners(a: Point2D, b: Point2D): { from: Point2D; to: Point2D; thickness: number } | null {
  const r = w.stripFromCorners(a.x, a.y, b.x, b.y);
  return r.length === 5 ? { from: { x: r[0]!, y: r[1]! }, to: { x: r[2]!, y: r[3]! }, thickness: r[4]! } : null;
}

export function sampleColorBar(
  src: Uint8ClampedArray | Uint8Array,
  width: number,
  height: number,
  from: Point2D,
  to: Point2D,
  options: SampleColorBarOptions = {},
): ColorBarStripResult {
  const r = w.sampleColorBar(bytesOf(src), width, height, from.x, from.y, to.x, to.y, options.thickness ?? NaN);
  const reason = r.reason as ColorBarRefusal | undefined;
  const out: ColorBarStripResult = reason
    ? { strip: null, reason }
    : { strip: { samples: samplesOut(r.samples), from, to, thickness: r.thickness }, reason: null };
  r.free();
  return out;
}

export function positionOnStrip(strip: ColorBarStrip | { from: Point2D; to: Point2D }, point: Point2D): number | null {
  return optOut(w.positionOnStrip(strip.from.x, strip.from.y, strip.to.x, strip.to.y, point.x, point.y));
}

export function colorAtPosition(strip: ColorBarStrip | { samples: readonly ColorBarSample[] }, t: number): RGB | null {
  const r = w.colorAtPosition(samplesIn(strip.samples), t);
  return r.length === 3 ? [r[0]!, r[1]!, r[2]!] : null;
}

const bandOut = (r: ArrayLike<number>, o: number): ColorBarBand => ({ t: r[o]!, tLow: r[o + 1]!, tHigh: r[o + 2]!, distance: r[o + 3]! });

export function invertColor(strip: ColorBarStrip, rgb: RGB): ColorBarReading | null {
  const r = w.invertColor(samplesIn(strip.samples), rgbIn(rgb));
  if (r.length === 0) return null;
  const rivals: ColorBarBand[] = [];
  for (let o = 4; o < r.length; o += 4) rivals.push(bandOut(r, o));
  return { ...bandOut(r, 0), rivals };
}

export function lookupColor(strip: ColorBarStrip, rgb: RGB, sampleNoise = 0): number | null {
  return optOut(w.lookupColor(samplesIn(strip.samples), rgbIn(rgb), sampleNoise));
}
