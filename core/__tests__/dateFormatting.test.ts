import { describe, expect, it } from 'vitest';
import { parse, formatDateNumber, getFormatString } from '../dateConversion.js';

/**
 * Tests date formatting (`formatDateNumber`) and format inference (`getFormatString`), token by token.
 *
 * `dateConversion.test.ts` exercises `parse()`; this file covers the other two
 * functions, which are token substitution over yyyy/mm/mmm/mmmm/dd/hh/ii/ss/frac
 * plus a rounding step, so many branches that need assertions of their own.
 */

describe('getFormatString - inferring a format from what the user typed', () => {
  // The rule is positional, not semantic: it counts separator-delimited parts
  // and switches on whether a '/' is present at all. That makes the boundary
  // between "date-ish" and "time-ish" input the interesting thing to pin.
  it('grows the format one field at a time as more parts are typed', () => {
    expect(getFormatString('1998/07')).toBe('yyyy/mm');
    expect(getFormatString('1998/07/19')).toBe('yyyy/mm/dd');
    expect(getFormatString('1998/07/19 08')).toBe('yyyy/mm/dd hh');
    expect(getFormatString('1998/07/19 08:23')).toBe('yyyy/mm/dd hh:ii');
    expect(getFormatString('1998/07/19 08:23:47')).toBe('yyyy/mm/dd hh:ii:ss');
  });

  it('ignores a fractional second: seconds are the finest field it names', () => {
    // The extra ".36" does not become a sixth part; the format stops at ss.
    expect(getFormatString('1998/07/19 08:23:47.36')).toBe('yyyy/mm/dd hh:ii:ss');
  });
});

describe('formatDateNumber - every token, against one known instant', () => {
  // 1998/07/19 08:23:47.36 UTC. One parse, many renderings: if the serial were
  // wrong every assertion would move together, so these pin the FORMATTING.
  // Chosen before noon, under half past the hour and over half a minute, so
  // that rounding to the day or the hour leaves the date and hour alone while
  // rounding to the minute visibly carries.
  const val = parse('1998/07/19 8:23:47.36')!;

  it('renders the date fields, zero-padded', () => {
    expect(val).not.toBeNull();
    expect(formatDateNumber(val, 'yyyy')).toBe('1998');
    expect(formatDateNumber(val, 'yyyy/mm')).toBe('1998/07');
    expect(formatDateNumber(val, 'yyyy/mm/dd')).toBe('1998/07/19');
    expect(formatDateNumber(val, 'yyyy/mm/dd hh')).toBe('1998/07/19 08');
  });

  it('ROUNDS to the finest field the format asks for, rather than truncating', () => {
    // ⚑ The non-obvious one: asking for minutes on 08:23:47.36 yields 08:24,
    // not 08:23, because the instant is rounded to the finest time token
    // present before rendering. A mutant that truncates instead of rounding
    // survives every other assertion in this file.
    expect(formatDateNumber(val, 'yyyy/mm/dd hh:ii')).toBe('1998/07/19 08:24');
    expect(formatDateNumber(val, 'yyyy/mm/dd hh:ii:ss')).toBe('1998/07/19 08:23:47');
  });

  it('substitutes tokens wherever they appear, in any order', () => {
    // Guards against an implementation that assumes a canonical field order.
    expect(formatDateNumber(val, 'dd hh ss yyyy ii mm')).toBe('19 08 47 1998 23 07');
  });

  it('names the month for mmm and mmmm, and keeps the numeric mm distinct', () => {
    expect(formatDateNumber(val, 'dd mmm yyyy, hh:ii:ss')).toBe('19 Jul 1998, 08:23:47');
    expect(formatDateNumber(val, 'mmmm dd yyyy (mm)')).toBe('July 19 1998 (07)');
  });

  it('renders the fractional second to milliseconds', () => {
    expect(formatDateNumber(val, 'hh:ii:ss.frac')).toBe('08:23:47.360');
  });
});

describe('formatDateNumber - partial dates', () => {
  it('formats a day-precision date at every coarser precision', () => {
    const val = parse('2011/6/9')!;
    expect(formatDateNumber(val, 'yyyy')).toBe('2011');
    expect(formatDateNumber(val, 'yyyy/mm')).toBe('2011/06');
    expect(formatDateNumber(val, 'yyyy/mm/dd')).toBe('2011/06/09');
  });

  it('accepts a year/month with no day', () => {
    const val = parse('2009/11')!;
    expect(formatDateNumber(val, 'yyyy/mm')).toBe('2009/11');
    expect(formatDateNumber(val, 'yyyy/mm/dd')).toBe('2009/11/01');
  });

  it('formats an hour on its own, dropping the date fields', () => {
    // 15:09 rounds to the hour as 15.
    const val = parse('2015/03/14 15:09:26.5')!;
    expect(formatDateNumber(val, 'yyyy/mm/dd hh')).toBe('2015/03/14 15');
    expect(formatDateNumber(val, 'hh')).toBe('15');
  });
});
