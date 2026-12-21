import { test } from 'vitest';
import { logEndpointsUsable, logPositiveEndpointsUsable } from '../../../core/axes/logScale';
import { Golden, rng } from './_golden';

test('golden: model/axes/log_scale', () => {
  const g = new Golden('log_scale');
  const r = rng(1);
  const special = [0, -0, 1, -1, 1e-300, -1e-300, NaN, Infinity, -Infinity, null, undefined, 1e308, -5];
  const pick = () => (r() < 0.4 ? special[Math.floor(r() * special.length)] : (r() - 0.5) * 10 ** Math.floor(r() * 12 - 6));
  for (let i = 0; i < 400; i++) {
    const a = pick(), b = pick();
    g.add('logEndpointsUsable', [a, b], () => logEndpointsUsable(a, b));
    g.add('logPositiveEndpointsUsable', [a, b], () => logPositiveEndpointsUsable(a, b));
  }
  g.write();
});
