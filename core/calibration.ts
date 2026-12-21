// An ordered list of calibration points, each pairing a pixel position with
// two or three values exactly as the user entered them (nothing is parsed
// here), plus a set of selected point indices for the UI. Every axes class
// reads its reference points from one of these.
// Written from docs/cleanroom/spec/core/calibration.md (clean-room rewrite, 2026-12-21)

export interface CalibrationPoint {
  px: number;
  py: number;
  dx: number | string | null;
  dy: number | string | null;
  dz: number | string | null;
}

type Value = number | string | null | undefined;

interface StoredPoint {
  px: number;
  py: number;
  // One entry per value slot; the third exists only for 3-slot calibrations.
  values: Value[];
}

/** Search radius, in pixels, when the caller gives none. */
const DEFAULT_PICK_RADIUS = 50;

export class Calibration {
  private readonly slots: number;
  private readonly points: StoredPoint[] = [];
  private selected: number[] = [];

  constructor(dim?: number) {
    this.slots = dim ?? 2;
  }

  getCount(): number {
    return this.points.length;
  }

  getDimensions(): number {
    return this.slots;
  }

  addPoint(pxi: number, pyi: number, dxi: number | string, dyi: number | string, dzi?: number | string): void {
    this.points.push({ px: pxi, py: pyi, values: this.slotValues(dxi, dyi, dzi) });
  }

  getPoint(index: number): CalibrationPoint | null {
    const p = this.at(index);
    if (!p) return null;
    return {
      px: p.px,
      py: p.py,
      dx: p.values[0] ?? null,
      dy: p.values[1] ?? null,
      dz: this.slots >= 3 ? (p.values[2] ?? null) : null,
    };
  }

  changePointPx(index: number, npx: number, npy: number): void {
    const p = this.at(index);
    if (!p) return;
    p.px = npx;
    p.py = npy;
  }

  setDataAt(index: number, dxi: number | string, dyi: number | string, dzi?: number | string): void {
    const p = this.at(index);
    if (!p) return;
    p.values = this.slotValues(dxi, dyi, dzi);
  }

  /**
   * Index of the closest point within `threshold` pixels (inclusive), or -1.
   * Only a strictly closer point displaces an earlier one, so ties go to the
   * lowest index; a NaN distance never passes the comparisons.
   */
  findNearestPoint(x: number, y: number, threshold?: number): number {
    const limit = threshold ?? DEFAULT_PICK_RADIUS;
    let best = -1;
    let bestDist = Infinity;
    this.points.forEach((p, i) => {
      const dx = p.px - x;
      const dy = p.py - y;
      const d = Math.sqrt(dx * dx + dy * dy);
      if (d <= limit && (best === -1 || d < bestDist)) {
        best = i;
        bestDist = d;
      }
    });
    return best;
  }

  selectPoint(index: number): void {
    if (!this.selected.includes(index)) this.selected.push(index);
  }

  selectNearestPoint(x: number, y: number, threshold?: number): void {
    const i = this.findNearestPoint(x, y, threshold);
    if (i !== -1) this.selectPoint(i);
  }

  getSelectedPoints(): number[] {
    return [...this.selected];
  }

  unselectAll(): void {
    this.selected = [];
  }

  isPointSelected(index: number): boolean {
    return this.selected.includes(index);
  }

  private at(index: number): StoredPoint | undefined {
    return index >= 0 && index < this.points.length ? this.points[index] : undefined;
  }

  // A third value is kept only when the calibration has a third slot, so it
  // can never end up anywhere else.
  private slotValues(dx: Value, dy: Value, dz: Value): Value[] {
    return this.slots >= 3 ? [dx, dy, dz] : [dx, dy];
  }
}
