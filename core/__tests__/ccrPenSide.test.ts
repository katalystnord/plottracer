import { describe, expect, it } from 'vitest';
import { CircularChartRecorderAxes, type RotationDirection } from '../axes/circularChartRecorder.js';
import { Calibration } from '../calibration.js';

/**
 * ⚑⚑ THE PEN'S ARC CAN LIE ON EITHER SIDE OF THE LINE FROM THE CHART'S CENTER TO THE PEN'S PIVOT, and the rotation
 * direction says nothing about which. `pixelToData` used to tie the two together: anticlockwise assumed one side,
 * clockwise the other, so two of the four combinations read every point off the center line wrong by twice the
 * pen's angle (found by upstream WebPlotDigitizer, ca6fcce3, 2026-12-18; our port carried the same branches).
 *
 * The older tests could not see it: the pen-arc points they read sit ON the center line, where the pen's angle is
 * zero and both sides agree. These read the arc's middle, where they do not.
 *
 * Geometry (hand-derived): chart center (0,150); pen pivot (150,150), pen radius 50. The T0 arc runs from
 * (200,150) through its middle to (100,150): through (150,100) above the center line, or (150,200) below it.
 * The T0 points are given to calibrate in the app's order: (T0,R0), (T0,R1), (T0,R2), then (T1,R2), (T2,R2).
 */
function chart(side: 'above' | 'below', direction: RotationDirection): CircularChartRecorderAxes {
  const midY = side === 'above' ? 100 : 200;
  const cal = new Calibration(2);
  cal.addPoint(200, 150, '0', '0'); // (T0,R0)
  cal.addPoint(150, midY, '', ''); // (T0,R1), the arc's middle
  cal.addPoint(100, 150, '', '100'); // (T0,R2)
  cal.addPoint(0, 250, '', ''); // (T1,R2)
  cal.addPoint(0, 50, '', ''); // (T2,R2)
  const axes = new CircularChartRecorderAxes();
  expect(axes.calibrate(cal, '0', 'week', direction)).toBe(true);
  return axes;
}

const WEEK_MS = 7 * 24 * 3600 * 1000;
const turn = (axes: CircularChartRecorderAxes, x: number, y: number): number =>
  (((axes.pixelToData(x, y)[0]! - axes.tStart!) / WEEK_MS) % 1 + 1) % 1;

/** The paper turned by `deg` about the chart's center (0,150); positive is clockwise on screen (y down). */
function turned(x: number, y: number, deg: number): [number, number] {
  const a = (deg * Math.PI) / 180;
  const dx = x - 0, dy = y - 150;
  return [dx * Math.cos(a) - dy * Math.sin(a), 150 + dx * Math.sin(a) + dy * Math.cos(a)];
}

/** Fraction of a turn, compared on the circle so 0.9999999 and 0 agree. */
const closeOnCircle = (got: number, want: number) => expect(Math.min(Math.abs(got - want), 1 - Math.abs(got - want))).toBeLessThan(1e-9);

describe('a circular chart recorder reads the pen arc on whichever side it lies', () => {
  for (const side of ['above', 'below'] as const) {
    const midY = side === 'above' ? 100 : 200;
    for (const direction of ['anticlockwise', 'clockwise'] as const) {
      it(`the middle of the T0 arc reads T0: arc ${side} the center line, chart turning ${direction}`, () => {
        closeOnCircle(turn(chart(side, direction), 150, midY), 0);
      });

      it(`ink a quarter turn on from the T0 arc reads a quarter of the period: arc ${side}, ${direction}`, () => {
        // A chart turning anticlockwise carries earlier ink anticlockwise, so later ink lies clockwise of it on the
        // paper (and the other way round), the convention the older tests pin with points on the center line.
        const [x, y] = turned(150, midY, direction === 'anticlockwise' ? 90 : -90);
        closeOnCircle(turn(chart(side, direction), x, y), 0.25);
      });
    }
  }
});

describe('a circular chart recorder point just past the pen\'s reach', () => {
  // The pen (pivot 150 from the center, radius 50) reaches radii 100 to 200; a point at 201 is one pixel out.
  it('is read at the end of the pen\'s arc, as WebPlotDigitizer does, not as NaN', () => {
    const axes = chart('above', 'anticlockwise');
    const [time, value] = axes.pixelToData(201, 150);
    expect(Number.isFinite(time)).toBe(true);
    expect(Number.isFinite(value)).toBe(true);
    closeOnCircle(turn(axes, 201, 150), turn(axes, 200, 150));
  });
});
