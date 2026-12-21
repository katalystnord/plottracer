// Date and time text typed as an axis calibration value (`2024/01/01`,
// `12:30`, ...) to epoch milliseconds and back, in a small token format
// (`yyyy/mm/dd hh:ii:ss` and relatives), plus inference of the format a typed
// string was written in. Calendar arithmetic is UTC, proleptic Gregorian,
// with astronomical year numbering (year 0 exists, two-digit years are literal).
// Written from docs/cleanroom/spec/core/dateConversion.md (clean-room rewrite, 2026-12-21)

/** Every single `/`, space or `:` splits; adjacent separators leave an empty field. */
function splitFields(text: string): string[] {
  return text.split(/[/ :]/);
}

/** Longest leading base-10 integer (optional whitespace and sign), or null. */
function leadingInt(field: string): number | null {
  const m = /^\s*([+-]?\d+)/.exec(field);
  return m ? Number(m[1]) : null;
}

/** Longest leading decimal number, or null when none can be read. */
function leadingDecimal(field: string): number | null {
  const v = Number.parseFloat(field);
  return Number.isNaN(v) ? null : v;
}

function daysInMonth(year: number, month: number): number {
  if (month === 2) {
    const leap = (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0;
    return leap ? 29 : 28;
  }
  return [4, 6, 9, 11].includes(month) ? 30 : 31;
}

/**
 * Milliseconds carried by a seconds field. Only text with a `.` and a positive
 * fractional part contributes, read from the digits after the first `.`.
 * Testing the fractional part against zero (rather than a 0.001 threshold)
 * keeps a `.001` fraction for every whole second.
 */
function millisOf(field: string, seconds: number): number {
  const dot = field.indexOf('.');
  if (dot === -1 || !(seconds - Math.trunc(seconds) > 0)) return 0;
  const rest = field.slice(dot + 1).split('.')[0]!;
  const frac = Number.parseFloat('.' + rest);
  return Number.isNaN(frac) ? 0 : Math.trunc(frac * 1000);
}

/** Epoch milliseconds for a UTC calendar instant, or null when out of range. */
function utcInstant(y: number, mo: number, d: number, h: number, mi: number, s: number, ms: number): number | null {
  // setUTCFullYear avoids Date.UTC's mapping of years 0..99 onto the 1900s.
  const date = new Date(0);
  date.setUTCFullYear(y, mo - 1, d);
  date.setUTCHours(h, mi, s, ms);
  const t = date.getTime();
  return Number.isNaN(t) ? null : t;
}

/** Epoch milliseconds (UTC) for a typed date or time, or null. Never throws. */
export function parse(input: unknown): number | null {
  if (input === null || input === undefined) return null;
  const text = String(input);
  const isDateForm = text.includes('/');
  // A bare number is never a date: a separator is required.
  if (!isDateForm && !text.includes(':')) return null;

  const fields = splitFields(text);
  if (fields.length > 6) return null;

  let year: number;
  let month: number;
  let day: number;
  let timeFields: string[];
  if (isDateForm) {
    const y = leadingInt(fields[0]!);
    const mo = leadingInt(fields[1]!);
    const d = fields.length > 2 ? leadingInt(fields[2]!) : 1;
    if (y === null || mo === null || d === null) return null;
    year = y;
    month = mo;
    day = d;
    timeFields = fields.slice(3);
  } else {
    // A bare time is placed on today's local calendar date (inherited model).
    const now = new Date();
    year = now.getFullYear();
    month = now.getMonth() + 1;
    day = now.getDate();
    timeFields = fields.slice(0, 3);
  }

  const hour = timeFields.length > 0 ? leadingInt(timeFields[0]!) : 0;
  const minute = timeFields.length > 1 ? leadingInt(timeFields[1]!) : 0;
  if (hour === null || minute === null) return null;
  let second = 0;
  let millis = 0;
  if (timeFields.length > 2) {
    const raw = leadingDecimal(timeFields[2]!);
    if (raw === null) return null;
    second = Math.trunc(raw);
    millis = millisOf(timeFields[2]!, raw);
  }

  if (month < 1 || month > 12) return null;
  if (day < 1 || day > daysInMonth(year, month)) return null;
  if (hour < 0 || hour > 23 || minute < 0 || minute > 59) return null;
  if (!(second >= 0 && second <= 59)) return null;

  return utcInstant(year, month, day, hour, minute, second, millis);
}

/** The format string that would print `dateString` back in the same shape. */
export function getFormatString(dateString: string): string {
  const n = splitFields(dateString).length;
  const hasDate = dateString.includes('/');
  let out = hasDate ? 'yyyy' : 'hh';
  if (n >= 2) out += hasDate ? '/mm' : ':ii';
  if (n >= 3) out += hasDate ? '/dd' : ':ss';
  if (n >= 4) out += ' hh';
  if (n >= 5) out += ':ii';
  if (n === 6) out += ':ss';
  return out;
}

/**
 * Rounding step in ms, chosen from lowercase letters anywhere in the raw
 * format, finest first. Uppercase never counts, so uppercase formats truncate.
 */
function granularity(format: string): number {
  if (format.includes('frac')) return 1;
  if (format.includes('s')) return 1000;
  if (format.includes('i')) return 60000;
  if (format.includes('h')) return 3600000;
  if (format.includes('d')) return 86400000;
  return 1;
}

const pad2 = (v: number): string => ('0' + v).slice(-2);
const pad3 = (v: number): string => ('00' + v).slice(-3);

/** Month name in the host's default locale, built in UTC so the zone cannot shift it. */
function monthName(monthIndex: number, style: 'long' | 'short'): string {
  const probe = new Date(Date.UTC(2000, monthIndex, 15));
  return probe.toLocaleString(undefined, { month: style, timeZone: 'UTC' });
}

/** Renders epoch milliseconds (UTC) according to a token format string. */
export function formatDateNumber(dateNumber: number, formatString: string): string {
  // Whole milliseconds the way a Date stores them, then rounded half up to the
  // format's finest field so the rounding carries into coarser fields.
  const step = granularity(formatString);
  const whole = new Date(dateNumber).getTime();
  const t = new Date(step * Math.round(whole / step));

  const year = t.getUTCFullYear();
  const month = t.getUTCMonth();
  const yearRem = year % 100;

  // Each replacement touches only the first occurrence, in this fixed order.
  let out = formatString;
  const caseFolds: [string, string][] = [
    ['YYYY', 'yyyy'], ['YY', 'yy'], ['MMMM', 'mmmm'], ['MMM', 'mmm'], ['MM', 'mm'],
    ['DD', 'dd'], ['HH', 'hh'], ['II', 'ii'], ['SS', 'ss'], ['.FRAC', '.frac'],
  ];
  for (const [upper, lower] of caseFolds) {
    out = out.replace(upper, lower);
  }
  const fill: [string, () => string][] = [
    ['yyyy', () => String(year)],
    ['yy', () => (yearRem < 10 ? '0' : '') + yearRem],
    ['mmmm', () => monthName(month, 'long')],
    ['mmm', () => monthName(month, 'short')],
    ['mm', () => pad2(month + 1)],
    ['dd', () => pad2(t.getUTCDate())],
    ['hh', () => pad2(t.getUTCHours())],
    ['ii', () => pad2(t.getUTCMinutes())],
    ['ss.frac', () => pad2(t.getUTCSeconds()) + '.' + pad3(t.getUTCMilliseconds())],
    ['ss', () => pad2(t.getUTCSeconds())],
  ];
  for (const [token, value] of fill) {
    const at = out.indexOf(token);
    if (at !== -1) out = out.slice(0, at) + value() + out.slice(at + token.length);
  }
  return out;
}
