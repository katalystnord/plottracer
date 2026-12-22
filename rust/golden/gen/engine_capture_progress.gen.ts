import { test } from 'vitest';
import { describeCaptureProgress, plural } from '../../../engine/captureProgress';
import { errorSlotNames } from '../../../algorithms/errorExtent';
import { Golden, rng } from './_golden';

test('golden: engine/capture_progress', () => {
  const g = new Golden('engine_capture_progress');
  const r = rng(206);
  const pick = <T,>(xs: T[]): T => xs[Math.floor(r() * xs.length)]!;
  const slotSets: string[][] = [
    [], ['Axis 1', 'Axis 2', 'Axis 3', 'Axis 4', 'Axis 5', 'Axis 6'], ['Whisker Lo', 'Q1', 'Median', 'Q3', 'Whisker Hi'],
    ['Corner', 'Opposite corner'], ['Sector start', 'Sector end'], errorSlotNames('SD', ['Corner', 'Opposite corner']), errorSlotNames('SD'),
  ];
  const nouns = ['profile', 'box', 'bin', 'sector', 'bar'];
  for (let i = 0; i < 400; i++) {
    const names = pick(slotSets);
    const tuples = Array.from({ length: Math.floor(r() * 5) }, () =>
      Array.from({ length: Math.floor(r() * (names.length + 2)) }, () => (r() < 0.5 ? null : Math.floor(r() * 30))));
    const ti = r() < 0.3 ? null : Math.floor(r() * (tuples.length + 2)) - (r() < 0.05 ? 3 : 0);
    const input = { slotLabel: pick(['Axis 1', 'Median', 'Sector end', 'Corner']), tupleIndex: ti, tupleNoun: pick(nouns) };
    const ds = { getAllTuples: () => tuples, getSlotNames: () => names };
    g.add('describeCaptureProgress', [input, names, tuples], () => describeCaptureProgress({ ...input, dataset: ds as never }));
  }
  for (const n of [0, 1, 2, 1.5, -1, NaN, 1e21]) g.add('plural', [n, 'box'], () => plural(n, 'box'));
  g.write();
});
