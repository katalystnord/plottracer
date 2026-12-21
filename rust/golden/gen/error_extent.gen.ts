import { test } from 'vitest';
import {
  ERROR_EXTENT_SLOTS, ownSlotCount, errorGroupCount, hasErrorSlots, slotForRole, roleForSlot, ownSlotNames,
  errorTailNames, errorSlotNames, errorBarsFromTuples, deltasFromBar,
} from '../../../algorithms/errorExtent';
import { ERROR_ROLES, type ErrorBarPoint } from '../../../algorithms/errorBar';
import { Golden, rng } from './_golden';

test('golden: algorithms/error_extent', () => {
  const g = new Golden('error_extent');
  const r = rng(12);
  g.add('ERROR_EXTENT_SLOTS', [], () => ERROR_EXTENT_SLOTS);
  const words = ['Value', 'SD upper', 'SD lower', 'SD left', 'SD right', 'upper', 'lower', 'left', 'right', 'UPPER',
    '  ci95   Lower ', 'Bar start', 'Bar end', 'Corner', 'Opposite corner', 'Whisker Lo', 'Q1', 'Median', 'Q3',
    'Whisker Hi', 'Min', 'Max', '', ' ', 'upperx', 'Min SD right', 'Max SD left', 'a\u00a0upper', 'b\u2003lower',
    'c\u0085left', 'd\ufeffright', '\ufeffright'];
  const lists: string[][] = [
    ERROR_EXTENT_SLOTS as string[],
    errorSlotNames('SD'),
    errorSlotNames('CI95', ['Bar start', 'Bar end']),
    errorSlotNames('SD', ['Min', 'Max'], ['Min', 'Max']),
    errorSlotNames('', ['Corner', 'Opposite corner']),
    ['Whisker Lo', 'Q1', 'Median', 'Q3', 'Whisker Hi'],
    ['upper', 'lower', 'left', 'right'],
    ['x', 'upper', 'lower', 'left', 'right', 'upper', 'lower', 'left', 'right'],
    [],
  ];
  for (let i = 0; i < 150; i++) {
    const len = Math.floor(r() * 11);
    if (r() < 0.5) lists.push(Array.from({ length: len }, () => words[Math.floor(r() * words.length)]!));
    else {
      const own = Array.from({ length: Math.floor(r() * 3) }, () => words[Math.floor(r() * words.length)]!);
      const groups = Array.from({ length: Math.floor(r() * 3) }, () => words[Math.floor(r() * words.length)]!);
      const base = words[Math.floor(r() * words.length)]!;
      g.add('errorSlotNames', [base, own, groups], () => errorSlotNames(base, own, groups));
      lists.push(errorSlotNames(base, own, groups));
    }
  }
  g.add('errorSlotNames', ['  ', ['Value'], ['']], () => errorSlotNames('  ', ['Value'], ['']));
  for (const l of lists) {
    g.add('ownSlotCount', [l], () => ownSlotCount(l));
    g.add('errorGroupCount', [l], () => errorGroupCount(l));
    g.add('hasErrorSlots', [l], () => hasErrorSlots(l));
    g.add('ownSlotNames', [l], () => ownSlotNames(l));
    g.add('errorTailNames', [l], () => errorTailNames(l));
    for (const role of ERROR_ROLES) for (const vi of [0, 1, 2]) g.add('slotForRole', [role, l, vi], () => slotForRole(role, l, vi));
    for (let s = -1; s < l.length + 2; s++) g.add('roleForSlot', [s, l], () => roleForSlot(s, l));
  }
  // errorBarsFromTuples: pixels resolved through a table with holes (null) and indices past its end
  for (let i = 0; i < 250; i++) {
    const l = lists[Math.floor(r() * lists.length)]!;
    const pixels = Array.from({ length: 8 }, () => (r() < 0.2 ? null : { x: Math.round(r() * 100), y: Math.round(r() * 100) }));
    const tuples = Array.from({ length: Math.floor(r() * 5) }, () =>
      Array.from({ length: Math.floor(r() * (l.length + 2)) }, () => (r() < 0.25 ? null : Math.floor(r() * 10))));
    g.add('errorBarsFromTuples', [tuples, pixels, l], () => errorBarsFromTuples(tuples, (k) => pixels[k] ?? null, l));
  }
  const opt = () => (r() < 0.3 ? undefined : Math.round((r() - 0.5) * 100) / 4);
  for (let i = 0; i < 200; i++) {
    const bar: ErrorBarPoint = { x: Math.round(r() * 50) };
    for (const k of ['y', 'yUpper', 'yLower', 'xLeft', 'xRight'] as const) { const v = opt(); if (v !== undefined) bar[k] = v; }
    g.add('deltasFromBar', [bar], () => deltasFromBar(bar));
  }
  g.write();
});
