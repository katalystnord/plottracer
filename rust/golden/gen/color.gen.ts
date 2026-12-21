import { test } from 'vitest';
import { Color } from '../../../core/color';
import { Golden, rng } from './_golden';

test('golden: model/color', () => {
  const g = new Golden('color');
  const r = rng(11);
  const special: unknown[] = [0, -0, 255, 200, 1, -1, 0.5, 127.5, NaN, Infinity, -Infinity, null, undefined, 1e21, 1e-7, 123456789012345680000, 1.5e-300, 3.14159, -42.125];
  const num = () => {
    const k = r();
    if (k < 0.45) return special[Math.floor(r() * special.length)];
    if (k < 0.7) return Math.floor(r() * 256);
    return (r() - 0.5) * 10 ** Math.floor(r() * 50 - 25);
  };
  // Numbers travel as JavaScript's own text: serde_json's default float parser can be one ulp off, and these cases
  // compare number TEXT exactly.
  const S = (x: unknown) => (typeof x === 'number' ? (Object.is(x, -0) ? '-0' : String(x)) : x);
  const state = (c: Color) => ({ rgb: c.toRGBString(), rgba: c.toRGBAString(), serialize: c.serialize(), getRGB: c.getRGB() });
  for (let i = 0; i < 300; i++) {
    const n = Math.floor(r() * 5);
    const args = Array.from({ length: n }, num);
    g.add('construct', args.map(S), () => state(new (Color as any)(...args)));
    const len = Math.floor(r() * 6);
    const data = Array.from({ length: len }, num);
    g.add('constructThenDeserialize', { args: args.map(S), data: data.map(S) }, () => {
      const c = new (Color as any)(...args) as Color;
      c.deserialize(data as any);
      return state(c);
    });
  }
  // JavaScript's number text, across the plain/exponent boundaries
  const nums = [1e21, 1e20, 123456789012345678901, 1e-6, 1e-7, 0.000001234, 0.0000001234, 1.5e300, 5e-324, 1.7976931348623157e308, 0.1, 0.30000000000000004, 100, 1234.5678, -0.0005, 2 ** 53, 2 ** 70];
  for (let i = 0; i < 300; i++) nums.push((r() - 0.5) * 10 ** Math.floor(r() * 60 - 30));
  // Quarter values near 1e15 sit exactly halfway between two 17-digit forms: JavaScript breaks the tie to even.
  for (let i = 0; i < 100; i++) nums.push(Math.floor(2 ** 52 + r() * 2 ** 52) / 4);
  for (const x of nums) g.add('String', [S(x)], () => String(x));
  g.write();
});
