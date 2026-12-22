import { test } from 'vitest';
import { planStyleSeries, type StyledLine } from '../../../engine/styleSeries';
import type { LineStyle } from '../../../algorithms/lineStyle';
import { Golden, rng } from './_golden';

test('golden: engine/style_series', () => {
  const g = new Golden('engine_style_series');
  const r = rng(303);
  const solid: LineStyle = { solid: true, twoKinds: false, period: null, duty: null, marks: 1 };
  const dashed: LineStyle = { solid: false, twoKinds: false, period: 11, duty: 0.73, marks: 40 };
  const dotted: LineStyle = { solid: false, twoKinds: false, period: 6, duty: 0.5, marks: 90 };
  const odd: LineStyle = { solid: false, twoKinds: true, period: 40, duty: 0.2, marks: 30 };
  const few: LineStyle = { solid: false, twoKinds: null, period: null, duty: null, marks: 2 };
  const base = [solid, dashed, dotted, odd, few];
  const style = (): LineStyle => (r() < 0.7 ? base[Math.floor(r() * base.length)]! : {
    solid: false, twoKinds: r() < 0.5, period: 3 + r() * 30, duty: 0.1 + r() * 0.85, marks: Math.floor(r() * 60) });
  const line = (s: LineStyle, a: number, b: number): StyledLine => ({ style: s, xMin: a, xMax: b });
  const fixed: [StyledLine[], (LineStyle | null)[]][] = [
    [[line(dotted, 0, 500), line(solid, 0, 500), line(dashed, 0, 500)], [solid, dashed, dotted]],
    [[line(dotted, 260, 500), line(solid, 0, 500), line(dotted, 0, 250)], [solid, dotted]],
    [[line(dotted, 0, 500), line(dotted, 20, 60)], [solid, dotted]],
    [[line(solid, 0, 500), line(odd, 0, 500)], [solid, dotted]],
    [[line(solid, 0, 500)], [solid, dotted]],
    [[line(solid, 0, 500), line(solid, 0, 500)], [solid, solid]],
    [[line(solid, 0, 500), line(dashed, 0, 500)], [solid, null, dashed]],
    [[line(solid, 0, 500), line(dashed, 0, 500)], [solid, solid, dashed]],
  ];
  for (const [l, e] of fixed) g.add('planStyleSeries', [l, e], () => planStyleSeries(l, e));
  for (let i = 0; i < 300; i++) {
    const entries = Array.from({ length: Math.floor(r() * 5) }, () => (r() < 0.15 ? null : style()));
    const lines = Array.from({ length: Math.floor(r() * 7) }, () => {
      const a = Math.round(r() * 400), len = r() < 0.3 ? Math.round(r() * 8) : Math.round(r() * 300);
      return line(r() < 0.6 && entries.length ? entries[Math.floor(r() * entries.length)] ?? style() : style(), a, a + len);
    });
    g.add('planStyleSeries', [lines, entries], () => planStyleSeries(lines, entries));
  }
  g.write();
});
