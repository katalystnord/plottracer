// The shapes of a project file's plot data: what `PlotData.serialize` writes
// and `PlotData.deserialize` reads, including the legacy WebPlotDigitizer
// version 3 envelope. Types only; re-exported by core/plotData.ts.
// Written from docs/cleanroom/spec/core/plotData.md (clean-room rewrite, 2026-12-21)

import type { PixelMetadata } from './dataset.js';
import type { OriginLocation } from './axes/map.js';
import type { RotationDirection, RotationTime } from './axes/circularChartRecorder.js';
import type { TickConvention } from './categoryAxis.js';

export interface DocumentMetadataGroup {
  axes?: Record<string, unknown[]>;
  datasets?: Record<string, unknown[]>;
  measurements?: Record<string, unknown[]>;
}

export interface DocumentMetadata {
  file?: DocumentMetadataGroup;
  page?: DocumentMetadataGroup;
  misc?: unknown;
  [key: string]: unknown;
}

export interface SerializedCalibrationPoint {
  px: number;
  py: number;
  dx: unknown;
  dy: unknown;
  dz: unknown;
}

export interface SerializedAxesData {
  name: string;
  type: string;
  file?: unknown;
  page?: unknown;
  metadata?: Record<string, unknown>;
  calibrationPoints?: SerializedCalibrationPoint[];
  isLogX?: boolean;
  isLogY?: boolean;
  noRotation?: boolean;
  isLog?: boolean;
  isCircular?: boolean;
  isRotated?: boolean;
  hasBaseline?: boolean;
  baselineValue?: number;
  isStacked?: boolean;
  candlesFlipped?: boolean;
  isDegrees?: boolean;
  isClockwise?: boolean;
  isRange100?: boolean;
  isNormalOrientation?: boolean;
  scaleLength?: number;
  unitString?: string | undefined;
  originLocation?: OriginLocation;
  imageHeight?: number;
  startTime?: string | null;
  rotationTime?: RotationTime;
  rotationDirection?: RotationDirection;
}

export interface SerializedPixel {
  x: number;
  y: number;
  metadata?: PixelMetadata;
  value?: number[];
  tuple?: number;
  group?: number;
}

export interface SerializedDatasetData {
  name: string;
  axesName: string;
  colorRGB: [number, number, number, number];
  metadataKeys: string[];
  file?: unknown;
  page?: unknown;
  groupNames?: string[];
  metadata?: Record<string, unknown>;
  data: SerializedPixel[];
  autoDetectionData?: unknown;
  categoryAxisName?: string;
}

export interface SerializedCategoryAxisData {
  name: string;
  categories: string[];
  geometry?: SerializedCategoryGeometry;
}

type Pt = { x: number; y: number };

export interface SerializedCategoryGeometry {
  edges: [Pt, Pt];
  convention: TickConvention;
  clicked?: 'ticks';
  ticks: number[];
  adjusted?: boolean;
  marked?: boolean;
  countDeclared?: boolean;
}

export interface SerializedMeasurementData {
  type: 'Distance' | 'Angle' | 'Area';
  name: string;
  axesName?: string;
  file?: unknown;
  page?: unknown;
  data: number[][];
}

type PixelPair = { px: number; py: number };

export interface SerializedAxisStamp {
  x: [PixelPair, PixelPair];
  y: [PixelPair, PixelPair];
  key?: {
    at: PixelPair[];
    values: string[];
    log: boolean;
  };
}

export interface SerializedHeatmapLayer {
  grid?: {
    x: number[];
    y: number[];
    axisAt?: SerializedAxisStamp;
  };
  labels?: {
    x: string[];
    y: string[];
  };
  readings?: Record<string, number>;
}

export interface NotDataRegion {
  x: number;
  y: number;
  width: number;
  height: number;
  kind?: 'legend';
}

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface SerializedPlotData {
  version: [number, number];
  axesColl: SerializedAxesData[];
  datasetColl: SerializedDatasetData[];
  measurementColl: SerializedMeasurementData[];
  categoryAxisColl?: SerializedCategoryAxisData[];
  heatmapLayer?: SerializedHeatmapLayer;
  notDataRegions?: NotDataRegion[];
  dataArea?: Rect;
  misc?: unknown;
}

/** WebPlotDigitizer's legacy envelope, found under the `wpd` key. */
export interface PreV4Data {
  axesType?: string;
  calibration?: SerializedCalibrationPoint[];
  axesParameters?: Record<string, unknown>;
  dataSeries?: Array<{
    name: string;
    metadataKeys: string[];
    data: Array<{
      x: number;
      y: number;
      metadata?: unknown[];
    }>;
  }>;
  distanceMeasurementData?: number[][];
  angleMeasurementData?: number[][];
}

export type DeserializeInput = {
  wpd?: PreV4Data & { version: number[] };
  version?: number[];
} & Partial<SerializedPlotData>;
