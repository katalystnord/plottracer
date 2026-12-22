import { test } from 'vitest';
import { binFromCorners, binsFromCorners, type BinCorner } from '../../../algorithms/histogram';
import { Golden, rng } from './_golden';

test('golden: algorithms/histogram', () => {
  const g = new Golden('histogram');
  const r = rng(111);
  const ri = (n: number) => Math.floor(r() * n);
  const special = [NaN, Infinity, -Infinity, 0, -0];
  const v = () => (r() < 0.08 ? special[ri(special.length)]! : (r() - 0.3) * 10 ** ri(5));
  const corner = (): BinCorner => ({ x: v(), y: v() });
  for (let i = 0; i < 300; i++) {
    const a = corner(), b = r() < 0.1 ? { ...a } : corner();
    g.add('binFromCorners', [a, b], () => binFromCorners(a, b));
  }
  for (let i = 0; i < 120; i++) {
    const tuples = Array.from({ length: ri(6) }, () =>
      Array.from({ length: ri(4) }, () => (r() < 0.2 ? null : corner())));
    g.add('binsFromCorners', [tuples], () => binsFromCorners(tuples));
  }
  g.write();
});
