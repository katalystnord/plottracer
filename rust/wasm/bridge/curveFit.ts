/**
 * algorithms/curveFit.ts with its work done by plottracer-core (algorithms::curve_fit). Same exports and types;
 * the rustSwap plugin puts this file in the module's place.
 */
import type { Dataset } from '../../../core/dataset';
import type { AnyAxes } from '../../../core/plotData';
import type { FitStats, Point2D } from '../../../algorithms/curveFit';
import { datasetSeam, flatPoints, pixelToDataMap, pointsOf } from './marshal';
import * as w from './wasm';

export type { FitStats, Point2D } from '../../../algorithms/curveFit';

export const CURVE_FIT_MAX_DEGREE = 9;

export function solveLinearSystem(A: number[][], b: number[]): number[] {
  const cols = A[0]?.length ?? 0;
  return Array.from(w.solveLinearSystem(Float64Array.from(A.flat()), cols, Float64Array.from(b)));
}

export function fitPolynomial(points: Point2D[], degree: number): number[] {
  return Array.from(w.fitPolynomial(flatPoints(points), degree));
}

export function evaluatePolynomial(coefficients: number[], x: number): number {
  return w.evaluatePolynomial(Float64Array.from(coefficients), x);
}

export function hasVariation(ssTot: number, n: number, meanY: number): boolean {
  return w.hasVariation(ssTot, n, meanY);
}

export function computeFitStats(points: Point2D[], coefficients: number[]): FitStats {
  const [r2, rms] = w.computeFitStats(flatPoints(points), Float64Array.from(coefficients));
  return Number.isNaN(r2) ? { rms: rms! } : { rSquared: r2!, rms: rms! };
}

export function getFitPoints(dataset: Dataset, axes: AnyAxes): Point2D[] {
  const s = datasetSeam(dataset);
  return pointsOf(w.getFitPoints(s.pixels, s.hasSlots, s.lengths, s.entries, pixelToDataMap(axes)));
}

export function formatPolynomial(coefficients: number[]): string {
  return w.formatPolynomial(Float64Array.from(coefficients));
}
