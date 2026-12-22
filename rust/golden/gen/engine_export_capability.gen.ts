import { test } from 'vitest';
import {
  universalOmissions, formatLimitations, exportOmissionNote, formatLimitationNote, type ExportTarget,
} from '../../../engine/exportCapability';
import { Golden } from './_golden';

test('golden: engine/exportCapability', () => {
  const g = new Golden('engine_export_capability');
  const targets: ExportTarget[] = ['json', 'xlsx', 'ods', 'csv', 'tsv', 'latex', 'matlab', 'python', 'r'];
  for (const sectionCount of [0, 1, 2, 3, 1.5, -1]) {
    for (const hasTextCells of [false, true]) {
      for (const hasSourceDocument of [false, true]) {
        const content = { sectionCount, hasTextCells, hasSourceDocument };
        g.add('universalOmissions', { content }, () => universalOmissions(content));
        g.add('exportOmissionNote', { content }, () => exportOmissionNote(content));
        for (const target of targets) {
          g.add('formatLimitations', { target, content }, () => formatLimitations(target, content));
          g.add('formatLimitationNote', { target, content }, () => formatLimitationNote(target, content));
        }
      }
    }
  }
  g.write();
});
