import { test } from 'vitest';
import {
  taninverse, sqDist2d, dist2d, mat, getCircleFrom3Pts, fitCircle, fitEllipse, circleFitResidual,
  normalizeAngleDeg, sineBetween, type Vec2, type Mat2x2,
} from '../../../core/mathFunctions';
import { Golden, rng } from './_golden';

/** JSON loses the sign of zero, which taninverse depends on: inputs carry -0 as the string "-0". */
const nz = (v: unknown): unknown =>
  Object.is(v, -0) ? '-0' : Array.isArray(v) ? v.map(nz) : v;

/** The IEEE bit pattern as 16 hex digits: exact whatever JSON reader the replay uses. */
const bits = (x: number): string => {
  const dv = new DataView(new ArrayBuffer(8));
  dv.setFloat64(0, x);
  return dv.getBigUint64(0).toString(16).padStart(16, '0');
};

test('golden: model/math_functions', () => {
  const g = new Golden('math_functions');
  const r = rng(101);
  const special = [0, -0, 1, -1, 0.5, -0.5, 1e-300, -1e-300, 1e300, NaN, Infinity, -Infinity, 360, -360, 720, 2 * Math.PI];
  const num = () => (r() < 0.3 ? special[Math.floor(r() * special.length)]! : (r() - 0.5) * 10 ** Math.floor(r() * 10 - 3));
  const px = () => (r() < 0.1 ? special[Math.floor(r() * special.length)]! : Math.round(r() * 2000 * 4) / 4 - 200);

  for (let i = 0; i < 300; i++) {
    const y = num(), x = num();
    g.add('taninverse', nz([y, x]), () => taninverse(y, x));
  }
  // The signed-zero cases the polar axes rely on.
  for (const [y, x] of [[0, -1], [-0, -1], [0, 1], [-0, 1], [0, 0], [-0, 0], [0, -0], [-0, -0], [1e-17, -1], [-1e-17, 1]]) {
    g.add('taninverse', nz([y, x]), () => taninverse(y!, x!));
  }
  for (let i = 0; i < 150; i++) {
    const a = [num(), num(), num(), num()];
    g.add('sqDist2d', a, () => sqDist2d(a[0]!, a[1]!, a[2]!, a[3]!));
    g.add('dist2d', a, () => dist2d(a[0]!, a[1]!, a[2]!, a[3]!));
  }
  for (let i = 0; i < 150; i++) {
    const m = [num(), num(), num(), num()] as Mat2x2;
    const n = [num(), num(), num(), num()] as Mat2x2;
    const v = [num(), num()] as Vec2;
    g.add('det2x2', [m], () => mat.det2x2(m));
    g.add('inv2x2', [m], () => mat.inv2x2(m));
    g.add('mult2x2', [m, n], () => mat.mult2x2(m, n));
    g.add('mult2x2Vec', [m, v], () => mat.mult2x2Vec(m, v));
    g.add('multVec2x2', [v, m], () => mat.multVec2x2(v, m));
  }
  // Circles: points on a noisy circle, collinear sets, duplicates, too few.
  for (let i = 0; i < 200; i++) {
    const n = Math.floor(r() * 9);
    const cx = px(), cy = px(), rad = r() < 0.1 ? 0 : 1 + r() * 400;
    const noise = r() < 0.5 ? 0 : r() * 5;
    const kind = r();
    const pts: Vec2[] = [];
    for (let k = 0; k < n; k++) {
      if (kind < 0.1) pts.push([cx + k * 10, cy + k * 5]);
      else if (kind < 0.15) pts.push([cx, cy]);
      else if (kind < 0.2) pts.push([px(), px()]);
      else {
        const t = r() * 2 * Math.PI;
        pts.push([cx + rad * Math.cos(t) + (r() - 0.5) * noise, cy + rad * Math.sin(t) + (r() - 0.5) * noise]);
      }
    }
    if (n >= 3) g.add('getCircleFrom3Pts', [pts.slice(0, 3)], () => getCircleFrom3Pts([pts[0]!, pts[1]!, pts[2]!]));
    g.add('fitCircle', [pts], () => fitCircle(pts));
    const c = fitCircle(pts) ?? { x0: cx, y0: cy, radius: rad };
    g.add('circleFitResidual', [pts, c], () => circleFitResidual(pts, c));
  }
  // Ellipses: rotated and squashed, plus degenerate sets.
  for (let i = 0; i < 200; i++) {
    const n = 3 + Math.floor(r() * 10);
    const cx = px(), cy = px();
    const a = 5 + r() * 300, b = r() < 0.1 ? 0 : 5 + r() * 300, rot = r() * Math.PI * 2;
    const noise = r() < 0.5 ? 0 : r() * 3;
    const kind = r();
    const pts: Vec2[] = [];
    for (let k = 0; k < n; k++) {
      if (kind < 0.08) pts.push([cx + k, cy + 2 * k]);
      else if (kind < 0.12) pts.push([cx, cy]);
      else {
        const t = r() * 2 * Math.PI;
        const ex = a * Math.cos(t), ey = b * Math.sin(t);
        pts.push([
          cx + ex * Math.cos(rot) - ey * Math.sin(rot) + (r() - 0.5) * noise,
          cy + ex * Math.sin(rot) + ey * Math.cos(rot) + (r() - 0.5) * noise,
        ]);
      }
    }
    g.add('fitEllipse', [pts], () => fitEllipse(pts));
  }
  for (let i = 0; i < 200; i++) {
    const a = r() < 0.5 ? num() : (r() - 0.5) * 2000;
    g.add('normalizeAngleDeg', nz([a]), () => normalizeAngleDeg(a));
  }
  for (const a of [-0, 0, -1e-15, -1e-14, -360, 360, 720, -720.5, 359.99999999999994]) {
    g.add('normalizeAngleDeg', nz([a]), () => normalizeAngleDeg(a));
  }
  for (let i = 0; i < 200; i++) {
    const a = [num(), num(), num(), num()];
    if (r() < 0.2) { a[2] = a[0]! * 3; a[3] = a[1]! * 3; }
    g.add('sineBetween', a, () => sineBetween(a[0]!, a[1]!, a[2]!, a[3]!));
  }

  // The JavaScript semantics the Rust reproduces in `math_functions::js`, checked against the engine itself.
  // Numbers here are bit patterns, so the check is exact to the last bit.
  for (let i = 0; i < 300; i++) {
    const a = r() < 0.5 ? num() : (r() - 0.5) * 10 ** Math.floor(r() * 30 - 15), b = num();
    g.add('js.hypot', [bits(a), bits(b)], () => bits(Math.hypot(a, b)));
    const x = r() < 0.3 ? Math.floor(r() * 20 - 10) + 0.5 : a;
    g.add('js.round', [bits(x)], () => bits(Math.round(x)));
    g.add('js.numberToString', [bits(a)], () => String(a));
  }
  for (const a of [1e21, 1e-7, 1.5e-7, 123456789012345680000, 0.000001, 1e-6, 5e-324, 1.7976931348623157e308, 0.1, 100, 1.25e25, -2.5e-9, -0, -0.4, 0.49999999999999994, -0.5, 4503599627370495.5]) {
    g.add('js.numberToString', [bits(a)], () => String(a));
    g.add('js.round', [bits(a)], () => bits(Math.round(a)));
  }
  const texts = [
    '', ' ', '  42  ', '42', '-5', '+5', '1e3', '1E3', '1e', '1e+', '.5', '5.', '.', '-.5', '+.5', '0x1A', '0X1a', '-0x10',
    '0b101', '0o17', '0x', '1_000', '1,000', 'Infinity', '-Infinity', '+Infinity', 'infinity', 'inf', 'NaN', 'nan',
    '12abc', 'abc', '1.2.3', '\u00a042\u00a0', '\ufeff7', '\u008542', '\u2003 3 \u3000', '\n1\r\n', '1e400', '-1e400',
    '00012', '-0', '0.0000001', '1.5e-7xyz', '  -3.25e2kg', 'Infinityx', '-Infinity5', '--5', '+-5', '5e-3.2',
    '123456789012345678901234567890', '0x123456789abcdef0123456789abcdef01', '1 2', '\t-7\t', 'e5', '5 kg',
    '1.4811985441522801', '106.22035866259989', '2.2250738585072011e-308', '0.1e-400', '9007199254740993',
  ];
  for (const t of texts) {
    g.add('js.stringToNumber', [t], () => bits(Number(t)));
    g.add('js.parseFloat', [t], () => bits(parseFloat(t)));
    g.add('js.trim', [t], () => t.trim());
  }
  g.write();
});
