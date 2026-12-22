import { test } from 'vitest';
import { isLayered, layeredNotice, type SeriesShape } from '../../../engine/layeredSeries';
import { errorSlotNames } from '../../../algorithms/errorExtent';
import { Golden, rng } from './_golden';

test('golden: engine/layered_series', () => {
  const g = new Golden('engine_layered_series');
  const r = rng(203);
  const pick = <T,>(xs: T[]): T => xs[Math.floor(r() * xs.length)]!;
  const shapes: string[][] = [
    [], ['Corner', 'Opposite corner'], ['corner ', ' OPPOSITE CORNER'], ['Whisker Lo', 'Q1', 'Median', 'Q3', 'Whisker Hi'],
    ['Min', 'Max'], ['min', 'max'], ['Open', 'High', 'Low', 'Close'], ['Axis 1', 'Axis 2'],
    errorSlotNames('SD'), errorSlotNames('SD', ['Corner', 'Opposite corner']), errorSlotNames('SD', ['Min', 'Max'], ['low', 'high']),
    ['Corner', 'Opposite corner', 'SD upper'], ['\u00a0Min\u00a0', 'Max'], ['ΣΑΣ', 'b'], ['σας', 'B'],
  ];
  for (let i = 0; i < 300; i++) {
    const n = Math.floor(r() * 5);
    const base = pick(shapes);
    const series: SeriesShape[] = Array.from({ length: n }, (_, k) => ({ name: `S${k}`, slots: r() < 0.6 ? base : pick(shapes) }));
    g.add('isLayered', [series], () => isLayered(series));
    g.add('layeredNotice', [series], () => layeredNotice(series));
  }
  g.write();
});
