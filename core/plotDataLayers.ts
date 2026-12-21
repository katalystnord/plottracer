// Load-time checks for the per-figure layers of a project file: the heatmap
// record, the not-data regions and the data area. A malformed piece is
// dropped rather than half-read, so a damaged file opens with what is sound.
// Written from docs/cleanroom/spec/core/plotData.md (clean-room rewrite, 2026-12-21)

import type { NotDataRegion, Rect, SerializedAxisStamp, SerializedHeatmapLayer } from './plotDataFormat.js';

type Loose = Record<string, unknown>;

function isObject(v: unknown): v is Loose {
  return typeof v === 'object' && v !== null;
}

/** A real number that is finite; strings and null do not qualify. */
function isRealFinite(v: unknown): v is number {
  return typeof v === 'number' && Number.isFinite(v);
}

// Some fields accept anything that converts to a finite number (so null reads
// as 0 and "0.5" as 0.5); others accept only real numbers. Which rule applies
// where is recorded in the spec and kept as it is.
function converted(v: unknown): number {
  return Number(v);
}

function dividerList(v: unknown): number[] | null {
  if (!Array.isArray(v)) return null;
  const out = v.map(converted);
  if (out.length < 2 || !out.every(Number.isFinite)) return null;
  return out;
}

function pixelPair(v: unknown): { px: number; py: number } | null {
  if (!isObject(v) || !isRealFinite(v['px']) || !isRealFinite(v['py'])) return null;
  return { px: v['px'], py: v['py'] };
}

function twoPixelPairs(v: unknown): [{ px: number; py: number }, { px: number; py: number }] | null {
  if (!Array.isArray(v) || v.length !== 2) return null;
  const a = pixelPair(v[0]);
  const b = pixelPair(v[1]);
  return a && b ? [a, b] : null;
}

function axisStamp(v: unknown): SerializedAxisStamp | null {
  if (!isObject(v)) return null;
  const x = twoPixelPairs(v['x']);
  const y = twoPixelPairs(v['y']);
  if (!x || !y) return null;
  const stamp: SerializedAxisStamp = { x, y };
  if ('key' in v) {
    const key = v['key'];
    if (!isObject(key)) return null;
    const at = key['at'];
    const values = key['values'];
    if (!Array.isArray(at) || at.length === 0) return null;
    const points = at.map(pixelPair);
    if (points.some((p) => p === null)) return null;
    if (!Array.isArray(values) || !values.every((s) => typeof s === 'string')) return null;
    if (typeof key['log'] !== 'boolean') return null;
    stamp.key = {
      at: points as { px: number; py: number }[],
      values: [...(values as string[])],
      log: key['log'],
    };
  }
  return stamp;
}

const READING_KEY = /^\d+,\d+$/;

export function readHeatmapLayer(raw: unknown): SerializedHeatmapLayer | null {
  if (!isObject(raw)) return null;
  const layer: SerializedHeatmapLayer = {};

  const grid = raw['grid'];
  if (isObject(grid)) {
    const x = dividerList(grid['x']);
    const y = dividerList(grid['y']);
    if (x && y) {
      layer.grid = { x, y };
      // The stamp only tells whether the axes moved since the grid was made;
      // a bad stamp is dropped without costing the grid itself.
      const stamp = axisStamp(grid['axisAt']);
      if (stamp) layer.grid.axisAt = stamp;
    }
  }

  const labels = raw['labels'];
  if (isObject(labels) && Array.isArray(labels['x']) && Array.isArray(labels['y'])) {
    layer.labels = { x: labels['x'].map(String), y: labels['y'].map(String) };
  }

  const readings = raw['readings'];
  if (isObject(readings)) {
    const kept: Record<string, number> = {};
    let any = false;
    for (const [cell, value] of Object.entries(readings)) {
      const n = converted(value);
      // Out-of-range positions on the key are dropped, never clamped: a
      // clamped value would claim a reading nobody took.
      if (READING_KEY.test(cell) && Number.isFinite(n) && n >= 0 && n <= 1) {
        kept[cell] = n;
        any = true;
      }
    }
    if (any) layer.readings = kept;
  }

  return layer.grid || layer.labels || layer.readings ? layer : null;
}

export function readNotDataRegions(raw: unknown): NotDataRegion[] {
  if (!Array.isArray(raw)) return [];
  const out: NotDataRegion[] = [];
  for (const item of raw) {
    if (!isObject(item)) continue;
    const x = converted(item['x']);
    const y = converted(item['y']);
    const width = converted(item['width']);
    const height = converted(item['height']);
    if (![x, y, width, height].every(Number.isFinite) || width <= 0 || height <= 0) continue;
    const region: NotDataRegion = { x, y, width, height };
    if (item['kind'] === 'legend') region.kind = 'legend';
    out.push(region);
  }
  return out;
}

export function readDataArea(raw: unknown): Rect | null {
  if (!isObject(raw)) return null;
  const { x, y, width, height } = raw;
  if (!isRealFinite(x) || !isRealFinite(y) || !isRealFinite(width) || !isRealFinite(height)) return null;
  if (width <= 0 || height <= 0) return null;
  return { x, y, width, height };
}

/** A detached copy of a region, exactly as given (no checks on set). */
export function copyRegion(r: NotDataRegion): NotDataRegion {
  return { ...r };
}
