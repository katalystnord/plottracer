import { test } from 'vitest';
import { calibrationPreview, LIVE_STEP_COLOR } from '../../../engine/calibrationPreview';
import { ALL_AXES_TYPE_CONFIGS } from '../../../engine/axesTypeConfigs';
import { Golden, rng } from './_golden';

/** The geometry each type's calibration implies, for seeded placements (partial, coincident, collinear, huge) of
 * every type's real steps, spider and pie with their repeats unrolled. */
test('golden: engine/calibration_preview', () => {
  const g = new Golden('engine_calibration_preview');
  const r = rng(260);
  const int = (n: number) => Math.floor(r() * n);
  g.add('LIVE_STEP_COLOR', {}, () => LIVE_STEP_COLOR);
  for (const c of ALL_AXES_TYPE_CONFIGS) {
    for (let k = 0; k < 40; k++) {
      const steps = c.fixedSteps.map((s) => ({ key: s.key, color: s.color }));
      if (c.repeatingStep) {
        const n = int(7);
        for (let i = 1; i <= n; i++) steps.push({ key: `${c.repeatingStep.step.key}${i}`, color: c.repeatingStep.step.color });
      }
      if (r() < 0.1) steps.push({ key: 'stray', color: '#010203' });
      const placed: Record<string, { px: number; py: number }> = {};
      const mode = int(5);
      steps.forEach((s, i) => {
        if (r() < 0.2) return;
        const a = (i / Math.max(1, steps.length)) * 6.28 + r() * 0.3;
        placed[s.key] =
          mode === 0 ? { px: 300 + 150 * Math.cos(a), py: 300 + 150 * Math.sin(a) } // on a circle
          : mode === 1 ? { px: 100 + i * 50, py: 200 } // collinear
          : mode === 2 ? { px: 200, py: 200 } // all on one pixel
          : mode === 3 ? { px: 300 + 1e7 * Math.cos(a), py: 300 + 1e7 * Math.sin(a) } // a vast circle
          : { px: Math.round(r() * 600), py: Math.round(r() * 400) };
      });
      const emphasis = r() < 0.4 && steps.length ? steps[int(steps.length)]!.key : undefined;
      g.add('calibrationPreview', { kind: c.axesKind, steps, placed, emphasis: emphasis ?? null }, () =>
        calibrationPreview({ axesKind: c.axesKind, steps }, placed, emphasis)
      );
    }
  }
  g.write();
});
