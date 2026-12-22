// Ordinary calls for the exported functions that no swapped module's own tests reach, so the no-panic check damages
// them too (setup.ts fuzzes whatever a test file called). Values are plausible, not meaningful: what each function
// answers is checked against the TypeScript by the golden data.
import { expect, it } from 'vitest';
import * as wasm from '../bridge/wasm';
import { probe } from './harness';

const f = (...v: number[]) => Float64Array.from(v);
const i = (...v: number[]) => Int32Array.from(v);
const u = (...v: number[]) => Uint32Array.from(v);
const ring = Float64Array.from({ length: 24 }, (_, k) => (k % 2 ? 40 + 15 * Math.sin(k - 1) : 50 + 30 * Math.cos(k)));
const line = f(0, 0, 1, 2, 2, 3, 3, 7, 4, 8);
const block = Float64Array.from({ length: 25 }, (_, k) => (3 + Math.floor(k / 5)) * 40 + 4 + (k % 5));
const offsets = Float64Array.from({ length: 50 }, (_, k) => (k % 2 ? Math.floor(k / 10) : Math.floor(k / 2) % 5) - 2);
const axes = { toData: (x: number, y: number) => f(x / 10, 5 - y / 10), toPixel: (x: number, y: number) => f(x * 10, 50 - y * 10) };
const map = { map: (x: number, y: number) => f(x / 10, 5 - y / 10) };
const yes = { test: () => true };
const slots = ['value', 'Y error upper', 'Y error lower'];

const CALLS: Record<string, unknown[]> = {
  bandCoordinateForParam: [0.4, f(0, 0.25, 0.5, 1)],
  checkColorScaleValues: [1, 10, true],
  checkStripGeometry: [0, 0, 100, 0],
  circleFitResidual: [ring, 50, 40, 20],
  errorSeriesBase: ['Series 1 (upper)', 'upper'],
  errorTailNames: [slots],
  evalSpline: [f(0, 1, 4, 9), f(0, 2, 2, 0), 1.5],
  extentRead: ['x', 1, f(5, 5, 4, 2, 4, 4, 6, 6, 4), i(1, 2, 3, 4)],
  fitCircle: [ring],
  fitEllipse: [ring],
  fitMarkers: [block, 40, u(25), offsets],
  fitModelDomain: ['gaussian', 1, 2],
  fitNaturalSpline: [f(0, 1, 4, 9)],
  freeAxisFor: ['upper'],
  getFitPoints: [line, true, u(2, 3), i(0, 1, 2, -1, 4), map],
  getGeometryPoints: [line, true, u(2, 3), i(0, 1, 2, -1, 4), map],
  hasVariation: [3, 5, 2],
  isPositionOnKey: [0.5],
  matMultVec2x2: [f(1, 2), f(1, 2, 3, 4)],
  nearestNeighbourOrder: [line],
  ownSlotCount: [slots],
  percentileOfSorted: [f(1, 2, 3, 4), 0.5],
  resolutionAtData: [axes, f(1, 2)],
  rounderScalarAt: [axes, false, 1.23456, f(1, 2), 0],
  samplePixelRgb: [new Uint8Array(400).fill(90), 10, 10, 4, 4],
  sqDist2d: [0, 0, 3, 4],
  withDetectedBars: [2, f(1, 1, 9, 30, 0.9, 12, 1, 20, 40, 0.8), yes, yes],
};

for (const [name, args] of Object.entries(CALLS)) {
  it(name, () => {
    const real = (wasm as unknown as Record<string, (...a: never[]) => unknown>)[name]!;
    expect(() => probe(name, real)(...(args as never[]))).not.toThrow();
  });
}
