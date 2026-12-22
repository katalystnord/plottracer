import { test, vi } from 'vitest';
import { Calibration } from '../../../core/calibration';
import { CircularChartRecorderAxes, type RotationDirection, type RotationTime } from '../../../core/axes/circularChartRecorder';
import { Golden, rng } from './_golden';

type Slot = number | string | null | undefined;
const slot = (v: Slot): unknown => (typeof v === 'number' ? { n: v } : v === undefined ? null : v);

/**
 * One period is counted on the LOCAL calendar, so this is run once per zone, like date_conversion:
 *
 *   TZ=UTC              npx vitest run --config rust/golden/vitest.golden.config.ts circular_chart_recorder
 *   TZ=Europe/Stockholm npx vitest run --config rust/golden/vitest.golden.config.ts circular_chart_recorder
 */
const ZONES: Record<string, string> = { UTC: 'utc', 'Europe/Stockholm': 'stockholm' };
const NOW = Date.UTC(2024, 2, 5, 12);

test('golden: model/axes/circular_chart_recorder', () => {
  const tz = process.env.TZ ?? '';
  const suffix = ZONES[tz];
  if (!suffix) throw new Error(`set TZ to one of ${Object.keys(ZONES).join(', ')} (got "${tz}")`);
  const g = new Golden(`circular_chart_recorder_${suffix}`);
  const r = rng(1414);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  try {
    const emit = (pts: [number, number, Slot, Slot][], start: string | undefined, time: string, dir: string, pixels: [number, number][]) => {
      const cal = new Calibration(2);
      for (const [px, py, dx, dy] of pts) cal.addPoint(px, py, dx as string, dy as string);
      const input = { points: pts.map(([px, py, dx, dy]) => [px, py, slot(dx), slot(dy)]), start: start ?? null, time, dir, pixels, now: NOW };
      g.add('ccr', input, () => {
        const a = new CircularChartRecorderAxes();
        const ok = a.calibrate(cal, start as string, time as RotationTime, dir as RotationDirection);
        return {
          ok,
          isCalibrated: a.isCalibrated(),
          fields: {
            xChart: a.xChart, yChart: a.yChart, xPen: a.xPen, yPen: a.yPen, rPen: a.rPen, rMax: a.rMax, rMin: a.rMin,
            rMinPx: a.rMinPx, rMaxPx: a.rMaxPx, chartToPenDist: a.chartToPenDist, thetac0: a.thetac0, penSide: a.penSide,
            thetaStartOffset: a.thetaStartOffset, timeFormat: a.timeFormat, time0: a.time0, timeMax: a.timeMax,
            tStart: a.tStart, tEnd: a.tEnd,
          },
          startTime: a.getStartTime(),
          rotationTime: a.getRotationTime(),
          rotationDirection: a.getRotationDirection(),
          dateFormat: [a.getInitialDateFormat(0), a.getInitialDateFormat(1)],
          readings: pixels.map(([x, y]) => a.pixelToData(x, y)),
        };
      });
    };

    // The unit tests' disc.
    const disc: [number, number, Slot, Slot][] = [[200, 150, '2024/01/01 00:00', '0'], [150, 100, '', ''], [100, 150, '', '100'], [0, 250, '', ''], [0, 50, '', '']];
    const discPixels: [number, number][] = [[200, 150], [150, 100], [100, 150], [0, 250], [0, 50], [50, 150], [-50, 150], [0, 150]];
    for (const start of ['2024/01/01 00:00', '2024/06/15 12:30', '0', '12:30', 'abc', undefined]) {
      for (const time of ['week', 'day', 'month']) {
        for (const dir of ['anticlockwise', 'clockwise']) emit(disc, start, time, dir, discPixels);
      }
    }
    emit([[200, 150, '0', '0'], [150, 100, '', ''], [100, 150, '', '100'], [0, 250, '', ''], [0, 50, '', '']], '0', 'week', 'anticlockwise', discPixels);
    emit(disc.slice(0, 2), '0', 'week', 'anticlockwise', discPixels);

    // Starts that cross the clock changes, where a local week is 167 or 169 hours (in Stockholm).
    const dstStarts = ['2024/03/24 01:30', '2024/03/30 01:30', '2024/10/20 00:30', '2024/10/26 00:30', '2024/03/31 00:30', '2024/10/27 00:30', '2024/10/27 01:30'];

    for (let c = 0; c < 500; c++) {
      // A disc: chart center C, outer radius R, pen pivot P at distance D with pen arm length L.
      const cx = 300 + (r() - 0.5) * 100, cy = 300 + (r() - 0.5) * 100, R = 150 + r() * 100;
      const pa = r() * 2 * Math.PI, D = R * (0.8 + r() * 0.6), L = D * (0.6 + r() * 0.5);
      const px0 = cx + D * Math.cos(pa), py0 = cy + D * Math.sin(pa);
      const side = r() < 0.5 ? 1 : -1;
      // The point on the pen arc at distance rho from C (law of cosines), on the chosen side.
      const onArc = (rho: number): [number, number] | null => {
        const cosA = (D * D + rho * rho - L * L) / (2 * D * rho);
        if (!(cosA >= -1 && cosA <= 1)) return null;
        const a = pa + side * Math.acos(cosA);
        return [Math.round((cx + rho * Math.cos(a)) * 100) / 100, Math.round((cy + rho * Math.sin(a)) * 100) / 100];
      };
      const rMinPx = R * (0.15 + r() * 0.3);
      const a0 = onArc(rMinPx), a1 = onArc((rMinPx + R) / 2), a2 = onArc(R);
      if (!a0 || !a1 || !a2) continue;
      const t3 = r() * 2 * Math.PI, t4 = t3 + 1 + r() * 3;
      const p3: [number, number] = [Math.round((cx + R * Math.cos(t3)) * 100) / 100, Math.round((cy + R * Math.sin(t3)) * 100) / 100];
      const p4: [number, number] = [Math.round((cx + R * Math.cos(t4)) * 100) / 100, Math.round((cy + R * Math.sin(t4)) * 100) / 100];
      const t0 = pick([...dstStarts, '2024/01/01 00:00', '2023/12/31 23:00', '2024/07/01', '2025/03/30 01:00', '0', '1000', '12:30', '2024/02/29 12:00']);
      const start = pick([t0, t0, ...dstStarts, '2024/01/03 06:00', '12:30', '0', '', 'abc']);
      const pts: [number, number, Slot, Slot][] = [[...a0, t0, pick(['0', 0, '-20'])], [...a1, '', ''], [...a2, '', pick(['100', 100, '50.5'])], [...p3, '', ''], [...p4, '', '']];
      const m = r();
      if (m < 0.04) pts.pop();
      else if (m < 0.08) pts[2]![3] = pts[0]![3];
      else if (m < 0.12) pts[0]![3] = pick(['abc', '', '2024/01/01']);
      else if (m < 0.15) pts[0]![2] = pick(['abc', '', null, '[1, 2]']);
      else if (m < 0.18) { pts[1]![0] = pts[0]![0]; pts[1]![1] = pts[0]![1]; }
      else if (m < 0.21) { pts[4]![0] = (pts[2]![0] + pts[3]![0]) / 2; pts[4]![1] = (pts[2]![1] + pts[3]![1]) / 2; }
      const pixels: [number, number][] = pts.map((p) => [p[0], p[1]]);
      for (let k = 0; k < 6; k++) {
        const a = r() * 2 * Math.PI, rho = r() * R * 1.1;
        pixels.push([cx + rho * Math.cos(a), cy + rho * Math.sin(a)]);
      }
      pixels.push([cx, cy]);
      emit(pts, start, pick(['week', 'week', 'day', 'hour']), pick(['anticlockwise', 'clockwise']), pixels);
    }
  } finally {
    vi.useRealTimers();
  }
  g.write();
});
