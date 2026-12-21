// Classifies one calibration value as typed by a user or read from a project
// file: a date (epoch milliseconds plus the format it was written in), a
// bracketed list (numbers, or date strings), or a single number. A number
// must be the whole text or nothing; partial readings such as 12 from `12abc`
// are refused, and nothing is evaluated as arithmetic.
// Written from docs/cleanroom/spec/core/inputParser.md (clean-room rewrite, 2026-12-21)

import { parse as parseDate, getFormatString } from './dateConversion.js';

/** The value as a finite number when it converts in full, else null. */
function wholeNumber(value: unknown): number | null {
  // An empty or blank string must not become 0.
  if (typeof value === 'string' && value.trim() === '') return null;
  let n: number;
  try {
    n = Number(value);
  } catch {
    return null; // a symbol, or an object whose conversion throws
  }
  return Number.isFinite(n) ? n : null;
}

export class InputParser {
  isValid = false;
  isDate = false;
  formatting: string | null = null;
  isArray = false;

  /**
   * Reads one value. The four flags are cleared first on every call, so they
   * always describe the latest input only (instances are reused per axis).
   */
  parse(input: unknown): number | number[] | string[] | null {
    this.isValid = false;
    this.isDate = false;
    this.formatting = null;
    this.isArray = false;

    if (input === null || input === undefined) return null;
    const value = typeof input === 'string' ? input.trim() : input;
    if (typeof value === 'string' && value.includes('^')) return null;

    // Dates first: `10/2` is a date, never a division.
    const date = parseDate(value);
    if (date !== null) {
      this.isValid = true;
      this.isDate = true;
      this.formatting = getFormatString(String(value));
      return date;
    }

    if (typeof value === 'string' && value.includes('[') && value.includes(']')) {
      const list = this.readList(value);
      if (list !== null) return list;
    }

    const n = wholeNumber(value);
    if (n === null) return null;
    this.isValid = true;
    return n;
  }

  private readList(text: string): number[] | string[] | null {
    const body = text.replace('[', '').replace(']', '');
    const pieces = body.split(',');
    // A separator in first position does not make a date list.
    const rest = text.slice(1);
    if (rest.includes('/') || rest.includes(':')) {
      const dates = pieces.map((p) => p.trim());
      this.isValid = true;
      this.isArray = true;
      this.isDate = true;
      this.formatting = getFormatString(dates[0]!);
      return dates;
    }
    // A malformed piece is dropped rather than read by prefix.
    const numbers = pieces.map(wholeNumber).filter((n): n is number => n !== null);
    if (numbers.length === 0) return null;
    this.isValid = true;
    this.isArray = true;
    return numbers;
  }
}
