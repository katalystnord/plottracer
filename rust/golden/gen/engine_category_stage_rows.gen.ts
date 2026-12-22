import { test } from 'vitest';
import { namesRow } from '../../../engine/categoryStageRows';
import { Golden } from './_golden';

test('golden: engine/category_stage_rows', () => {
  const g = new Golden('engine_category_stage_rows');
  for (const offered of [null, 0, 1, 5, 12, -1, 2.5, 1e21])
    for (const readingArmed of [false, true]) g.add('namesRow', [offered, readingArmed], () => namesRow({ offered, readingArmed }));
  g.write();
});
