import { test } from 'vitest';
import { WorkRegister, type WorkHandle } from '../../../engine/workRegister';
import { Golden, rng } from './_golden';

/** A scenario on a fake clock: timers are queued and fire, in due order, as the clock advances. */
test('golden: engine/work_register', () => {
  const g = new Golden('engine_work_register');
  const r = rng(401);
  for (let s = 0; s < 150; s++) {
    const ops: unknown[][] = [];
    let open = 0;
    for (let k = 0; k < 4 + Math.floor(r() * 25); k++) {
      const x = r();
      if (x < 0.25) { ops.push(['start', r() < 0.5 ? null : 1 + Math.floor(r() * 10)]); open++; }
      else if (x < 0.4 && open) ops.push(['progress', Math.floor(r() * open), Math.floor(r() * 10)]);
      else if (x < 0.55 && open) ops.push(['end', Math.floor(r() * open)]);
      else if (x < 0.85) ops.push(['advance', [10, 50, 100, 149, 150, 151, 249, 250, 300, 1000][Math.floor(r() * 10)]!]);
      else ops.push(['view']);
    }
    if (r() < 0.3) ops.push(['unsubscribe']);
    g.add('scenario', [ops], () => {
      let now = 0;
      const timers: { at: number; seq: number; fn: () => void }[] = [];
      let seq = 0;
      const reg = new WorkRegister(() => now, (fn, ms) => { timers.push({ at: now + ms, seq: seq++, fn }); });
      let emits = 0;
      let unsub = reg.subscribe(() => { emits++; });
      const handles: WorkHandle[] = [];
      return ops.map((op) => {
        switch (op[0]) {
          case 'start': handles.push(reg.start((op[1] as number | null) ?? undefined)); break;
          case 'progress': handles[op[1] as number]!.progress(op[2] as number); break;
          case 'end': handles[op[1] as number]!.end(); break;
          case 'advance': {
            const until = now + (op[1] as number);
            for (;;) {
              timers.sort((a, b) => a.at - b.at || a.seq - b.seq);
              const t = timers[0];
              if (!t || t.at > until) break;
              timers.shift();
              now = t.at;
              t.fn();
            }
            now = until;
            break;
          }
          case 'unsubscribe': unsub(); unsub = () => {}; break;
        }
        return { now, emits, view: reg.view() };
      });
    });
  }
  g.write();
});
