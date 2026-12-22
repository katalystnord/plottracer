import { test } from 'vitest';
import { MARKS_HIDDEN_REASON, inertWhileMarksHidden, marksToggleLabel } from '../../../engine/marksVisibility';
import { Golden } from './_golden';

test('golden: engine/marks_visibility', () => {
  const g = new Golden('engine_marks_visibility');
  const modes = ['pan', 'calibrate', 'place-point', 'select', 'eraser', 'segment-fill', 'color-trace', 'measure', 'image-edit', 'error-bars', 'interpolate', 'find-lines', 'cut', 'extract', 'legend', 'Pan', ''];
  for (const m of modes) for (const h of [false, true]) g.add('inertWhileMarksHidden', [m, h], () => inertWhileMarksHidden(m, h));
  for (const h of [false, true]) g.add('marksToggleLabel', [h], () => marksToggleLabel(h));
  g.add('MARKS_HIDDEN_REASON', [], () => MARKS_HIDDEN_REASON);
  g.write();
});
