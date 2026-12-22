import { test } from 'vitest';
import {
  interpY, scoreRound, scoreOrderedRound, ERROR_SECONDS_PER_UNIT, COVERAGE_PENALTY_S, MISS_POINT_S, EXTRA_POINT_S,
  MISS_SERIES_S, EXTRA_SERIES_S, SCATTER_MATCH_THRESHOLD, type Pt,
} from '../../../algorithms/challengeScore';
import { Golden, rng } from './_golden';

test('golden: algorithms/challenge_score', () => {
  const g = new Golden('challenge_score');
  const r = rng(18);
  g.add('constants', [], () => [ERROR_SECONDS_PER_UNIT, COVERAGE_PENALTY_S, MISS_POINT_S, EXTRA_POINT_S, MISS_SERIES_S, EXTRA_SERIES_S, SCATTER_MATCH_THRESHOLD]);
  const v = () => Math.round(r() * 100) / (r() < 0.5 ? 1 : 4);
  const curve = (n: number): Pt[] => Array.from({ length: n }, () => ({ x: v(), y: v() }));
  for (let i = 0; i < 200; i++) {
    const c = curve(Math.floor(r() * 6)).sort((a, b) => a.x - b.x);
    const x = r() < 0.3 && c.length ? c[Math.floor(r() * c.length)]!.x : v();
    g.add('interpY', [c, x], () => interpY(c, x));
  }
  // a truth curve and a user trace near it, under-sampled, offset, out of domain, and extra or missing series
  const truthCurve = (k: number): Pt[] => Array.from({ length: 30 }, (_, j) => ({ x: j * 2, y: 10 * Math.sin(j / 4 + k) + 20 + k * 15 }));
  for (let i = 0; i < 150; i++) {
    const nt = 1 + Math.floor(r() * 3);
    const truth = Array.from({ length: nt }, (_, k) => (r() < 0.2 ? curve(1 + Math.floor(r() * 6)) : truthCurve(k)));
    const nu = Math.floor(r() * 4);
    const user = Array.from({ length: nu }, () => {
      const base = truth[Math.floor(r() * truth.length)]!;
      const keep = base.filter(() => r() < 0.4).map((p) => ({ x: p.x + (r() - 0.5) * 2, y: p.y + (r() - 0.5) * 6 }));
      return r() < 0.1 ? [] : r() < 0.15 ? curve(Math.floor(r() * 5)) : keep;
    });
    const ranges = { xRange: 10 + r() * 90, yRange: 10 + r() * 90 };
    const raw = Math.round(r() * 1200) / 10;
    g.add('scoreRound', ['curve', user, truth, ranges, raw], () => scoreRound('curve', user, truth, ranges, raw));
    g.add('scoreRound', ['scatter', user, truth, ranges, raw], () => scoreRound('scatter', user, truth, ranges, raw));
  }
  // scatter: the truth points themselves, jittered, some dropped and some spurious
  for (let i = 0; i < 120; i++) {
    const truth = [curve(Math.floor(r() * 12))];
    const user = [truth[0]!.filter(() => r() < 0.8).map((p) => ({ x: p.x + (r() - 0.5) * 8, y: p.y + (r() - 0.5) * 8 })).concat(curve(Math.floor(r() * 3)))];
    const ranges = { xRange: 100, yRange: 50 + r() * 50 };
    g.add('scoreRound', ['scatter', user, truth, ranges, 30], () => scoreRound('scatter', user, truth, ranges, 30));
  }
  for (let i = 0; i < 120; i++) {
    const item = () => Array.from({ length: r() < 0.5 ? 1 : r() < 0.8 ? 5 : Math.floor(r() * 6) }, v);
    const truth = Array.from({ length: Math.floor(r() * 6) }, item);
    const user = r() < 0.5 ? truth.map((t) => t.map((x) => x + (r() - 0.5) * 4)).slice(0, Math.floor(r() * 7)) : Array.from({ length: Math.floor(r() * 6) }, item);
    const range = 1 + r() * 100;
    g.add('scoreOrderedRound', [user, truth, range, 12.5], () => scoreOrderedRound(user, truth, range, 12.5));
  }
  g.write();
});
