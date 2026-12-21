// Reads a version 4 project file into a PlotData: PlotTracer's own format and
// WebPlotDigitizer 4.x project files, which share the envelope. Axes come
// first because datasets and measurements refer to them by name; category
// axes come before datasets for the same reason.
// Written from docs/cleanroom/spec/core/plotData.md (clean-room rewrite, 2026-12-21)

import { Dataset, type PixelMetadata } from './dataset.js';
import { CategoryAxis, type TickConvention } from './categoryAxis.js';
import { AngleMeasurement, AreaMeasurement, DistanceMeasurement } from './connectedPoints.js';
import type { PlotData, AnyMeasurement } from './plotData.js';
import { axesFromEntry, type AnyAxes } from './plotDataAxes.js';
import { readDataArea, readHeatmapLayer, readNotDataRegions } from './plotDataLayers.js';
import type {
  DeserializeInput,
  DocumentMetadata,
  DocumentMetadataGroup,
  SerializedCategoryAxisData,
  SerializedDatasetData,
  SerializedMeasurementData,
} from './plotDataFormat.js';

/** Collects the `file` and `page` keys of the entries into the returned
 * document metadata, indexed by the key's value. */
function collectFilePage(
  doc: DocumentMetadata,
  entry: { file?: unknown; page?: unknown },
  group: keyof DocumentMetadataGroup,
  built: unknown,
): void {
  for (const where of ['file', 'page'] as const) {
    if (!(where in entry)) continue;
    const key = String(entry[where]);
    const g: DocumentMetadataGroup = (doc[where] ??= {});
    const lists = (g[group] ??= {});
    (lists[key] ??= []).push(built);
  }
}

function categoryAxisFrom(e: SerializedCategoryAxisData): CategoryAxis {
  const ax = new CategoryAxis();
  ax.name = e.name;
  if (!Array.isArray(e.categories)) throw new Error('category axis without categories');
  for (const c of e.categories) ax.addCategory(c);
  const g = e.geometry;
  if (!g || typeof g !== 'object') return ax;
  const edges: unknown = g.edges;
  if (!Array.isArray(edges)) return ax;
  if (!ax.setAxisEdges(edges[0], edges[1])) return ax;
  // A file from before `clicked` existed recorded the outer edges.
  ax.setClicked(g.clicked === 'ticks' ? 'ticks' : 'edges');
  ax.setConvention(g.convention as TickConvention);
  ax.restoreTickParams(Array.isArray(g.ticks) ? g.ticks : [], g.adjusted === true);
  if (g.countDeclared === true) ax.markCountDeclared();
  if (g.marked === true) ax.markCategories();
  return ax;
}

/** A finite real number; NaN written to JSON comes back as null, and such a
 * point must not reappear at the image origin. */
function isCoordinate(v: unknown): v is number {
  return typeof v === 'number' && Number.isFinite(v);
}

function pointMetadata(raw: unknown, keys: readonly string[] | null | undefined): PixelMetadata {
  if (!Array.isArray(raw)) return raw as PixelMetadata;
  const out: Record<string, unknown> = {};
  // Values past the last key have no name and are left out (differences.md).
  const named = Math.min(raw.length, keys?.length ?? 0);
  for (let i = 0; i < named; i++) out[(keys as string[])[i] as string] = raw[i];
  return out;
}

