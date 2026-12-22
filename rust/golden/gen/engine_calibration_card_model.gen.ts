import { test } from 'vitest';
import { autoAxesApplies, calibrationCardModel, keepsCardOpenAfterCalibrate, type CalibrationCardInput } from '../../../engine/calibrationCardModel';
import { ALL_AXES_TYPE_CONFIGS } from '../../../engine/axesTypeConfigs';
import { Golden, rng } from './_golden';

test('golden: engine/calibration_card_model', () => {
  const g = new Golden('engine_calibration_card_model');
  const r = rng(403);
  const pick = <T,>(xs: T[]): T => xs[Math.floor(r() * xs.length)]!;
  const stages: CalibrationCardInput['secondStage'][] = [
    undefined,
    ...ALL_AXES_TYPE_CONFIGS.map((c) => c.secondStage).filter((s) => s !== undefined),
    { label: 'Grid', ending: 'Read cells', precondition: '' },
    { label: 'X', ending: 'Go', done: '' },
  ];
  for (const secondStage of stages)
    for (const figureCaptured of [false, true])
      for (const calibrated of [false, true])
        for (const secondStageComplete of [false, true])
          for (const expanded of [false, true]) {
            const placed = pick([0, 2, 3, 4, 8]), steps = pick([2, 4, 4, 8]);
            const input: CalibrationCardInput = { secondStage, figureCaptured, calibrated, placed, steps, secondStageComplete, expanded };
            if (r() < 0.5) input.secondStageSummary = pick(['25 cells read', '', '5 categories']);
            g.add('calibrationCardModel', [input], () => calibrationCardModel(input));
            g.add('keepsCardOpenAfterCalibrate', [secondStage ?? null, secondStageComplete], () => keepsCardOpenAfterCalibrate(secondStage, secondStageComplete));
          }
  // the walks the shipped types declare, and some that are not
  const walks = [...ALL_AXES_TYPE_CONFIGS.map((c) => c.fixedSteps.map((s) => s.key)), ['x1', 'x2', 'y1'], ['x1', 'x2', 'y1', 'y2', 'c1'], ['c1', 'c2'], ['p1', 'p2', 'c1', 'c2'], []];
  for (const c of ALL_AXES_TYPE_CONFIGS) {
    for (const keys of walks) {
      const cfg = { id: c.id, axesKind: c.axesKind, categoryTicks: c.categoryTicks };
      g.add('autoAxesApplies', [{ id: c.id, axesKind: c.axesKind, categoryTicks: !!c.categoryTicks }, keys], () => autoAxesApplies(cfg, keys));
    }
  }
  g.write();
});
