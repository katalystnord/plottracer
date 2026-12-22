/**
 * core/bandedAxis.ts with its work done by plottracer-core (model::banded_axis). Same exports and types; the
 * rustSwap plugin puts this file in the module's place. A BandedAxis holds a Rust one; what it hands back
 * (edges, tick params, points) is a fresh copy each call rather than its own stored array.
 */
import type { CategoryAxisPoint, CategoryClicks, TickConvention } from '../../../core/bandedAxis';
import * as w from './wasm';

export type { CategoryAxisPoint, CategoryClicks, TickConvention } from '../../../core/bandedAxis';

type Edges = readonly [CategoryAxisPoint, CategoryAxisPoint];

function pointsOf(flat: ArrayLike<number>): CategoryAxisPoint[] {
  const out: CategoryAxisPoint[] = [];
  for (let i = 0; i + 1 < flat.length; i += 2) out.push({ x: flat[i]!, y: flat[i + 1]! });
  return out;
}

const edgesIn = (e: Edges): Float64Array => new Float64Array([e[0].x, e[0].y, e[1].x, e[1].y]);
const nul = <T>(v: T | undefined): T | null => (v === undefined ? null : v);

export function tickCountFor(convention: TickConvention, categoryCount: number): number {
  return w.tickCountFor(convention, categoryCount);
}

export function generateTickParams(convention: TickConvention, categoryCount: number): number[] {
  return Array.from(w.generateTickParams(convention, categoryCount));
}

export function dividerParamsFrom(convention: TickConvention, tickParams: readonly number[]): number[] {
  return Array.from(w.dividerParamsFrom(convention, Float64Array.from(tickParams)));
}

export function edgesFromClicks(
  a: CategoryAxisPoint,
  b: CategoryAxisPoint,
  count: number,
  convention: TickConvention,
  clicked: CategoryClicks,
): [CategoryAxisPoint, CategoryAxisPoint] {
  const [p, q] = pointsOf(w.edgesFromClicks(a.x, a.y, b.x, b.y, count, convention, clicked));
  return [p!, q!];
}

export function bandIndexForParam(t: number, dividers: readonly number[]): number | null {
  return nul(w.bandIndexForParam(t, Float64Array.from(dividers)));
}

export function bandCoordinateForParam(t: number, dividers: readonly number[]): number | null {
  return nul(w.bandCoordinateForParam(t, Float64Array.from(dividers)));
}

export function bandIndexIn(dividers: readonly number[], v: number, outside: 'clamp' | 'refuse'): number | null {
  return nul(w.bandIndexIn(Float64Array.from(dividers), v, outside === 'refuse'));
}

export function paramOfSpan(v: number, from: number, to: number): number {
  return w.paramOfSpan(v, from, to);
}

export function valueOfSpan(t: number, from: number, to: number): number {
  return w.valueOfSpan(t, from, to);
}

export function pointAtParam(edges: Edges, t: number): CategoryAxisPoint {
  return pointsOf(w.pointAtParam(edgesIn(edges), t))[0]!;
}

export function paramAtPoint(edges: Edges, point: CategoryAxisPoint): number {
  return w.paramAtPoint(edgesIn(edges), point.x, point.y);
}

/** A point the TypeScript would refuse as unusable (absent) crosses as NaN, which the core refuses the same way. */
const px = (p: CategoryAxisPoint | undefined): number => (p ? p.x : NaN);
const py = (p: CategoryAxisPoint | undefined): number => (p ? p.y : NaN);

export class BandedAxis {
  private readonly inner = new w.BandedAxis();

  setEdges(a: CategoryAxisPoint, b: CategoryAxisPoint): boolean {
    return this.inner.setEdges(px(a), py(a), px(b), py(b));
  }

  moveEdges(a: CategoryAxisPoint, b: CategoryAxisPoint): boolean {
    return this.inner.moveEdges(px(a), py(a), px(b), py(b));
  }

  getEdges(): readonly [CategoryAxisPoint, CategoryAxisPoint] | null {
    const e = this.inner.getEdges();
    if (!e) return null;
    const [a, b] = pointsOf(e);
    return [a!, b!];
  }

  hasGeometry(): boolean {
    return this.inner.hasGeometry();
  }

  getConvention(): TickConvention {
    return this.inner.getConvention() as TickConvention;
  }

  setConvention(convention: TickConvention): boolean {
    return this.inner.setConvention(String(convention));
  }

  getCount(): number {
    return this.inner.getCount();
  }

  clearBands(): void {
    this.inner.clearBands();
  }

  setCount(count: number): boolean {
    return this.inner.setCount(count);
  }

  regenerate(): boolean {
    return this.inner.regenerate();
  }

  restoreTickParams(params: readonly number[], adjusted = false): boolean {
    // the TypeScript refuses a non-array; NaN entries make the core refuse it the same way
    return this.inner.restoreTickParams(Array.isArray(params) ? Float64Array.from(params) : new Float64Array([NaN]), adjusted);
  }

  ticksAreStale(): boolean {
    return this.inner.ticksAreStale();
  }

  getTickParams(): readonly number[] {
    return Array.from(this.inner.getTickParams());
  }

  getTickPoints(): CategoryAxisPoint[] {
    return pointsOf(this.inner.getTickPoints());
  }

  getDividerParams(): number[] {
    return Array.from(this.inner.getDividerParams());
  }

  getDividerPoints(): CategoryAxisPoint[] {
    return pointsOf(this.inner.getDividerPoints());
  }

  hasAdjustments(): boolean {
    return this.inner.hasAdjustments();
  }

  moveTick(index: number, point: CategoryAxisPoint): boolean {
    return this.inner.moveTick(index, px(point), py(point));
  }

  bandIndexAt(point: CategoryAxisPoint): number | null {
    return nul(this.inner.bandIndexAt(px(point), py(point)));
  }

  bandCoordinateAt(point: CategoryAxisPoint): number | null {
    return nul(this.inner.bandCoordinateAt(px(point), py(point)));
  }
}
