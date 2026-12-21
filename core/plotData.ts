// The in-memory project model: axes, datasets, measurements and category
// axes, which dataset or measurement is read against which axes, and the
// per-figure layers (heatmap record, not-data regions, data area). Writing
// and reading the file formats live in the plotData* modules beside this one.
// Relationships are by object identity, never by name.
// Written from docs/cleanroom/spec/core/plotData.md (clean-room rewrite, 2026-12-21)

import type { Dataset } from './dataset.js';
import type { CategoryAxis } from './categoryAxis.js';
import { DistanceMeasurement, type AngleMeasurement, type AreaMeasurement } from './connectedPoints.js';
import { MapAxes } from './axes/map.js';
import { ImageAxes } from './axes/image.js';
import { DESERIALIZED_AXES_TYPES, type AnyAxes } from './plotDataAxes.js';
import { copyRegion } from './plotDataLayers.js';
import { serializePlotData } from './plotDataWrite.js';
import { readVersion4 } from './plotDataReadV4.js';
import { readVersion3 } from './plotDataReadV3.js';
import type {
  DeserializeInput,
  DocumentMetadata,
  NotDataRegion,
  Rect,
  SerializedHeatmapLayer,
  SerializedPlotData,
} from './plotDataFormat.js';

export { DESERIALIZED_AXES_TYPES };
export type { AnyAxes };
export type {
  DocumentMetadata,
  NotDataRegion,
  SerializedAxesData,
  SerializedAxisStamp,
  SerializedCategoryAxisData,
  SerializedCategoryGeometry,
  SerializedDatasetData,
  SerializedHeatmapLayer,
  SerializedMeasurementData,
  SerializedPixel,
  SerializedPlotData,
} from './plotDataFormat.js';

export type AnyMeasurement = DistanceMeasurement | AngleMeasurement | AreaMeasurement;

/** Removes the first occurrence; reports whether anything was removed. */
function removeFirst<T>(list: T[], item: T): boolean {
  const i = list.indexOf(item);
  if (i < 0) return false;
  list.splice(i, 1);
  return true;
}

/** The first element of a version marker; anything else reads as no major. */
function majorOf(version: unknown): unknown {
  return typeof version === 'object' && version !== null ? (version as Record<number, unknown>)[0] : undefined;
}

/** Rebinds every key bound to `from` so it is bound to nothing. */
function orphan<K, V>(bindings: Map<K, V | null>, from: V): void {
  for (const [key, value] of bindings) {
    if (value === from) bindings.set(key, null);
  }
}

export class PlotData {
  private axesList: AnyAxes[] = [];
  private datasetList: Dataset[] = [];
  private measurementList: AnyMeasurement[] = [];
  private categoryAxisList: CategoryAxis[] = [];
  private datasetAxes = new Map<Dataset, AnyAxes | null>();
  private datasetCategoryAxis = new Map<Dataset, CategoryAxis | null>();
  private measurementAxes = new Map<AnyMeasurement, AnyAxes | null>();
  private autoDetection = new Map<Dataset, unknown>();
  private heatmapLayer: SerializedHeatmapLayer | null = null;
  private notDataRegions: NotDataRegion[] = [];
  private dataArea: Rect | null = null;
  // Deliberately survives reset() (kept as it was; listed for David).
  private topColors: unknown = null;
  // Nothing fills this in the current build; kept for the accessor.
  private gridDetectionData: unknown = null;

  reset(): void {
    this.axesList = [];
    this.datasetList = [];
    this.measurementList = [];
    this.categoryAxisList = [];
    this.datasetAxes = new Map();
    this.datasetCategoryAxis = new Map();
    this.measurementAxes = new Map();
    this.autoDetection = new Map();
    this.heatmapLayer = null;
    this.notDataRegions = [];
    this.dataArea = null;
    this.gridDetectionData = null;
  }

  setDataArea(area: { x: number; y: number; width: number; height: number } | null): void {
    this.dataArea = area ? { ...area } : null;
  }

  getDataArea(): { x: number; y: number; width: number; height: number } | null {
    return this.dataArea ? { ...this.dataArea } : null;
  }

  setNotDataRegions(regions: readonly NotDataRegion[]): void {
    this.notDataRegions = regions.map(copyRegion);
  }

  getNotDataRegions(): NotDataRegion[] {
    return this.notDataRegions.map(copyRegion);
  }

  setHeatmapLayer(layer: SerializedHeatmapLayer | null): void {
    this.heatmapLayer = layer;
  }

  getHeatmapLayer(): SerializedHeatmapLayer | null {
    return this.heatmapLayer;
  }

  setTopColors(topColors: unknown): void {
    this.topColors = topColors;
  }

