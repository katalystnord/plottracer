import { test, vi } from 'vitest';
import { parseSingleValue, parsePlainNumber, toPixel, copyMetadata } from '../../../core/axes/axesShared';
import { ImageAxes } from '../../../core/axes/image';
import { Golden } from './_golden';

/** Numbers as { n }, so a typed "NaN" text and the number NaN stay apart. */
const val = (v: unknown): unknown => (typeof v === 'number' ? { n: v } : v === undefined ? null : v);
const NOW = Date.UTC(2024, 2, 5, 12);

/** axes/axesShared.ts and axes/image.ts (whose whole behavior is a handful of constants and an identity). */
test('golden: model/axes/axes_shared', () => {
  const g = new Golden('axes_shared');
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  try {
    const inputs: unknown[] = [
      null, undefined, '', ' ', '0', '10', ' 5 ', '-2.5', '1e3', '0x10', 'abc', '12abc', '2^3', '2024/01/01', '2024/01/01 12:30',
      '12:30', '12:30:45', '10/2', '[1, 2]', '[2024/1/1, 2024/1/2]', 'Infinity', '1e999', '-0', 0, -0, 7, -1.5, NaN, Infinity,
      1e21, '2021/02/29', '24:00', '\u00a03\u00a0',
    ];
    for (const input of inputs) {
      g.add('parseSingleValue', { input: val(input), now: NOW }, () => parseSingleValue(input));
      g.add('parsePlainNumber', { input: val(input), now: NOW }, () => parsePlainNumber(input));
    }
  } finally {
    vi.useRealTimers();
  }
  for (const v of [0, 1, -1, 300, 1.25, -7.5, NaN, Infinity, -Infinity, 1e21, 5e-324]) g.add('toPixel', [v], () => toPixel(v));
  for (const m of [null, undefined, {}, { a: 1, b: 'x', c: [1, { d: null }], e: true }]) g.add('copyMetadata', [m ?? null], () => copyMetadata(m));

  const a = new ImageAxes();
  const meta = { label: 'figure 2', n: 3 };
  a.setMetadata(meta);
  meta.n = 4;
  g.add('image', [[[0, 0], [10.5, -3], [NaN, 1e9]]], () => ({
    isCalibrated: a.isCalibrated(),
    calibrate: a.calibrate(),
    readings: [[0, 0], [10.5, -3], [NaN, 1e9]].map(([x, y]) => a.pixelToData(x!, y!)),
    inverse: [[0, 0], [10.5, -3]].map(([x, y]) => a.dataToPixel(x!, y!)),
    metadata: a.getMetadata(),
    required: a.numCalibrationPointsRequired(),
    dims: a.getDimensions(),
    labels: a.getAxesLabels(),
    name: a.name,
  }));
  g.write();
});
