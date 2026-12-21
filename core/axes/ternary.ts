// Ternary diagram axes. The three corners are clicked and a pixel reads as
// its barycentric coordinates in that triangle, whatever its shape, as
// fractions summing to 1 or percentages summing to 100. Names typed with the
// corner clicks become the column labels.
// Written from docs/cleanroom/spec/core/axes/ternary.md (clean-room rewrite, 2026-12-21)

import type { Calibration } from '../calibration.js';
import { copyMetadata, toPixel } from './axesShared.js';
import type { AxesMetadata } from './types.js';

const DEFAULT_NAMES = ['A', 'B', 'C'] as const;

interface Corner {
  x: number;
  y: number;
}

interface Fit {
  calibrated: boolean;
  a: Corner;
  ab: Corner; // B - A
  ac: Corner; // C - A
  det: number; // (B - A) x (C - A)
}

function emptyFit(): Fit {
  return { calibrated: false, a: { x: 0, y: 0 }, ab: { x: 0, y: 0 }, ac: { x: 0, y: 0 }, det: 0 };
}

const cross = (u: Corner, v: Corner): number => u.x * v.y - u.y * v.x;

function nameOf(slot: unknown): string {
  return slot === null || slot === undefined ? '' : String(slot).trim();
}

export class TernaryAxes {
  calibration: Calibration | null = null;
  name = 'Ternary';
  private fit: Fit = emptyFit();
  private range100 = false;
  private names: string[] = ['', '', ''];
  private metadata: AxesMetadata = {};

  isCalibrated(): boolean {
    return this.fit.calibrated;
  }

  calibrate(calib: Calibration, range100: boolean): boolean {
    // Every call starts from nothing; the range and the typed names are kept
    // as passed so a refused axes still saves what the user entered.
    this.calibration = calib;
    this.fit = emptyFit();
    this.range100 = range100;
    const corners = [calib.getPoint(0), calib.getPoint(1), calib.getPoint(2)];
    this.names = corners.map((p) => nameOf(p?.dz));
    const [pa, pb, pc] = corners;
    if (calib.getCount() < 3 || !pa || !pb || !pc) return false;

    const a = { x: pa.px, y: pa.py };
    const ab = { x: pb.px - a.x, y: pb.py - a.y };
    const ac = { x: pc.px - a.x, y: pc.py - a.y };
    const det = cross(ab, ac);
    // Coincident or collinear corners enclose no triangle.
    if (det === 0 || !Number.isFinite(det)) return false;
    this.fit = { calibrated: true, a, ab, ac, det };
    return true;
  }

  isRange100(): boolean {
    return this.range100;
  }

  getCornerNames(): string[] {
    return this.names.map((n, i) => n || (DEFAULT_NAMES[i] ?? ''));
  }

  pixelToData(pxi: number, pyi: number): number[] {
    const { a, ab, ac, det } = this.fit;
    const ap = { x: toPixel(pxi) - a.x, y: toPixel(pyi) - a.y };
    const b = cross(ap, ac) / det;
    const c = cross(ab, ap) / det;
    const scale = this.fit.calibrated && this.range100 ? 100 : 1;
    return [(1 - b - c) * scale, b * scale, c * scale];
  }

  /** No inverse is offered for a ternary diagram; kept as a stub. */
  dataToPixel(_a: number, _b: number, _c?: number): { x: number; y: number } {
    return { x: 0, y: 0 };
  }

  getMetadata(): AxesMetadata {
    return copyMetadata(this.metadata);
  }

  setMetadata(obj: AxesMetadata): void {
    this.metadata = copyMetadata(obj);
  }

  numCalibrationPointsRequired(): number {
    return 3;
  }

  getDimensions(): number {
    return 3;
  }

  getAxesLabels(): string[] {
    return this.getCornerNames();
  }
}
