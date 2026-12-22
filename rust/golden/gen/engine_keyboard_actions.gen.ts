import { test } from 'vitest';
import { isNudgeRelease, nudgeDelta, resolveDigit, resolveKeyDown, stepSelectablePoint, type KeyboardState, type KeyPress } from '../../../engine/keyboardActions';
import type { ToolMode } from '../../../engine/toolMode';
import type { PointRole } from '../../../engine/calibrationSession';
import { Golden, rng } from './_golden';

/** The keydown ladder for seeded presses and states (every key it knows and some it does not, every mode, every
 * selection), with how often each supplier was asked; the nudge step, the Q/W walk and the digit chain. */
test('golden: engine/keyboard_actions', () => {
  const g = new Golden('engine_keyboard_actions');
  const r = rng(3980);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: readonly T[]): T => xs[int(xs.length)]!;
  const p = (x: number) => r() < x;
  const MODES: ToolMode[] = ['pan', 'calibrate', 'place-point', 'select', 'eraser', 'segment-fill', 'color-trace', 'measure', 'image-edit', 'error-bars', 'interpolate', 'find-lines', 'cut', 'extract', 'legend'];
  const KEYS = ['z', 'Z', 'y', 'Y', 'h', 'H', 'Enter', 'Escape', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Delete', 'Backspace', 'q', 'Q', 'w', 'W', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'a', '=', 'Tab', ' '];
  const ROLES: (PointRole | null)[] = [null, 'anchor', 'interpolated', 'bridged', 'shared'];

  for (let k = 0; k < 4000; k++) {
    const e: KeyPress = { key: pick(KEYS), shiftKey: p(0.3), ctrlKey: p(0.1), metaKey: p(0.05), targetIsTextField: p(0.05) };
    const roles = Array.from({ length: int(7) }, () => pick(ROLES));
    const anyPoints = p(0.6);
    const calls = { roles: 0, points: 0 };
    const s: KeyboardState = {
      mode: pick(MODES),
      measureTool: p(0.4) ? null : pick(['area', 'distance', 'angle']),
      figureCaptured: p(0.85),
      canvasHasImage: p(0.9),
      isCalibrated: p(0.6),
      hasCropRect: p(0.1),
      cropMode: p(0.1),
      ctxMenuOpen: p(0.1),
      settingScale: p(0.1),
      pendingMeasureCount: p(0.8) ? 0 : 1 + int(3),
      selectedPointCount: p(0.6) ? 0 : 1 + int(4),
      activePointIndex: p(0.5) ? null : int(7),
      activeHandleKey: p(0.75) ? null : pick(['X1', 'Y2', '']),
      hasActiveMeasure: p(0.2),
      canvasScale: pick([1, 2, 0.25, 0, NaN, 3.7]),
      dataPointRoles: () => { calls.roles++; return roles; },
      autoExtractKind: undefined,
      hasAnyPoints: () => { calls.points++; return anyPoints; },
    };
    if (p(0.15)) s.marksHidden = p(0.7);
    const input = { e, s: { ...s, roles, anyPoints, marksHidden: s.marksHidden ?? false } };
    g.add('resolveKeyDown', input, () => ({ resolved: resolveKeyDown(e, s), calls: { ...calls } }));
  }
  for (const key of KEYS) {
    for (const shift of [true, false]) {
      for (const scale of [1, 4, 0, NaN, 0.3]) g.add('nudgeDelta', { key, shift, scale }, () => nudgeDelta(key, shift, scale));
    }
  }
  for (let k = 0; k < 200; k++) {
    const roles = Array.from({ length: int(8) }, () => pick(ROLES));
    const current = p(0.3) ? null : int(9);
    const dir = p(0.5) ? 1 : -1;
    g.add('stepSelectablePoint', { roles, current, dir }, () => stepSelectablePoint(roles, current, dir as 1 | -1));
  }
  for (const key of ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'a', '']) {
    for (let k = 0; k < 4; k++) {
      const st = { canvasHasImage: p(0.5), figureCaptured: p(0.5), isCalibrated: p(0.5), anyPoints: p(0.5) };
      const s = { ...st, hasAnyPoints: () => st.anyPoints } as unknown as KeyboardState;
      g.add('resolveDigit', { key, s: st }, () => resolveDigit(key, s));
    }
  }
  for (const key of ['ArrowUp', 'ArrowLeft', 'a', 'Enter']) for (const pending of [true, false]) g.add('isNudgeRelease', { key, pending }, () => isNudgeRelease(key, pending));
  g.write();
});
