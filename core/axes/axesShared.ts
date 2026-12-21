// Small helpers the clean-room axes classes have in common: reading a typed
// calibration value, coercing a pixel argument, and copying metadata so a
// caller can never reach into an axes object's stored copy.
// Written from docs/cleanroom/spec/core/axes/types.md (clean-room rewrite, 2026-12-21)

import { InputParser } from '../inputParser.js';
import type { AxesMetadata } from './types.js';

/** A typed value that parsed as one number (a date counts, as epoch ms). */
export interface ParsedValue {
  value: number;
  isDate: boolean;
  format: string | null;
}

/**
 * Parses a calibration value the way every axes type wants it: a single,
 * valid number or date. Lists and anything InputParser refuses give null.
 */
export function parseSingleValue(input: unknown): ParsedValue | null {
  const parser = new InputParser();
  const result = parser.parse(input);
  if (!parser.isValid || parser.isArray || typeof result !== 'number') return null;
  return { value: result, isDate: parser.isDate, format: parser.isDate ? parser.formatting : null };
}

/** As parseSingleValue, but a date is refused too. */
export function parsePlainNumber(input: unknown): number | null {
  const parsed = parseSingleValue(input);
  return parsed && !parsed.isDate ? parsed.value : null;
}

/**
 * Pixel arguments may arrive as strings from older callers; reading them
 * through parseFloat of their text means '300px' is 300, as it always was.
 */
export function toPixel(v: unknown): number {
  return parseFloat(String(v));
}

/** A JSON round trip: the stored copy shares nothing with the argument. */
export function copyMetadata(obj: AxesMetadata | null | undefined): AxesMetadata {
  if (obj === null || obj === undefined) return {};
  const copy: unknown = JSON.parse(JSON.stringify(obj));
  return copy !== null && typeof copy === 'object' ? (copy as AxesMetadata) : {};
}
