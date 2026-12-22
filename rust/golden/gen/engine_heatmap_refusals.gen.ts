import { test } from 'vitest';
import { DECLARED_CATEGORY_KEY_REFUSAL, DISCRETE_KEY_REFUSAL, STRIP_NOT_A_LINE_REFUSAL, stripRefusalSentence } from '../../../engine/heatmapRefusals';
import { Golden } from './_golden';

test('golden: engine/heatmap_refusals', () => {
  const g = new Golden('engine_heatmap_refusals');
  for (const reason of ['not-a-line', 'off-image', 'no-pixels', 'no-ramp', 'discrete'] as const) {
    g.add('stripRefusalSentence', [reason], () => stripRefusalSentence(reason));
  }
  g.add('constants', [], () => ({ DISCRETE_KEY_REFUSAL, DECLARED_CATEGORY_KEY_REFUSAL, STRIP_NOT_A_LINE_REFUSAL }));
  g.write();
});
