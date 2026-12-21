// The "no calibration" axes: data coordinates are the pixel coordinates.
// It is always calibrated and needs no reference points.
// Written from docs/cleanroom/spec/core/axes/image.md (clean-room rewrite, 2026-12-21)

import type { Calibration } from '../calibration.js';
import { copyMetadata } from './axesShared.js';
import type { AxesMetadata } from './types.js';

export class ImageAxes {
  calibration: Calibration | null = null;
  name = 'Image';
  private metadata: AxesMetadata = {};

  isCalibrated(): boolean {
    return true;
  }

  /** Nothing to compute; kept so generic code can call it on any axes. */
  calibrate(): boolean {
    return true;
  }

  pixelToData(pxi: number, pyi: number): number[] {
    return [pxi, pyi];
  }

  dataToPixel(x: number, y: number): { x: number; y: number } {
    return { x, y };
  }

  getMetadata(): AxesMetadata {
    return copyMetadata(this.metadata);
  }

  setMetadata(obj: AxesMetadata): void {
    this.metadata = copyMetadata(obj);
  }

  numCalibrationPointsRequired(): number {
    return 0;
  }

  getDimensions(): number {
    return 2;
  }

  getAxesLabels(): string[] {
    return ['X', 'Y'];
  }
}
