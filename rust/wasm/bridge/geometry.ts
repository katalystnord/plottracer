/**
 * algorithms/geometry.ts with its work done by plottracer-core (algorithms::geometry). Same exports and types;
 * the rustSwap plugin puts this file in the module's place.
 */
import type { Dataset } from '../../../core/dataset';
import type { AnyAxes } from '../../../core/plotData';
import type { GeometryPerPoint, GeometryResult, NaturalSpline, Point2D, SplineEval } from '../../../algorithms/geometry';
import { datasetSeam, flatPoints, pixelToDataMap, pointsOf } from './marshal';
import * as w from './wasm';

export type { GeometryPerPoint, GeometryResult, NaturalSpline, Point2D, SplineEval } from '../../../algorithms/geometry';

export const GEOMETRY_ARC_SUBSTEPS = 10;

export function fitNaturalSpline(values: number[]): NaturalSpline {
  return { values, M: Array.from(w.fitNaturalSpline(Float64Array.from(values))) };
}

export function evalSpline(spline: NaturalSpline, t: number): SplineEval {
  const [value, d1, d2] = w.evalSpline(Float64Array.from(spline.values), Float64Array.from(spline.M), t);
  return { value: value!, d1: d1!, d2: d2! };
}

export function getGeometryPoints(dataset: Dataset, axes: AnyAxes): Point2D[] {
  const s = datasetSeam(dataset);
  return pointsOf(w.getGeometryPoints(s.pixels, s.hasSlots, s.lengths, s.entries, pixelToDataMap(axes)));
}

export function computeGeometry(points: Point2D[], closed: boolean): GeometryResult | null {
  const r = w.computeGeometry(flatPoints(points), closed);
  if (r.length === 0) return null;
  const perPoint: GeometryPerPoint[] = [];
  for (let o = 5; o < r.length; o += 4) {
    perPoint.push({ x: r[o]!, y: r[o + 1]!, cumulativeLength: r[o + 2]!, curvature: r[o + 3]! });
  }
  return {
    arcLength: r[0]!,
    area: r[1]!,
    areaLabel: r[2] === 1 ? 'Enclosed area' : 'Area under curve',
    perPoint,
    maxCurvature: { value: r[3]!, index: r[4]! },
  };
}

export function pointInPolygon(pt: Point2D, polygon: readonly Point2D[]): boolean {
  return w.pointInPolygon(pt.x, pt.y, flatPoints(polygon));
}
