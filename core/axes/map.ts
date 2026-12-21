// A uniform scale for maps and micrographs: the two ends of a scale bar are
// clicked and its real length typed. Pixels then convert to real-world
// coordinates (origin top-left or bottom-left), distances and areas.
// Written from docs/cleanroom/spec/core/axes/map.md (clean-room rewrite, 2026-12-21)

import type { Calibration } from '../calibration.js';
import { copyMetadata, parsePlainNumber, toPixel } from './axesShared.js';
import type { AxesMetadata } from './types.js';

export type OriginLocation = 'top-left' | 'bottom-left';

const isOrigin = (v: unknown): v is OriginLocation => v === 'top-left' || v === 'bottom-left';

export class MapAxes {
  calibration: Calibration | null = null;
  name = 'Map';
  private calibrated = false;
  private unitsPerPixel = NaN;
  private scaleLength = 0;
  private units: string | undefined = undefined;
  private origin: OriginLocation = 'top-left';
  private imageHeight = 0;
  private metadata: AxesMetadata = {};

  isCalibrated(): boolean {
    return this.calibrated;
  }

  calibrate(
    calib: Calibration,
    scale_length: number | string,
    scale_units: string | undefined,
    origin_location: OriginLocation | null | undefined,
    image_height: number | string
  ): boolean {
    // Every call starts from nothing. What the user typed is kept wherever it
    // is usable, so a refused axes still saves those entries.
    this.calibration = calib;
    this.calibrated = false;
    this.unitsPerPixel = NaN;
    this.units = scale_units;
    const origin: unknown = origin_location ?? 'top-left';
    this.origin = isOrigin(origin) ? origin : 'top-left';
    const length = parsePlainNumber(String(scale_length));
    this.scaleLength = length !== null && length > 0 ? length : 0;
    const height = parseFloat(String(image_height));
    this.imageHeight = Number.isFinite(height) ? height : 0;

    const a = calib.getPoint(0);
    const b = calib.getPoint(1);
    if (calib.getCount() < 2 || !a || !b) return false;
    const barPx = Math.hypot(b.px - a.px, b.py - a.py);
    if (!(barPx > 0)) return false;
    if (length === null || !(length > 0) || !Number.isFinite(length)) return false;
    if (!Number.isFinite(height)) return false;
    // Refused rather than accepted: an unknown origin has no Y reading.
    if (!isOrigin(origin)) return false;

    this.unitsPerPixel = length / barPx;
    this.calibrated = true;
    return true;
  }

  pixelToData(pxi: number, pyi: number): number[] {
    const k = this.unitsPerPixel;
    const px = toPixel(pxi);
    const py = toPixel(pyi);
    // The bottom pixel row is Y = 0 when the origin is at the bottom.
    const y = this.origin === 'bottom-left' ? this.imageHeight - py - 1 : py;
    return [px * k, y * k];
  }

  pixelToDataDistance(distancePx: number): number {
    return distancePx * this.unitsPerPixel;
  }

  pixelToDataArea(areaPx: number): number {
    return areaPx * this.unitsPerPixel * this.unitsPerPixel;
  }

  /** No inverse is offered for a scale bar; kept as a stub. */
  dataToPixel(_a: number, _b: number, _c?: number): { x: number; y: number } {
    return { x: 0, y: 0 };
  }

  getScaleLength(): number {
    return this.scaleLength;
  }

  getUnits(): string | undefined {
    return this.units;
  }

  getOriginLocation(): OriginLocation {
    return this.origin;
  }

  getImageHeight(): number {
    return this.imageHeight;
  }

  getMetadata(): AxesMetadata {
    return copyMetadata(this.metadata);
  }

  setMetadata(obj: AxesMetadata): void {
    this.metadata = copyMetadata(obj);
  }

  numCalibrationPointsRequired(): number {
    return 2;
  }

  getDimensions(): number {
    return 2;
  }

  getAxesLabels(): string[] {
    return ['X', 'Y'];
  }
}
