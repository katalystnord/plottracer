// One captured series: an ordered list of image-pixel points with optional
// per-point metadata, series-level properties, and the optional slot/tuple
// structure that groups several points into one datum (box plots, error bars,
// bar corners and so on). Pixels only; the bound axes turn them into data.
// Written from docs/cleanroom/spec/core/dataset.md (clean-room rewrite, 2026-12-21)

import { Color } from './color.js';

export type PixelMetadata = Record<string, unknown> | null | undefined;

export interface PixelPoint {
  x: number;
  y: number;
  metadata: PixelMetadata;
}

export interface Point2D {
  x: number;
  y: number;
}

type Tuple = (number | null)[];

const DEFAULT_SEARCH_RADIUS = 50;

function carriesMetadata(m: PixelMetadata): boolean {
  return m !== null && m !== undefined;
}

function inRange(index: number, length: number): boolean {
  return index >= 0 && index < length;
}

export class Dataset {
  name = 'Default Dataset';
  variableNames: string[] = ['x', 'y'];
  colorRGB: Color = new Color(200, 0, 0, 255);

  // Kept for the constructor signature; nothing observable depends on it.
  private readonly dimension: number;
  private points: PixelPoint[] = [];
  private pointMetadataKeys: string[] = [];
  private seriesMetadata: Record<string, unknown> = {};
  private slotNames: string[] = [];
  private tuples: Tuple[] = [];
  // How many current points carry metadata; `hasMetadata` is this above zero,
  // which stays right through every add, remove, clear and reorder.
  private metadataCount = 0;

  constructor(dim?: number) {
    this.dimension = dim ?? 2;
  }

  hasMetadata(): boolean {
    return this.metadataCount > 0;
  }

  setMetadataKeys(metakeys: string[]): void {
    this.pointMetadataKeys = metakeys;
  }

  getMetadataKeys(): string[] {
    return this.pointMetadataKeys;
  }

  addPixel(pxi: number, pyi: number, mdata?: PixelMetadata): number {
    this.points.push({ x: pxi, y: pyi, metadata: mdata });
    if (carriesMetadata(mdata)) this.metadataCount++;
    return this.points.length - 1;
  }

  getPixel(index: number): PixelPoint {
    return this.points[index] as PixelPoint;
  }

  getAllPixels(): PixelPoint[] {
    return this.points;
  }

  setPixelAt(index: number, pxi: number, pyi: number): void {
    const p = inRange(index, this.points.length) ? this.points[index] : undefined;
    if (!p) return;
    p.x = pxi;
    p.y = pyi;
  }

  setMetadataAt(index: number, mdata: PixelMetadata): void {
    const p = inRange(index, this.points.length) ? this.points[index] : undefined;
    if (!p) return;
    if (carriesMetadata(p.metadata)) this.metadataCount--;
    p.metadata = mdata;
    if (carriesMetadata(mdata)) this.metadataCount++;
  }

  insertPixel(index: number, pxi: number, pyi: number, mdata?: PixelMetadata): void {
    this.points.splice(index, 0, { x: pxi, y: pyi, metadata: mdata });
    if (carriesMetadata(mdata)) this.metadataCount++;
    // Tuples name points by index, so every reference at or past the new
    // slot moves up with the point it refers to.
    for (const tuple of this.tuples) {
      for (let g = 0; g < tuple.length; g++) {
        const v = tuple[g];
        if (v !== null && v !== undefined && v >= index) tuple[g] = v + 1;
      }
    }
  }

  removePixelAtIndex(index: number): void {
    if (!inRange(index, this.points.length)) return;
    this.dropPoint(index);
  }

  removeLastPixel(): number {
    const last = this.points.length - 1;
    if (last < 0) return -1;
    this.dropPoint(last);
    return last;
  }

  findNearestPixel(x: number, y: number, threshold?: number | string): number {
    let radius: number;
    if (threshold === null || threshold === undefined) radius = DEFAULT_SEARCH_RADIUS;
    else if (typeof threshold === 'string') radius = parseFloat(threshold);
    else radius = threshold;
    // NaN fails every comparison below, so an unparsable radius finds nothing.
    let best = -1;
    let bestDistance = Infinity;
    for (let i = 0; i < this.points.length; i++) {
      const p = this.points[i] as PixelPoint;
      const d = Math.hypot(p.x - x, p.y - y);
      if (d <= radius && d < bestDistance) {
        best = i;
        bestDistance = d;
      }
    }
    return best;
  }

  removeNearestPixel(x: number, y: number, threshold?: number): number {
    const found = this.findNearestPixel(x, y, threshold);
    if (found >= 0) this.dropPoint(found);
    return found;
  }

  clearAll(): void {
    this.points = [];
    this.pointMetadataKeys = [];
    this.seriesMetadata = {};
    this.slotNames = [];
    this.tuples = [];
    this.metadataCount = 0;
  }

  reorderPixels(order: readonly number[]): boolean {
    const n = this.points.length;
    if (order.length !== n) return false;
    const seen = new Array<boolean>(n).fill(false);
    for (const old of order) {
      if (!Number.isInteger(old) || old < 0 || old >= n || seen[old]) return false;
      seen[old] = true;
    }
    const newIndexOf = new Map<number, number>();
    order.forEach((old, fresh) => newIndexOf.set(old, fresh));
    this.points = order.map((old) => this.points[old] as PixelPoint);
    for (const tuple of this.tuples) {
      for (let g = 0; g < tuple.length; g++) {
        const v = tuple[g];
        if (v === null || v === undefined) continue;
        tuple[g] = newIndexOf.get(v) ?? null;
      }
    }
    return true;
  }

