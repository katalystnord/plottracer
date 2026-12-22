import { test } from 'vitest';
import { Calibration } from '../../../core/calibration';
import { barInterval, barSeating, nearEndIsFirst, BASELINE_TOLERANCE_PX } from '../../../core/barInterval';
import { BarAxes } from '../../../core/axes/bar';
import { Golden, rng } from './_golden';

test('golden: model/bar_interval', () => {
  const g = new Golden('bar_interval');
  const r = rng(1616);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;
  g.add('BASELINE_TOLERANCE_PX', [], () => BASELINE_TOLERANCE_PX);

  const v = () => (r() < 0.25 ? pick([0, -0, 1, -1, 0.03, -0.03, 5, NaN, Infinity, -Infinity, 10]) : Math.round((r() - 0.4) * 2000) / 100);
  for (let i = 0; i < 600; i++) {
    const v1 = v(), v2 = v(), b = r() < 0.6 ? 0 : v();
    const res = r() < 0.2 ? pick([0, -1, NaN, Infinity, 0.05]) : r() * 0.2;
    g.add('nearEndIsFirst', [v1, v2, b], () => nearEndIsFirst(v1, v2, b));
    g.add('barInterval', [v1, v2, b, res], () => barInterval(v1, v2, b, res));
  }
  // The seating measurement through a real Bar axis (value axis 0..top over the given pixels, optionally log).
  for (let i = 0; i < 300; i++) {
    const log = r() < 0.3;
    const top = log ? pick(['100', '1000']) : pick(['10', '100', '1']);
    const y0 = 500 + int(100), y1 = 50 + int(100);
    const cal = new Calibration(2);
    cal.addPoint(100, y0, '', log ? '1' : '0');
    cal.addPoint(100, y1, '', top);
    const axes = new BarAxes();
    axes.calibrate(cal, log, false);
    const end = () => {
      const py = r() < 0.4 ? y0 + (r() - 0.5) * 6 : y1 + r() * (y0 - y1) * 1.2;
      return { value: axes.pixelToData(100, py)[0]!, px: 100, py };
    };
    const a = end(), b = end();
    const baseline = log ? 1 : pick([0, 0, 2, -1]);
    g.add('barSeating', { log, top, y0, y1, a, b, baseline }, () => barSeating(a, b, baseline, axes));
  }
  g.write();
});
