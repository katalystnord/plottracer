import { test } from 'vitest';
import { matchCapToDatum, resolveErrorBars, ERROR_ROLES, type ErrorRole, type ErrorBarCorner } from '../../../algorithms/errorBar';
import { Golden, rng } from './_golden';

test('golden: algorithms/error_bar', () => {
  const g = new Golden('error_bar');
  const r = rng(11);
  const special = [0, -0, 1, -1, NaN, Infinity, -Infinity, 1e-300, 5, 5];
  const num = () => (r() < 0.15 ? special[Math.floor(r() * special.length)]! : Math.round((r() - 0.5) * 40) / (r() < 0.5 ? 1 : 4));
  const pt = (): ErrorBarCorner => ({ x: num(), y: num() });
  const role = (): ErrorRole => ERROR_ROLES[Math.floor(r() * 4)]!;

  // the unit tests' own cases: caps sharing x with distinct datums, the transposed left/right roles, ties
  const data = [{ x: 1, y: 10 }, { x: 2, y: 20 }, { x: 3, y: 30 }];
  g.add('resolveErrorBars', [data, [{ role: 'upper', caps: [{ x: 1, y: 12 }, { x: 3, y: 33 }] }]], () =>
    resolveErrorBars(data, [{ role: 'upper', caps: [{ x: 1, y: 12 }, { x: 3, y: 33 }] }]));
  g.add('resolveErrorBars', [data, [{ role: 'left', caps: [{ x: 0.5, y: 20 }] }, { role: 'right', caps: [{ x: 2.5, y: 20.1 }] }]], () =>
    resolveErrorBars(data, [{ role: 'left', caps: [{ x: 0.5, y: 20 }] }, { role: 'right', caps: [{ x: 2.5, y: 20.1 }] }]));
  g.add('resolveErrorBars', [[], [{ role: 'upper', caps: [{ x: 1, y: 2 }] }]], () => resolveErrorBars([], [{ role: 'upper', caps: [{ x: 1, y: 2 }] }]));
  g.add('matchCapToDatum', [[], { x: 1, y: 1 }, 'upper'], () => matchCapToDatum([], { x: 1, y: 1 }, 'upper'));

  for (let i = 0; i < 400; i++) {
    const n = Math.floor(r() * 6);
    const d = Array.from({ length: n }, pt);
    const cap = pt();
    const ro = role();
    g.add('matchCapToDatum', [d, cap, ro], () => matchCapToDatum(d, cap, ro));
    const series = Array.from({ length: Math.floor(r() * 4) }, () => ({ role: role(), caps: Array.from({ length: Math.floor(r() * 5) }, pt) }));
    g.add('resolveErrorBars', [d, series], () => resolveErrorBars(d, series));
  }
  g.write();
});