function datasetFrom(plot: PlotData, e: SerializedDatasetData): Dataset {
  const ds = new Dataset();
  ds.name = e.name;
  const rgb: unknown = e.colorRGB;
  // Applied only when the first three places hold real finite numbers;
  // anything else keeps the default color. The file's alpha is not used.
  if (Array.isArray(rgb) && isCoordinate(rgb[0]) && isCoordinate(rgb[1]) && isCoordinate(rgb[2])) {
    ds.colorRGB.deserialize([rgb[0] as number, rgb[1] as number, rgb[2] as number, 255]);
  }
  if (e.metadata !== undefined && e.metadata !== null) ds.setMetadata(e.metadata);
  if (e.groupNames !== undefined) ds.setSlotNames(e.groupNames);
  if (e.metadataKeys !== undefined && e.metadataKeys !== null) ds.setMetadataKeys(e.metadataKeys);
  if (!Array.isArray(e.data)) throw new Error(`dataset "${e.name}" without data`);

  const slotCount = ds.getPointGroupsCount();
  const claims: { tuple: number; group: number; index: number }[] = [];
  for (const p of e.data) {
    if (!isCoordinate(p.x) || !isCoordinate(p.y)) continue;
    const index = ds.addPixel(p.x, p.y, pointMetadata(p.metadata, e.metadataKeys));
    const { tuple, group } = p as { tuple?: unknown; group?: unknown };
    if (
      slotCount > 0 &&
      Number.isInteger(tuple) &&
      (tuple as number) >= 0 &&
      Number.isInteger(group) &&
      (group as number) >= 0 &&
      (group as number) < slotCount
    ) {
      claims.push({ tuple: tuple as number, group: group as number, index });
    }
  }
  if (claims.length > 0) {
    // File tuple numbers are positions, not sizes: renumber the distinct ones
    // densely, so a gap or a huge number never makes empty tuples.
    const used = [...new Set(claims.map((c) => c.tuple))].sort((a, b) => a - b);
    const dense = new Map(used.map((t, i) => [t, i]));
    used.forEach((_, i) => ds.addEmptyTupleAt(i));
    for (const c of claims) {
      // A later claim on the same slot takes it (listed for David).
      ds.getTuple(dense.get(c.tuple) as number)[c.group] = c.index;
    }
  }

  const axes = plot.getAxesColl().find((a) => a.name === e.axesName);
  if (axes) plot.setAxesForDataset(ds, axes);
  if (e.categoryAxisName !== undefined) {
    const cat = plot.getCategoryAxisColl().find((c) => c.name === e.categoryAxisName);
    if (cat) plot.setCategoryAxisForDataset(ds, cat);
  }
  if (e.autoDetectionData !== undefined && e.autoDetectionData !== null) {
    plot.setAutoDetectionDataForDataset(ds, e.autoDetectionData);
  }
  return ds;
}

function measurementFrom(plot: PlotData, e: SerializedMeasurementData): AnyMeasurement | null {
  let ms: AnyMeasurement;
  if (e.type === 'Distance') ms = new DistanceMeasurement();
  else if (e.type === 'Angle') ms = new AngleMeasurement();
  else if (e.type === 'Area') ms = new AreaMeasurement();
  else return null;
  if (!Array.isArray(e.data)) throw new Error(`${e.type} measurement without data`);
  for (const c of e.data) ms.addConnection(c);
  plot.addMeasurement(ms, true);
  if (e.type !== 'Angle') {
    const axes: AnyAxes | undefined = plot.getAxesColl().find((a) => a.name === e.axesName);
    if (axes) plot.setAxesForMeasurement(ms, axes);
  }
  return ms;
}

export function readVersion4(plot: PlotData, data: DeserializeInput): DocumentMetadata {
  const doc: DocumentMetadata = {};

  for (const e of data.axesColl ?? []) {
    const ax = axesFromEntry(e);
    if (!ax) continue;
    plot.addAxes(ax);
    collectFilePage(doc, e, 'axes', ax);
  }

  plot.setHeatmapLayer(readHeatmapLayer(data.heatmapLayer));
  plot.setNotDataRegions(readNotDataRegions(data.notDataRegions));
  plot.setDataArea(readDataArea(data.dataArea));
  for (const e of data.categoryAxisColl ?? []) plot.addCategoryAxis(categoryAxisFrom(e));

  for (const e of data.datasetColl ?? []) {
    const ds = datasetFrom(plot, e);
    plot.addDataset(ds);
    collectFilePage(doc, e, 'datasets', ds);
  }

  for (const e of data.measurementColl ?? []) {
    const ms = measurementFrom(plot, e);
    if (ms) collectFilePage(doc, e, 'measurements', ms);
  }

  if (data.misc !== undefined && data.misc !== null) doc.misc = data.misc;
  return doc;
}
