import { test } from 'vitest';
import { DEFAULT_LOUPE_OFFSET, positionLoupe, type AvoidRect, type LoupeOffset } from '../../../engine/loupePosition';
import { Golden, rng } from './_golden';

test('golden: engine/loupe_position', () => {
  const g = new Golden('engine_loupe_position');
  const r = rng(306);
  for (let i = 0; i < 500; i++) {
    const cw = r() < 0.1 ? 100 : 400 + r() * 1200, ch = r() < 0.1 ? 100 : 300 + r() * 800;
    const lw = r() < 0.1 ? cw + 50 : 120 + r() * 100, lh = r() < 0.1 ? ch + 50 : 120 + r() * 100;
    const cx = r() * cw, cy = r() * ch;
    const offset: LoupeOffset | undefined = r() < 0.5 ? undefined : { dx: (r() - 0.5) * 80, dy: (r() - 0.5) * 80 };
    let avoid: AvoidRect | null | undefined;
    const x = r();
    if (x < 0.2) avoid = undefined;
    else if (x < 0.3) avoid = null;
    else if (x < 0.5) avoid = { left: 0, top: 0, width: 300 + r() * 300, height: ch };
    else if (x < 0.6) avoid = { left: -10, top: -10, width: cw + 20, height: ch + 20 };
    else avoid = { left: r() * cw, top: r() * ch, width: r() * 400, height: r() * 400 };
    g.add('positionLoupe', [cx, cy, lw, lh, cw, ch, offset ?? DEFAULT_LOUPE_OFFSET, avoid ?? null], () => positionLoupe(cx, cy, lw, lh, cw, ch, offset, avoid));
  }
  g.write();
});
