// The cells that go into an export for one captured point: column headers
// for an axes, and one point's values rounded to the figure's own resolution
// with dates rendered as text. Pure; delimiters and layout belong to the
// exporters that call it.
// Written from docs/cleanroom/spec/core/exportValues.md (clean-room rewrite, 2026-12-21)

import type { PixelPoint } from './dataset.js';
import { halfPixelResolution, roundToResolution, type PrecisionMode } from './exportPrecision.js';
import { formatDateNumber } from './dateConversion.js';
import { BarAxes } from './axes/bar.js';
import { CircularChartRecorderAxes } from './axes/circularChartRecorder.js';
import { XYAxes } from './axes/xy.js';

/** A cell value; `null` means "not measured" and is never turned into 0. */
export type ExportValue = string | number | null;

export interface ExportableAxes {
  pixelToData(px: number, py: number): number[];
  getAxesLabels(): string[];
}

// The widest instant a JavaScript Date can hold, in milliseconds.
const MAX_DATE_MS = 8.64e15;

export function exportLabelsFor(axes: ExportableAxes): string[] {
  return axes.getAxesLabels();
}

/** Applies the format only to a number that is a valid Date instant; a
 * missing format leaves the number as it is. */
function dateCell(value: number | undefined, format: string | null | undefined): ExportValue {
  if (typeof value !== 'number') return value ?? null;
  if (format === null || format === undefined) return value;
  if (!Number.isFinite(value) || Math.abs(value) > MAX_DATE_MS) return null;
  return formatDateNumber(value, format);
}

function roundedValues(axes: ExportableAxes, pixel: PixelPoint, mode: PrecisionMode): number[] {
  const raw = axes.pixelToData(pixel.x, pixel.y);
  if (mode === 'full') return raw;
  const resolution = halfPixelResolution(axes, pixel.x, pixel.y);
  return raw.map((v, i) => (Number.isFinite(v) ? roundToResolution(v, resolution[i] ?? NaN) : v));
}

function laidOut(axes: ExportableAxes, values: number[], pixel: PixelPoint): ExportValue[] {
  if (axes instanceof BarAxes) {
    // The label is read by its key and never invented: an unlabeled bar
    // exports an empty name rather than a made-up one.
    const label = pixel.metadata?.['label'];
    return [typeof label === 'string' ? label : '', values[0] ?? null];
  }
  if (axes instanceof CircularChartRecorderAxes) {
    const [first, ...rest] = values;
    return [dateCell(first, axes.getTimeFormat()), ...rest];
  }
  if (axes instanceof XYAxes) {
    const xy = axes;
    return values.map((v, i) => (xy.isDate(i) ? dateCell(v, xy.getInitialDateFormat(i)) : v));
  }
  return values;
}

export function valueAtPixel(
  _ptIndex: number,
  axes: ExportableAxes,
  pixel: PixelPoint,
  mode: PrecisionMode = 'auto',
): ExportValue[] {
  const cells = laidOut(axes, roundedValues(axes, pixel, mode), pixel);
  // One "not measured" marker for every exporter: no NaN or Infinity escapes.
  return cells.map((c) => (typeof c === 'number' && !Number.isFinite(c) ? null : c));
}
