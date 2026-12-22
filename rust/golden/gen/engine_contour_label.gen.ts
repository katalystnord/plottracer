import { test } from 'vitest';
import { Dataset } from '../../../core/dataset';
import { getLabelRead, setLabelRead, type LabelRead } from '../../../engine/contourLabel';
import { Golden, rng } from './_golden';

const rt = (v: unknown) => JSON.parse(JSON.stringify(v));

test('golden: engine/contour_label', () => {
  const g = new Golden('engine_contour_label');
  const r = rng(201);
  const pick = <T,>(xs: T[]): T => xs[Math.floor(r() * xs.length)]!;
  const texts: unknown[] = ['12.5', '', '1e3', 'abc', 3, null, undefined, true, ['x']];
  const values: unknown[] = [12.5, 0, -3, null, undefined, '5', NaN, Infinity, 1e300, false];
  const refuseds: unknown[] = [null, 'not a number', undefined, 7, ''];
  const ats: unknown[] = [[10, 20], [0, -0.5], [1], [1, 2, 3], ['1', 2], [NaN, 2], null, undefined, 'x', [1e5, 3.25]];
  for (let i = 0; i < 300; i++) {
    const raw: Record<string, unknown> = {};
    for (const [k, xs] of [['text', texts], ['value', values], ['refused', refuseds], ['at', ats]] as const) {
      const v = r() < 0.75 ? pick([...xs].slice(0, 4)) : pick([...xs]);
      if (v !== undefined) raw[k] = v;
    }
    const meta = rt({ other: 1, contourLabelRead: r() < 0.08 ? pick([null, 5, 'x', [1, 2]]) : raw });
    const d = new Dataset();
    d.setMetadata(meta);
    g.add('getLabelRead', [meta], () => getLabelRead(d));
  }
  // set then read back, from metadata already holding other keys (and an old read)
  for (let i = 0; i < 120; i++) {
    const before = rt(r() < 0.5 ? { contourLevel: { value: 3, source: 'typed' } } : { contourLabelRead: { text: 'old', value: 1, refused: null, at: [1, 2] } });
    const read: LabelRead | null = r() < 0.2 ? null : {
      text: pick(['5', '10.0', 'x', '']),
      value: pick([5, 10, null, NaN, -0.25]),
      refused: pick([null, 'unreadable']),
      at: [r() * 500, pick([r() * 500, NaN, Infinity])],
    };
    const d = new Dataset();
    d.setMetadata(before);
    g.add('setLabelRead', [before, read], () => {
      setLabelRead(d, read);
      return { meta: d.getMetadata(), read: getLabelRead(d) };
    });
  }
  g.write();
});
