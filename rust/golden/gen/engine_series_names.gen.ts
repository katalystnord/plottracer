import { test } from 'vitest';
import { datasetNameError, dedupeDatasetNames, uniqueDatasetName } from '../../../engine/seriesNames';
import { Golden, rng } from './_golden';

test('golden: engine/series_names', () => {
  const g = new Golden('engine_series_names');
  const r = rng(204);
  const pick = <T,>(xs: T[]): T => xs[Math.floor(r() * xs.length)]!;
  const pool = ['Series 1', 'Series 2', ' Series 1 ', 'SD', 'sd', '', '   ', 'Series', 'Series (2)', 'Series (3)', 'A', 'A (2)', '\u00a0A', 'A\u2028', 'Ω', 'Series 2 (2)'];
  for (let i = 0; i < 300; i++) {
    const others = Array.from({ length: Math.floor(r() * 6) }, () => pick(pool));
    const name = pick(pool);
    g.add('datasetNameError', [name, others], () => datasetNameError(name, others));
    g.add('uniqueDatasetName', [name, others], () => uniqueDatasetName(name, others));
    g.add('dedupeDatasetNames', [others], () => dedupeDatasetNames(others));
  }
  const many = ['Series', 'Series', 'Series', '', ' ', 'Series (2)', 'Series (2)'];
  g.add('dedupeDatasetNames', [many], () => dedupeDatasetNames(many));
  g.write();
});
