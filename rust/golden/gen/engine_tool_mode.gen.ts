import { test } from 'vitest';
import { autoExtractModesFor, dataExtractionToolGreyed, dataExtractionToolsFor, findLinesKind, toolAfterClosingCard, DATA_EXTRACTION_LABELS, type ToolMode } from '../../../engine/toolMode';
import { ALL_AXES_TYPE_CONFIGS } from '../../../engine/axesTypeConfigs';
import { Golden } from './_golden';

const MODES: ToolMode[] = ['pan', 'calibrate', 'place-point', 'select', 'eraser', 'segment-fill', 'color-trace', 'measure', 'image-edit', 'error-bars', 'interpolate', 'find-lines', 'cut', 'extract', 'legend'];

test('golden: engine/tool_mode', () => {
  const g = new Golden('engine_tool_mode');
  // every shipped type's config, plus made-up ones covering each kind with and without nouns and refusals
  const configs = [
    ...ALL_AXES_TYPE_CONFIGS.map((c) => ({ id: c.id, autoExtractKind: c.autoExtractKind, autoExtractRefusal: c.autoExtractRefusal, tupleNoun: c.tupleNoun })),
    { id: 'made-up', autoExtractKind: 'bounding-box' as const, autoExtractRefusal: undefined, tupleNoun: undefined },
    { id: 'made-up', autoExtractKind: 'along-axes' as const, autoExtractRefusal: undefined, tupleNoun: 'spoke set' },
    { id: 'made-up', autoExtractKind: 'none' as const, autoExtractRefusal: undefined, tupleNoun: undefined },
    { id: 'made-up', autoExtractKind: 'none' as const, autoExtractRefusal: 'Not here.', tupleNoun: undefined },
    { id: 'contour', autoExtractKind: undefined, autoExtractRefusal: undefined, tupleNoun: undefined },
  ];
  const plain = (c: (typeof configs)[number]) => ({ id: c.id, autoExtractKind: c.autoExtractKind ?? null, autoExtractRefusal: c.autoExtractRefusal ?? null, tupleNoun: c.tupleNoun ?? null });
  for (const c of configs) for (const byHand of [false, true]) {
    g.add('dataExtractionToolsFor', [plain(c), byHand], () => dataExtractionToolsFor(c, { byHand }));
    for (const m of MODES) g.add('dataExtractionToolGreyed', [m, plain(c), byHand], () => dataExtractionToolGreyed(m, c, { byHand }));
  }
  for (const k of [undefined, 'curve', 'along-axes', 'bounding-box', 'none'] as const)
    for (const id of [undefined, 'xy', 'contour', 'histogram', 'bar']) g.add('autoExtractModesFor', [k ?? null, id ?? null], () => autoExtractModesFor(k, id));
  for (const id of ['xy', 'contour', 'histogram', 'heatmap', 'XY', '']) g.add('findLinesKind', [id], () => findLinesKind(id));
  for (const m of MODES) {
    g.add('toolAfterClosingCard', [m], () => toolAfterClosingCard(m));
    g.add('DATA_EXTRACTION_LABELS', [m], () => DATA_EXTRACTION_LABELS[m] ?? null);
  }
  g.write();
});