  getCount(): number {
    return this.points.length;
  }

  getSlotNames(): string[] {
    return this.slotNames;
  }

  setSlotNames(pointGroups: string[]): void {
    this.slotNames = pointGroups;
  }

  adoptSlots(pointGroups: string[]): void {
    this.slotNames = pointGroups;
    // Existing tuples already describe the grouping; only an untupled series
    // gets one tuple per point so nothing captured is orphaned.
    if (this.tuples.length > 0) return;
    this.tuples = this.points.map((_, i) => this.blankTuple(pointGroups.length, i));
  }

  hasSlots(): boolean {
    return this.slotNames.length > 0;
  }

  getPointGroupsCount(): number {
    return this.slotNames.length;
  }

  getSlotIndexInTuple(tupleIndex: number, pixelIndex: number): number {
    const tuple = this.tuples[tupleIndex];
    return tuple ? tuple.indexOf(pixelIndex) : -1;
  }

  getPixelIndexesInGroup(groupIndex: number): (number | null)[] {
    if (groupIndex >= this.slotNames.length) return [];
    return this.tuples.map((t) => t[groupIndex] ?? null);
  }

  removeSlotFromTuples(groupIndex: number): void {
    if (groupIndex >= this.slotNames.length) return;
    for (const tuple of this.tuples) tuple.splice(groupIndex, 1);
  }

  addTuple(pixelIndex: number): number | null {
    if (this.tuples.some((t) => t[0] === pixelIndex)) return null;
    this.tuples.push(this.blankTuple(this.slotNames.length, pixelIndex));
    return this.tuples.length - 1;
  }

  addEmptyTupleAt(tupleIndex: number): void {
    if (this.tuples[tupleIndex]) return;
    this.tuples[tupleIndex] = new Array<number | null>(this.slotNames.length).fill(null);
  }

  addToTupleAt(tupleIndex: number, groupIndex: number, pixelIndex: number): void {
    const tuple = this.requireTuple(tupleIndex);
    if (tuple.includes(pixelIndex)) return;
    tuple[groupIndex] = pixelIndex;
  }

  swapTupleSlots(tupleIndex: number, groupA: number, groupB: number): void {
    const tuple = this.tuples[tupleIndex];
    if (!tuple) return;
    const a = tuple[groupA] ?? null;
    tuple[groupA] = tuple[groupB] ?? null;
    tuple[groupB] = a;
  }

  removeTuple(tupleIndex: number): void {
    if (!inRange(tupleIndex, this.tuples.length)) return;
    this.tuples.splice(tupleIndex, 1);
  }

  removeFromTupleAt(tupleIndex: number, pixelIndex: number): void {
    const tuple = this.requireTuple(tupleIndex);
    const g = tuple.indexOf(pixelIndex);
    if (g >= 0) tuple[g] = null;
  }

  getTupleIndex(pixelIndex: number): number {
    for (let i = 0; i < this.tuples.length; i++) {
      // A hole in the list (left by addEmptyTupleAt past the end) throws here,
      // as documented; the loader never produces one.
      if ((this.tuples[i] as Tuple).includes(pixelIndex)) return i;
    }
    return -1;
  }

  getTuple(tupleIndex: number): (number | null)[] {
    return this.tuples[tupleIndex] as Tuple;
  }

  getTupleCount(): number {
    return this.tuples.length;
  }

  getAllTuples(): (number | null)[][] {
    return this.tuples;
  }

  isTupleEmpty(tupleIndex: number): boolean {
    return this.requireTuple(tupleIndex).every((v) => v === null);
  }

  refreshTuplesAfterGroupAdd(count: number): void {
    for (const tuple of this.tuples) {
      for (let k = 0; k < count; k++) tuple.push(null);
    }
  }

  refreshTuplesAfterPixelRemoval(removedPixelIndex: number): void {
    for (const tuple of this.tuples) {
      for (let g = 0; g < tuple.length; g++) {
        const v = tuple[g];
        if (v === null || v === undefined) continue;
        if (v === removedPixelIndex) tuple[g] = null;
        else if (v > removedPixelIndex) tuple[g] = v - 1;
      }
    }
  }

  getMetadata(): Record<string, unknown> {
    return JSON.parse(JSON.stringify(this.seriesMetadata)) as Record<string, unknown>;
  }

  setMetadata(obj: Record<string, unknown>): void {
    // A JSON round trip both detaches the stored copy from the caller and
    // gives the file format's semantics (undefined dropped, NaN as null).
    this.seriesMetadata = JSON.parse(JSON.stringify(obj)) as Record<string, unknown>;
  }

  private dropPoint(index: number): void {
    const [gone] = this.points.splice(index, 1);
    if (gone && carriesMetadata(gone.metadata)) this.metadataCount--;
  }

  private blankTuple(width: number, first: number): Tuple {
    const t = new Array<number | null>(width).fill(null);
    t[0] = first;
    return t;
  }

  private requireTuple(tupleIndex: number): Tuple {
    const tuple = this.tuples[tupleIndex];
    if (!tuple) throw new Error(`Dataset: no tuple at index ${tupleIndex}`);
    return tuple;
  }
}
