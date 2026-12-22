/**
 * algorithms/nonlinearFit.ts with its work done by plottracer-core (algorithms::nonlinear_fit). Same exports and
 * types; the rustSwap plugin puts this file in the module's place. A model is the core's, named by its id; its
 * methods call the Rust.
 */
import type { Point2D } from '../../../algorithms/curveFit';
import type { FitModel, FitModelId, FitModelOutcome, NonlinearFitResult } from '../../../algorithms/nonlinearFit';
import { flatPoints } from './marshal';
import * as w from './wasm';

export type { FitModel, FitModelId, FitModelOutcome, NonlinearFitResult } from '../../../algorithms/nonlinearFit';

function modelOf(id: FitModelId): FitModel {
  const [label, form, requires, domainRequires] = w.fitModelText(id);
  const model: FitModel = {
    id,
    label: label!,
    form: form!,
    paramNames: w.fitModelParamNames(id),
    evaluate: (params, x) => w.fitModelEvaluate(id, Float64Array.from(params), x),
    initialGuess: (points) => {
      const g = w.fitModelInitialGuess(id, flatPoints(points));
      return g ? Array.from(g) : null;
    },
    requires: requires!,
    formatEquation: (params) => w.fitModelFormatEquation(id, Float64Array.from(params)),
  };
  if (w.fitModelHasDomain(id)) model.domain = (p) => w.fitModelDomain(id, p.x, p.y);
  if (domainRequires !== undefined) model.domainRequires = domainRequires;
  return model;
}

export const FIT_MODELS: readonly FitModel[] = w.fitModelIds().map((id) => modelOf(id as FitModelId));

export function findFitModel(id: string): FitModel | null {
  return FIT_MODELS.find((m) => m.id === id) ?? null;
}

export function levenbergMarquardt(
  model: FitModel,
  points: readonly Point2D[],
  start: readonly number[],
  opts: { maxIterations?: number; tolerance?: number } = {},
): NonlinearFitResult | null {
  const r = w.levenbergMarquardt(model.id, flatPoints(points), Float64Array.from(start), opts.maxIterations ?? 200, opts.tolerance ?? 1e-10);
  if (!r) return null;
  return { params: Array.from(r.subarray(3)), converged: r[0] === 1, iterations: r[1]!, sse: r[2]! };
}

export function modelFitStats(model: FitModel, params: readonly number[], points: readonly Point2D[]): { rSquared?: number; rms: number } {
  const [has, r2, rms] = w.modelFitStats(model.id, Float64Array.from(params), flatPoints(points));
  return has === 1 ? { rSquared: r2!, rms: rms! } : { rms: rms! };
}

export function fitModel(model: FitModel, points: readonly Point2D[]): FitModelOutcome | { error: string } {
  const o = w.fitModel(model.id, flatPoints(points));
  const error = o.error;
  const n = o.numbers;
  const equation = o.equation;
  o.free();
  if (error !== undefined) return { error };
  return {
    params: Array.from(n.subarray(5)),
    ...(n[0] === 1 ? { rSquared: n[1]! } : {}),
    rms: n[2]!,
    converged: n[3] === 1,
    iterations: n[4]!,
    equation,
  };
}
