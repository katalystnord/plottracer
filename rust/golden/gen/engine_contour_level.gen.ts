import { test } from 'vitest';
import { Dataset } from '../../../core/dataset';
import { getContourLevel, parseContourLevel, setContourLevel, type ContourLevel } from '../../../engine/contourLevel';
import { Golden, rng } from './_golden';

const rt = (v: unknown) => JSON.parse(JSON.stringify(v));

test('golden: engine/contour_level', () => {
  const g = new Golden('engine_contour_level');
  const r = rng(202);
  const pick = <T,>(xs: T[]): T => xs[Math.floor(r() * xs.length)]!;
  const values: unknown[] = [3, -0.5, 0, 1e300, '3', null, undefined, NaN, true];
  const sources: unknown[] = ['typed', 'label', 'key', 'interpolated', 'Typed', '', null, undefined, 4];
  for (let i = 0; i < 250; i++) {
    const raw: Record<string, unknown> = {};
    const v = pick(values), s = pick(sources);
    if (v !== undefined) raw.value = v;
    if (s !== undefined) raw.source = s;
    const meta = rt({ contourLevel: r() < 0.08 ? pick([null, 5, 'x', [3, 'typed']]) : raw, other: 'kept' });
    const d = new Dataset();
    d.setMetadata(meta);
    g.add('getContourLevel', [meta], () => getContourLevel(d));
  }
  for (let i = 0; i < 120; i++) {
    const before = rt(r() < 0.5 ? { errorRelation: { role: 'upper', of: 'A' } } : { contourLevel: { value: 1, source: 'key' } });
    const level: ContourLevel | null = r() < 0.2 ? null : { value: pick([2.5, -1, 0, NaN, Infinity, -Infinity, 1e-7]), source: pick(['typed', 'label', 'key', 'interpolated'] as const) };
    const d = new Dataset();
    d.setMetadata(before);
    g.add('setContourLevel', [before, level], () => {
      const refusal = setContourLevel(d, level);
      return { refusal, meta: d.getMetadata(), level: getContourLevel(d) };
    });
  }
  const texts = ['', '   ', '5', ' 5 ', '1,000', '5 kJ', '-2.5e3', '0x10', 'Infinity', '-Infinity', 'NaN', '1e400', '[1, 2]', '2020-01-01',
    '10/2', '12:30', '3^2', '.5', '5.', '+7', '1_000', '\u00a012\u00a0', '\t8\n', 'abc', '١٢', '1e-320', '007', '0b11', '-0'];
  for (const t of texts) g.add('parseContourLevel', [t], () => parseContourLevel(t));
  for (let i = 0; i < 60; i++) {
    const t = Array.from({ length: Math.floor(r() * 6) }, () => pick(['1', '2', '.', 'e', '-', ' ', 'x', '0', '/', ':', ','])).join('');
    g.add('parseContourLevel', [t], () => parseContourLevel(t));
  }
  g.write();
});
