// Writes the whole project model to a plain, JSON-ready object (format
// version [4, 2]). Keys added in later releases are written only when they
// carry something, so a project that uses none of them keeps the shape older
// readers expect. Never throws for a model built through the normal paths.
// Written from docs/cleanroom/spec/core/plotData.md (clean-room rewrite, 2026-12-21)

import type { Dataset } from './dataset.js';
import type { CategoryAxis } from './categoryAxis.js';
import { DistanceMeasurement, AngleMeasurement, type ConnectedPoints } from './connectedPoints.js';
import type { PlotData, AnyMeasurement } from './plotData.js';
import { axesFlags, axesTypeName, calibrationPointsOf, type AnyAxes } from './plotDataAxes.js';
import { copyRegion } from './plotDataLayers.js';
import type {
  DocumentMetadata,
  DocumentMetadataGroup,
  SerializedAxesData,
  SerializedCategoryAxisData,
  SerializedCategoryGeometry,
  SerializedDatasetData,
  SerializedMeasurementData,
  SerializedPixel,
  SerializedPlotData,
} from './plotDataFormat.js';

type GroupName = keyof DocumentMetadataGroup;

/** Adds `file` and `page` from the caller's document metadata, each only when
 * it names this object. */
function addFilePage(
  target: { file?: unknown; page?: unknown },
  doc: DocumentMetadata | undefined,
  group: GroupName,
  key: string | number,
): void {
  if (!doc) return;
  const file = doc.file?.[group]?.[key];
  if (file !== undefined) target.file = file;
  const page = doc.page?.[group]?.[key];
  if (page !== undefined) target.page = page;
}

function axesEntry(ax: AnyAxes, doc: DocumentMetadata | undefined): SerializedAxesData {
  const type = axesTypeName(ax);
  const entry: SerializedAxesData = { name: ax.name, type };
  addFilePage(entry, doc, 'axes', ax.name);
  Object.assign(entry, axesFlags(ax));
  const metadata = ax.getMetadata();
  if (Object.keys(metadata).length > 0) entry.metadata = metadata;
  if (type !== 'ImageAxes') entry.calibrationPoints = calibrationPointsOf(ax);
  return entry;
}

function pixelEntries(ds: Dataset, axes: AnyAxes | null | undefined): SerializedPixel[] {
  const slotted = ds.hasSlots();
  return ds.getAllPixels().map((p, index) => {
    const entry: SerializedPixel = { x: p.x, y: p.y, metadata: p.metadata };
    if (slotted) {
      const tuple = ds.getTupleIndex(index);
      if (tuple >= 0) {
        entry.tuple = tuple;
        entry.group = ds.getSlotIndexInTuple(tuple, index);
      }
    }
    // Informative for other tools only; this reader recomputes from pixels.
    if (axes) entry.value = axes.pixelToData(p.x, p.y);
    return entry;
  });
}

function datasetEntry(plot: PlotData, ds: Dataset, doc: DocumentMetadata | undefined): SerializedDatasetData {
  const axes = plot.getAxesForDataset(ds);
  const entry: SerializedDatasetData = {
    name: ds.name,
    axesName: axes ? axes.name : '',
    colorRGB: ds.colorRGB.serialize(),
    metadataKeys: ds.getMetadataKeys(),
    data: pixelEntries(ds, axes),
  };
  const category = plot.getCategoryAxisForDataset(ds);
  if (category) entry.categoryAxisName = category.name;
  addFilePage(entry, doc, 'datasets', ds.name);
  if (ds.hasSlots()) entry.groupNames = ds.getSlotNames();
  const metadata = ds.getMetadata();
  if (Object.keys(metadata).length > 0) entry.metadata = metadata;
  entry.autoDetectionData = plot.getAutoDetectionDataForDataset(ds) ?? null;
  return entry;
}

function connectionsOf(ms: ConnectedPoints): number[][] {
  const out: number[][] = [];
  for (let i = 0; i < ms.connectionCount(); i++) {
    // A damaged file can hold a connection that is not a list; it is written
    // back exactly as read rather than failing the whole save.
    const c: unknown = ms.getConnectionAt(i);
    out.push((Array.isArray(c) ? [...c] : c) as number[]);
  }
  return out;
}

function measurementEntry(
  plot: PlotData,
  ms: AnyMeasurement,
  index: number,
  doc: DocumentMetadata | undefined,
): SerializedMeasurementData {
  const type = ms instanceof DistanceMeasurement ? 'Distance' : ms instanceof AngleMeasurement ? 'Angle' : 'Area';
  const entry: SerializedMeasurementData = { type, name: type, data: connectionsOf(ms) };
  // The angle's binding is not part of the format (listed for David).
  if (type !== 'Angle') {
    const axes = plot.getAxesForMeasurement(ms);
    entry.axesName = axes ? axes.name : '';
  }
  addFilePage(entry, doc, 'measurements', index);
  return entry;
}

function categoryAxisEntry(ax: CategoryAxis): SerializedCategoryAxisData {
  const entry: SerializedCategoryAxisData = { name: ax.name, categories: [...ax.getCategories()] };
  const edges = ax.getAxisEdges();
  if (edges) {
    // Built key by key so the file keeps a stable key order.
    const geometry = {
      edges: [
        { x: edges[0].x, y: edges[0].y },
        { x: edges[1].x, y: edges[1].y },
      ],
      convention: ax.getConvention(),
      ...(ax.getClicked() === 'ticks' ? { clicked: 'ticks' as const } : {}),
      ticks: [...ax.getTickParams()],
    } as SerializedCategoryGeometry;
    if (ax.hasAdjustments()) geometry.adjusted = true;
    if (ax.hasDeclaredCount()) geometry.countDeclared = true;
    if (ax.categoriesMarked()) geometry.marked = true;
    entry.geometry = geometry;
  }
  return entry;
}

export function serializePlotData(plot: PlotData, doc?: DocumentMetadata): SerializedPlotData {
  const out: SerializedPlotData = {
    version: [4, 2],
    axesColl: plot.getAxesColl().map((ax) => axesEntry(ax, doc)),
    datasetColl: plot.getDatasets().map((ds) => datasetEntry(plot, ds, doc)),
    measurementColl: plot.getMeasurementColl().map((ms, i) => measurementEntry(plot, ms, i, doc)),
  };
  const heatmap = plot.getHeatmapLayer();
  if (heatmap !== null) out.heatmapLayer = heatmap;
  const regions = plot.getNotDataRegions();
  if (regions.length > 0) out.notDataRegions = regions.map(copyRegion);
  const area = plot.getDataArea();
  if (area) out.dataArea = area;
  const categories = plot.getCategoryAxisColl();
  if (categories.length > 0) out.categoryAxisColl = categories.map(categoryAxisEntry);
  if (doc?.misc) out.misc = doc.misc;
  return out;
}
