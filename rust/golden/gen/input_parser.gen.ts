import { test, vi } from 'vitest';
import { InputParser } from '../../../core/inputParser';
import { Golden, rng } from './_golden';

/** "Now" is pinned to noon UTC, the same calendar date in every zone near Europe; date_conversion covers zones. */
const NOW = Date.UTC(2024, 2, 5, 12);

test('golden: model/input_parser', () => {
  const g = new Golden('input_parser');
  const r = rng(404);
  const int = (n: number) => Math.floor(r() * n);
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  try {
    const fixed: unknown[] = [
      null, undefined, '', '   ', '  ^  ', '0', '01:02:03', '0.5', '10', '1,000', '10/2', '10:30', '[1, 2', '1, 2]',
      '[1, 2, 3]', '1.2.3', '12:30', '[12:30, 13:45]', '1e3', '[1 kg, 2]', '2^3', '2+3', '2019/01/01', '2019/03/07 04:05:06',
      '2021/02/29', '2024', '2024-01-01', '2024/01/01', '[2024/01/01, 2024/01/02]', '2*3', '  42  ', ' 42 ', '42', '-5',
      '5%', '5 kg', '[a, b]', 'abc', '[abc, def]', '0x10', '[0x10, 0b11]', 'Infinity', '[Infinity, 1]', '[]', '[ ]', '[,]',
      '[1,,2]', ']1, 2[', '[/1, 2]', '[1/2, 3]', '/[1, 2]', ':[1]', '[[1, 2]]', '[1, 2]x', 'x[1, 2]', '[ 3 ]', '[2024/1/1]',
      '[12:30]', '[, 2024/1/1]', '1e999', '-1e999', '\u00a07\u00a0', '[\u00a07, 8]', '.5', '5.', '-0', '[ -0 ]',
      0, -0, 1, -2.5, 1e21, NaN, Infinity, -Infinity, 5e-324,
    ];
    const atoms = ['1', '-2', '3.5', 'x', '', ' ', '1e2', '0x1f', 'Infinity', '2024/1/1', '12:30', '/', ':', '^', ',', '[', ']'];
    const inputs = [...fixed];
    for (let i = 0; i < 500; i++) {
      let s = '';
      for (let k = int(6); k >= 0; k--) s += atoms[int(atoms.length)];
      inputs.push(r() < 0.3 ? `[${s}]` : s);
    }
    for (let i = 0; i < 100; i++) inputs.push((r() - 0.5) * 10 ** int(12));
    // One parser for every input, as the axes reuse theirs: the flags must describe only the latest call.
    const p = new InputParser();
    for (const input of inputs) {
      g.add('parse', { input: typeof input === 'number' ? { num: input } : input, now: NOW }, () => {
        const result = p.parse(input);
        return { result, isValid: p.isValid, isDate: p.isDate, formatting: p.formatting, isArray: p.isArray };
      });
    }
  } finally {
    vi.useRealTimers();
  }
  g.write();
});
