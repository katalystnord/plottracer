import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import { CalibrationSession, XY_AXES_CONFIG } from '../calibrationSession.js';
import { readPng } from './helpers/readPng.js';

/**
 * Find error bars (v2.9, proposed 2026-12-19, not yet agreed with David): the session records, through the drag's own
 * write path, each end the figure draws, and says which sides have none. Cases are named for what the user sees.
 */

const t = JSON.parse(readFileSync('samples/errorbar-failure-time-asymmetric.truth.json', 'utf8'));
const img = readPng('samples/errorbar-failure-time-asymmetric.png');
const a = t.calibration.anchors;
const px = (x: number) => a.x1.px + ((x - a.x1.value) / (a.x2.value - a.x1.value)) * (a.x2.px - a.x1.px);
const py = (y: number) => a.y1.py + ((y - a.y1.value) / (a.y2.value - a.y1.value)) * (a.y2.py - a.y1.py);
const points = t.series[0].points as { x: number; y: number; yUpper: number; yLower: number }[];

function calibrated() {
  const s = new CalibrationSession(XY_AXES_CONFIG);
  for (const k of ['x1', 'x2', 'y1', 'y2'] as const) {
    s.handleCalibrationClick(a[k].px, a[k].py);
    s.confirmCalibrationValues([String(a[k].value)]);
  }
  s.runCalibration();
  for (const p of points) s.addDataPoint(px(p.x), py(p.y));
  return s;
}

describe('Find error bars', () => {
  it('given the asymmetric figure with its seven points, every upper and lower end is recorded within 1.5 px of its true value', () => {
    const s = calibrated();
    const r = s.findErrorBars({ targetIndex: 0, baseName: '95% CI', image: img });
    expect(r.refusal).toBeNull();
    expect(r.absent).toEqual([]);
    expect(r.found).toBe(14);
    const bars = s.getResolvedErrorBars(0);
    points.forEach((p, i) => {
      expect(Math.abs(py(bars[i]!.yUpper!) - py(p.yUpper)), `upper at x = ${p.x}`).toBeLessThan(1.5);
      expect(Math.abs(py(bars[i]!.yLower!) - py(p.yLower)), `lower at x = ${p.x}`).toBeLessThan(1.5);
    });
  });

  it('given a cap the user already dragged, finding leaves it where they put it', () => {
    const s = calibrated();
    const d = { x: px(points[0]!.x), y: py(points[0]!.y) };
    expect(s.captureErrorCap({ targetIndex: 0, datumPixel: d, capPixel: { x: d.x, y: py(1000) }, baseName: '95% CI' })).toBeNull();
    const r = s.findErrorBars({ targetIndex: 0, baseName: '95% CI', image: img });
    expect(r.kept).toBe(2); // the dragged upper and its mirrored lower
    expect(s.getResolvedErrorBars(0)[0]!.yUpper).toBeCloseTo(1000, 0);
    expect(r.found).toBe(12);
  });

  it('given a point with no bar drawn, nothing is recorded for it and both its sides are reported absent', () => {
    const s = calibrated();
    s.addDataPoint(px(212), py(1000)); // empty paper, inside the plot
    const r = s.findErrorBars({ targetIndex: 0, baseName: '95% CI', image: img });
    expect(r.found).toBe(14);
    expect(r.absent.map((x) => x.side).sort()).toEqual(['lower', 'upper']);
    expect(s.getResolvedErrorBars(0)[7]?.yUpper).toBeUndefined();
  });

  it('given no name yet, it asks for one, as the drag does', () => {
    const s = calibrated();
    expect(s.findErrorBars({ targetIndex: 0, baseName: ' ', image: img }).refusal).toMatch(/Name the error first/);
  });
});