  getTopColors(): unknown {
    return this.topColors;
  }

  addAxes(ax: AnyAxes): void {
    this.axesList.push(ax);
  }

  getAxesColl(): AnyAxes[] {
    return this.axesList;
  }

  getAxesNames(): string[] {
    return this.axesList.map((a) => a.name);
  }

  deleteAxes(ax: AnyAxes): void {
    if (!removeFirst(this.axesList, ax)) return;
    orphan(this.datasetAxes, ax);
    orphan(this.measurementAxes, ax);
  }

  getAxesCount(): number {
    return this.axesList.length;
  }

  addCategoryAxis(ax: CategoryAxis): void {
    this.categoryAxisList.push(ax);
  }

  getCategoryAxisColl(): CategoryAxis[] {
    return this.categoryAxisList;
  }

  getCategoryAxisCount(): number {
    return this.categoryAxisList.length;
  }

  deleteCategoryAxis(ax: CategoryAxis): void {
    if (!removeFirst(this.categoryAxisList, ax)) return;
    orphan(this.datasetCategoryAxis, ax);
  }

  setCategoryAxisForDataset(ds: Dataset, ax: CategoryAxis | null): void {
    this.datasetCategoryAxis.set(ds, ax);
  }

  getCategoryAxisForDataset(ds: Dataset): CategoryAxis | null | undefined {
    return this.datasetCategoryAxis.get(ds);
  }

  addDataset(ds: Dataset): void {
    this.datasetList.push(ds);
  }

  getDatasets(): Dataset[] {
    return this.datasetList;
  }

  getDatasetNames(): string[] {
    return this.datasetList.map((d) => d.name);
  }

  getDatasetCount(): number {
    return this.datasetList.length;
  }

  addMeasurement(ms: AnyMeasurement, skipAutoAttach?: boolean): void {
    this.measurementList.push(ms);
    if (skipAutoAttach || !(ms instanceof DistanceMeasurement)) return;
    // A distance means something only on axes that have a length scale.
    const target = this.axesList.find((a) => a instanceof MapAxes || a instanceof ImageAxes);
    if (target) this.measurementAxes.set(ms, target);
  }

  getMeasurementColl(): AnyMeasurement[] {
    return this.measurementList;
  }

  getMeasurementsByType<T extends AnyMeasurement>(mtype: new () => T): T[] {
    return this.measurementList.filter((m): m is T => m instanceof mtype);
  }

  deleteMeasurement(ms: AnyMeasurement): void {
    if (!removeFirst(this.measurementList, ms)) return;
    this.measurementAxes.delete(ms);
  }

  setAxesForDataset(ds: Dataset, ax: AnyAxes | null): void {
    this.datasetAxes.set(ds, ax);
  }

  setAxesForMeasurement(ms: AnyMeasurement, ax: AnyAxes | null): void {
    this.measurementAxes.set(ms, ax);
  }

  setAutoDetectionDataForDataset(ds: Dataset, autoDetectionData: unknown): void {
    this.autoDetection.set(ds, autoDetectionData);
  }

  getAxesForDataset(ds: Dataset): AnyAxes | null | undefined {
    return this.datasetAxes.get(ds);
  }

  getAxesForMeasurement(ms: AnyMeasurement): AnyAxes | null | undefined {
    return this.measurementAxes.get(ms);
  }

  getAutoDetectionDataForDataset(ds: Dataset): unknown {
    return this.autoDetection.get(ds);
  }

  getGridDetectionData(): unknown {
    return this.gridDetectionData;
  }

  deleteDataset(ds: Dataset): void {
    if (!removeFirst(this.datasetList, ds)) return;
    this.datasetAxes.delete(ds);
    this.autoDetection.delete(ds);
    this.datasetCategoryAxis.delete(ds);
  }

  /**
   * Rebuilds the model from a project object. Returns false when it cannot be
   * read, true for a WebPlotDigitizer version 3 file, and the document
   * metadata (always an object) for a version 4 file. Callers compare with
   * false exactly. Whatever was read before a failure stays in the model;
   * callers discard it on false.
   */
  deserialize(data: DeserializeInput): boolean | DocumentMetadata {
    this.reset();
    try {
      if (data.wpd !== undefined && data.wpd !== null) {
        if (majorOf(data.wpd.version) !== 3) return false;
        return readVersion3(this, data.wpd);
      }
      if (data.version !== undefined && data.version !== null) {
        if (majorOf(data.version) !== 4) return false;
        return readVersion4(this, data);
      }
      return false;
    } catch {
      return false;
    }
  }

  serialize(documentMetadata?: DocumentMetadata): SerializedPlotData {
    return serializePlotData(this, documentMetadata);
  }
}
