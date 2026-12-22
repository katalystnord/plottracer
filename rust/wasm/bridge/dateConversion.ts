/**
 * core/dateConversion.ts with its work done by plottracer-core (model::date_conversion). Same exports; the
 * rustSwap plugin puts this file in the module's place. The host's clock, time zone and month names are handed to
 * the Rust, which the TypeScript reads from its host itself.
 */
import { hostZone } from './marshal';
import * as w from './wasm';

export function parse(input: unknown): number | null {
  if (input === null || input === undefined) return null;
  const r = w.parseDate(String(input), Date.now(), hostZone);
  return r.length === 1 ? r[0]! : null;
}

export function getFormatString(dateString: string): string {
  return w.getFormatString(dateString);
}

let monthNames: [string[], string[]] | null = null;

/** The locale's month names, read the way the TypeScript reads them (once: the locale is the process's). */
function names(): [string[], string[]] {
  const of = (style: 'long' | 'short') =>
    Array.from({ length: 12 }, (_, m) => new Date(Date.UTC(2000, m, 15)).toLocaleString(undefined, { month: style, timeZone: 'UTC' }));
  return (monthNames ??= [of('long'), of('short')]);
}

export function formatDateNumber(dateNumber: number, formatString: string): string {
  const [long, short] = names();
  return w.formatDateNumber(dateNumber, formatString, long, short);
}
