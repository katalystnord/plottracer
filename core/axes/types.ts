// The minimum shape shared by every axes class, so generic code (the data
// model, the calibration session, the importers) can hold any of them.
// Types only; no runtime code.
// Written from docs/cleanroom/spec/core/axes/types.md (clean-room rewrite, 2026-12-21)

import type { Calibration } from '../calibration.js';

/** Free-form per-axes metadata; it never affects a reading. */
export type AxesMetadata = Record<string, unknown>;

/**
 * What every axes instance offers. `calibrate` and `dataToPixel` are left out
 * on purpose: their parameters differ from one axes type to the next.
 */
export interface Axes {
  calibration: Calibration | null;
  isCalibrated(): boolean;
  pixelToData(px: number, py: number): number[];
  getMetadata(): AxesMetadata;
  setMetadata(obj: AxesMetadata): void;
  name: string;
}

/**
 * Descriptive methods every axes class has. The name is historical: the
 * classes implement them as ordinary instance methods.
 */
export interface AxesStatic {
  numCalibrationPointsRequired(): number;
  getDimensions(): number;
  getAxesLabels(): string[];
}
