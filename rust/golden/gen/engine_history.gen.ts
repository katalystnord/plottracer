import { test } from 'vitest';
import { History } from '../../../engine/history';
import { Golden, rng } from './_golden';

test('golden: engine/history', () => {
  const g = new Golden('engine_history');
  const r = rng(302);
  for (let i = 0; i < 120; i++) {
    const depth = r() < 0.3 ? undefined : Math.floor(r() * 6);
    const ops: [string, number?][] = Array.from({ length: Math.floor(r() * 40) }, (_, k) => {
      const x = r();
      if (x < 0.45) return ['commit', k + 1];
      if (x < 0.7) return ['undo'];
      if (x < 0.9) return ['redo'];
      return ['reset', 1000 + k];
    });
    g.add('History', [depth ?? null, ops], () => {
      const h = depth === undefined ? new History<number>(0) : new History<number>(0, depth);
      return ops.map(([op, v]) => {
        let got: number | null = null;
        if (op === 'commit') h.commit(v!);
        else if (op === 'undo') got = h.undo();
        else if (op === 'redo') got = h.redo();
        else h.reset(v!);
        return { got, canUndo: h.canUndo(), canRedo: h.canRedo(), present: h.getPresent() };
      });
    });
  }
  g.write();
});
