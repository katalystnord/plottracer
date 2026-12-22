/**
 * core/categoryAxis.ts with its work done by plottracer-core (model::category_axis). Same exports and types; the
 * rustSwap plugin puts this file in the module's place. Each CategoryAxis holds a Rust one; what it hands back
 * (categories, edges, ticks) is a fresh copy per call, where the TypeScript hands back its own stored array.
 */
import type { CategoryAxisPoint, CategoryClicks, TickConvention } from '../../../core/bandedAxis';
import * as w from './wasm';

export {
  bandIndexForParam,
  dividerParamsFrom,
  generateTickParams,
  paramAtPoint,
  pointAtParam,
  tickCountFor,
} from './bandedAxis';
export type { CategoryAxisPoint, CategoryClicks, TickConvention } from '../../../core/bandedAxis';

function pointsOf(flat: ArrayLike<number>): CategoryAxisPoint[] {
  const out: CategoryAxisPoint[] = [];
  for (let i = 0; i + 1 < flat.length; i += 2) out.push({ x: flat[i]!, y: flat[i + 1]! });
  return out;
}

const nul = <T>(v: T | undefined): T | null => (v === undefined ? null : v);
/** An absent point crosses as NaN, which the core refuses as the TypeScript refuses an unusable one. */
const px = (p: CategoryAxisPoint | undefined): number => (p ? p.x : NaN);
const py = (p: CategoryAxisPoint | undefined): number => (p ? p.y : NaN);

export class CategoryAxis {
  name = 'Category';
  private readonly inner = new w.CategoryAxis();

  addCategory(name: string): number {
    return this.inner.addCategory(name);
  }

  renameCategory(index: number, newName: string): boolean {
    return this.inner.renameCategory(index, newName);
  }

  getCategories(): readonly string[] {
    return this.inner.getCategories();
  }

  getCategoryCount(): number {
    return this.inner.getCategoryCount();
  }

  getCategoryIndex(name: string): number {
    return this.inner.getCategoryIndex(name);
  }

  reorderCategories(order: readonly number[]): boolean {
    return this.inner.reorderCategories(Float64Array.from(order));
  }

  removeCategory(index: number): boolean {
    return this.inner.removeCategory(index);
  }

  setAxisEdges(a: CategoryAxisPoint, b: CategoryAxisPoint): boolean {
    return this.inner.setAxisEdges(px(a), py(a), px(b), py(b));
  }

  getAxisEdges(): readonly [CategoryAxisPoint, CategoryAxisPoint] | null {
    const e = this.inner.getAxisEdges();
    if (!e) return null;
    const [a, b] = pointsOf(e);
    return [a!, b!];
  }

  hasGeometry(): boolean {
    return this.inner.hasGeometry();
  }

  markCategories(): void {
    this.inner.markCategories();
  }

  categoriesMarked(): boolean {
    return this.inner.categoriesMarked();
  }

  getClicked(): CategoryClicks {
    return this.inner.getClicked() as CategoryClicks;
  }

  setClicked(clicked: CategoryClicks): void {
    this.inner.setClicked(clicked);
  }

  getConvention(): TickConvention {
    return this.inner.getConvention() as TickConvention;
  }

  setConvention(convention: TickConvention): boolean {
    return this.inner.setConvention(String(convention));
  }

  setCategoryCount(count: number): boolean {
    return this.inner.setCategoryCount(count);
  }

  regenerateTicks(): boolean {
    return this.inner.regenerateTicks();
  }

  restoreTickParams(params: readonly number[], adjusted = false): boolean {
    // the TypeScript refuses a non-array; a NaN entry makes the core refuse it the same way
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

  hasDeclaredCount(): boolean {
    return this.inner.hasDeclaredCount();
  }

  markCountDeclared(): void {
    this.inner.markCountDeclared();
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
