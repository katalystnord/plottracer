import { test } from 'vitest';
import { guidanceTip, guidanceTipBase, noPointsHint, type GuidanceConfig, type GuidanceTipInput } from '../../../engine/guidanceTip';
import { ALL_AXES_TYPE_CONFIGS } from '../../../engine/axesTypeConfigs';
import type { ToolMode } from '../../../engine/toolMode';
import { Golden, rng } from './_golden';

/** The tips bar and the empty table's hint for seeded states across every graph type, tool, measure tool and
 * calibration moment, plus the unit tests' own states; every sentence character for character. */
test('golden: engine/guidance_tip', () => {
  const g = new Golden('engine_guidance_tip');
  const r = rng(7180);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: readonly T[]): T => xs[int(xs.length)]!;
  const p = (x: number) => r() < x;

  const configs = ALL_AXES_TYPE_CONFIGS.map((c) => ({
    id: c.id, axesKind: c.axesKind, autoExtractKind: c.autoExtractKind, captureLabels: c.captureLabels,
  })) as GuidanceConfig[];
  const plain = (c: GuidanceConfig) => ({ id: c.id, axesKind: c.axesKind, autoExtractKind: c.autoExtractKind ?? null, hasCaptureLabels: c.captureLabels !== undefined });
  for (const c of configs) g.add('configOf', { id: c.id }, () => plain(c));

  const MODES: ToolMode[] = ['pan', 'calibrate', 'place-point', 'select', 'eraser', 'segment-fill', 'color-trace', 'measure', 'image-edit', 'error-bars', 'interpolate', 'find-lines', 'cut', 'extract', 'legend'];
  const steps = [
    { label: 'X1', prompt: 'Click the pixel position of a known X value (e.g. X=0)' },
    { label: 'Y1', prompt: 'The same corner again - enter the Y value there', reusedPrompt: 'The same corner again, enter the Y value where the outer EDGE of the FIRST column meets the outer EDGE of the FIRST row' },
    { label: 'P2', prompt: 'Click a second pixel position of a known, different bar value' },
    { label: 'Cat 1', prompt: 'Click where the category axis starts', reusedPrompt: '' },
  ];

  const state = (): GuidanceTipInput => {
    const calibrating = p(0.3);
    const n = int(5);
    const input: GuidanceTipInput = {
      canvasHasImage: !p(0.04),
      mode: pick(MODES),
      figureCaptured: !p(0.06),
      eyedropper: p(0.85) ? null : pick(['grid', 'series', 'trace', 'find-one'] as const),
      cropMode: p(0.5),
      hasCropRect: p(0.5),
      hasActiveMeasure: p(0.3),
      settingScale: p(0.25),
      pendingMeasureCount: int(5),
      hasScaleDraft: p(0.4),
      measureError: p(0.85) ? null : pick(['', 'The two points are on top of each other.']),
      measureTool: p(0.1) ? null : pick(['distance', 'angle', 'area', 'slope', 'colour'] as const),
      measureScaleUnit: p(0.5) ? null : pick(['mm', '', 'µm']),
      isCalibrated: calibrating ? p(0.2) : p(0.8),
      config: pick(configs),
      isCalibrating: calibrating,
      hasPendingPixel: p(0.4),
      currentStep: calibrating ? pick(steps) : null,
      pendingValueFieldCount: 1 + int(3),
      stepIndex: int(6),
      stepCount: 2 + int(6),
      selectedPointCount: p(0.6) ? 0 : 1 + int(4),
      dataPointCount: p(0.3) ? 0 : n,
      activePointIndex: p(0.5) ? null : int(6),
      activePointIsAnchor: p(0.3),
      hasActiveHandle: p(0.4),
      hasSlots: p(0.5),
      currentGroupLabel: pick(['', 'Strength', 'Min', 'the lower body edge', 'Bar start']),
      currentTupleIndex: p(0.5) ? null : int(4),
      tupleNoun: pick(['box', 'bar', 'span', 'shape', 'candle']),
      captureProgressText: p(0.4) ? null : pick(['', 'Next: Bar start - new bar (0 of 2 filled)', 'Strength - shape 2 (1 of 5 filled)', 'Next: Min']),
    };
    if (p(0.06)) input.marksHidden = p(0.7);
    if (p(0.06)) input.categoryAxisUnplaced = p(0.7);
    if (p(0.5)) input.heatmapHasGrid = p(0.5);
    if (p(0.5)) input.heatmapHasCells = p(0.5);
    if (p(0.5)) input.heatmapCellPicked = p(0.5);
    if (p(0.5)) input.hasColourKey = p(0.5);
    if (p(0.3)) input.pixelReusedFrom = pick(['X1', '', 'P1']);
    if (p(0.4)) input.capRoles = Array.from({ length: int(7) }, () => (p(0.3) ? { role: 'upper', line: null } : null)) as GuidanceTipInput['capRoles'];
    return input;
  };
  const record = (i: GuidanceTipInput) => ({ ...i, config: plain(i.config) });

  for (let k = 0; k < 1600; k++) {
    const i = state();
    g.add('guidanceTip', record(i), () => ({ tip: guidanceTip(i), base: guidanceTipBase(i) }));
  }
  // the focused states: calibrated, captured, nothing pending, one config by one mode
  for (const config of configs) {
    for (const mode of MODES) {
      for (let k = 0; k < 2; k++) {
        const i = { ...state(), canvasHasImage: true, figureCaptured: true, eyedropper: null, isCalibrating: false, currentStep: null, isCalibrated: true, mode, config, marksHidden: false, categoryAxisUnplaced: false };
        g.add('guidanceTip', record(i), () => ({ tip: guidanceTip(i), base: guidanceTipBase(i) }));
      }
      for (const heatmapHasGrid of [true, false, undefined]) {
        const arg = heatmapHasGrid === undefined ? { mode, config } : { mode, config, heatmapHasGrid };
        g.add('noPointsHint', { mode, config: plain(config), heatmapHasGrid: heatmapHasGrid ?? false }, () => noPointsHint(arg));
      }
    }
  }
  // the branches the seeded states rarely reach: place-point with no point selected, every heatmap flag, slots on
  // and off; and the slope tool's second click
  for (const config of configs) {
    for (const hasSlots of [true, false]) {
      for (const heatmapHasCells of [true, false]) {
        for (const heatmapHasGrid of [true, false]) {
          for (const heatmapCellPicked of [true, false]) {
            const i = { ...state(), canvasHasImage: true, figureCaptured: true, eyedropper: null, isCalibrating: false, currentStep: null, isCalibrated: true, mode: 'place-point' as ToolMode, config, marksHidden: false, categoryAxisUnplaced: false, activePointIndex: null, hasSlots, heatmapHasCells, heatmapHasGrid, heatmapCellPicked };
            g.add('guidanceTip', record(i), () => ({ tip: guidanceTip(i), base: guidanceTipBase(i) }));
          }
        }
      }
    }
    for (const pendingMeasureCount of [0, 1, 2]) {
      const i = { ...state(), canvasHasImage: true, figureCaptured: true, eyedropper: null, isCalibrated: true, mode: 'measure' as ToolMode, config, marksHidden: false, categoryAxisUnplaced: false, measureTool: 'slope' as const, measureError: null, settingScale: false, hasActiveMeasure: false, pendingMeasureCount };
      g.add('guidanceTip', record(i), () => ({ tip: guidanceTip(i), base: guidanceTipBase(i) }));
    }
  }
  g.write();
});
