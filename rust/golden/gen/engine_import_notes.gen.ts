import { test } from 'vitest';
import { IMAGE_UNREADABLE_NOTE, IMAGE_IS_A_PDF_NOTE } from '../../../engine/importNotes';
import { Golden } from './_golden';

test('golden: engine/importNotes', () => {
  const g = new Golden('engine_import_notes');
  g.add('IMAGE_UNREADABLE_NOTE', null, () => IMAGE_UNREADABLE_NOTE);
  g.add('IMAGE_IS_A_PDF_NOTE', null, () => IMAGE_IS_A_PDF_NOTE);
  g.write();
});
