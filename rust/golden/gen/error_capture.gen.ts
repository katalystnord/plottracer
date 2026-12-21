import { test } from 'vitest';
import {
  roleFromDrag, oppositeRole, capFreeDirection, freeAxisFor, constrainCap, mirrorCap, nearestPixel, errorSeriesName,
  errorSeriesBase, type DataPixelMapping,
} from '../../../algorithms/errorCapture';
import { ERROR_ROLES, type ErrorRole } from '../../../algorithms/errorBar';
import { Golden, rng } from './_golden';

/** Test axes, rebuilt identically in tests/error_capture.rs: an affine map (rotated calibration), a log y, a stub
 * dataToPixel returning (0, 0), a 1-D (Bar) axes, and one whose pixelToData is not finite. */
export type AxesSpec = { kind: 'affine' | 'logy' | 'stub' | 'oneD' | 'nan'; a: number; b: number; c: number; d: number; e: number; f: number };
export function makeAxes(s: AxesSpec): DataPixelMapping {
  // data = M * pixel + t with M = [[a, b], [c, d]], t = (e, f); its inverse for dataToPixel
  const det = s.a * s.d - s.b * s.c;
  const inv = (u: number, v: number) => ({ x: (s.d * (u - s.e) - s.b * (v - s.f)) / det, y: (-s.c * (u - s.e) + s.a * (v - s.f)) / det });
  switch (s.kind) {
    case 'affine':
      return { pixelToData: (x, y) => [s.a * x + s.b * y + s.e, s.c * x + s.d * y + s.f], dataToPixel: inv };
    case 'logy':
      return {
        pixelToData: (x, y) => [s.a * x + s.e, Math.pow(10, s.d * y + s.f)],
        dataToPixel: (u, v) => ({ x: (u - s.e) / s.a, y: (Math.log10(v) - s.f) / s.d }),
      };
    case 'stub':
      return { pixelToData: (x, y) => [s.a * x + s.e, s.d * y + s.f], dataToPixel: () => ({ x: 0, y: 0 }) };
    case 'oneD':
      return { pixelToData: (x, y) => [s.c * x + s.d * y + s.f], dataToPixel: (u) => ({ x: s.a * u + s.e, y: s.b * u + s.e }) };
    case 'nan':
      return { pixelToData: () => [NaN, 1], dataToPixel: () => ({ x: 1, y: 1 }) };
  }
}

test('golden: algorithms/error_capture', () => {
  const g = new Golden('error_capture');
  const r = rng(13);
  const special = [0, -0, 1, -1, NaN, Infinity, -Infinity, 0.5];
  const num = () => (r() < 0.1 ? special[Math.floor(r() * special.length)]! : Math.round((r() - 0.5) * 400) / (r() < 0.5 ? 1 : 8));
  const pt = () => ({ x: num(), y: num() });
  const role = (): ErrorRole => ERROR_ROLES[Math.floor(r() * 4)]!;
  for (const ro of ERROR_ROLES) {
    g.add('oppositeRole', [ro], () => oppositeRole(ro));
    g.add('freeAxisFor', [ro], () => freeAxisFor(ro));
  }
  for (const [dx, dy] of [[0, 0], [3, -3], [-3, 3], [3, 3], [-3, -3], [5, 1], [-5, 1], [1, -5], [1, 5], [0, -0]]) {
    g.add('roleFromDrag', [{ x: 10, y: 10 }, { x: 10 + dx!, y: 10 + dy! }], () => roleFromDrag({ x: 10, y: 10 }, { x: 10 + dx!, y: 10 + dy! }));
  }
  for (let i = 0; i < 300; i++) {
    const a = pt(), b = pt();
    g.add('roleFromDrag', [a, b], () => roleFromDrag(a, b));
    g.add('mirrorCap', [a, b], () => mirrorCap(a, b));
    const dir = r() < 0.2 ? null : (() => { const t = r() * 2 * Math.PI; return { x: Math.cos(t), y: Math.sin(t) }; })();
    g.add('constrainCap', [a, b, dir], () => constrainCap(a, b, dir));
  }
  const kinds: AxesSpec['kind'][] = ['affine', 'logy', 'stub', 'oneD', 'nan'];
  for (let i = 0; i < 400; i++) {
    const kind = kinds[Math.floor(r() * kinds.length)]!;
    const ang = r() < 0.4 ? 0 : (r() - 0.5) * 0.3;
    const sx = 0.01 + r(), sy = -(0.01 + r());
    const spec: AxesSpec = kind === 'logy'
      ? { kind, a: sx, b: 0, c: 0, d: -0.002 - r() * 0.01, e: r() * 10, f: (r() - 0.5) * 4 }
      : r() < 0.05
        ? { kind, a: 0, b: 0, c: 0, d: 0, e: 0, f: 0 }
        : { kind, a: sx * Math.cos(ang), b: -sy * Math.sin(ang), c: sx * Math.sin(ang), d: sy * Math.cos(ang), e: (r() - 0.5) * 100, f: (r() - 0.5) * 100 };
    const datum = { x: Math.round(r() * 800), y: Math.round(r() * 600) };
    const ro = role();
    g.add('capFreeDirection', [spec, datum, ro], () => capFreeDirection(makeAxes(spec), datum, ro));
  }
  for (let i = 0; i < 200; i++) {
    const cands = Array.from({ length: Math.floor(r() * 7) }, () => ({ x: Math.round(r() * 50), y: Math.round(r() * 50) }));
    const p = { x: Math.round(r() * 50), y: Math.round(r() * 50) };
    const max = r() < 0.2 ? Infinity : r() * 30;
    const skip = cands.map(() => r() < 0.3);
    const useSkip = r() < 0.5;
    g.add('nearestPixel', [cands, p, max, useSkip ? skip : null], () => nearestPixel(cands, p, max, useSkip ? (k) => skip[k]! : undefined));
  }
  const names = ['SD', '  SD  ', '', '95% CI', 'SD upper', ' SD upper ', 'SD  upper', 'SDupper', 'upper', ' upper', 'SD lower', 'Mean SD left', 'x right'];
  for (const n of names) for (const ro of ERROR_ROLES) {
    g.add('errorSeriesName', [n, ro], () => errorSeriesName(n, ro));
    g.add('errorSeriesBase', [n, ro], () => errorSeriesBase(n, ro));
  }
  g.write();
});
