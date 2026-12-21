import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import { CalibrationSession, XY_AXES_CONFIG, BAR_AXES_CONFIG } from '../calibrationSession.js';
import type { BarAxes } from '../../core/axes/bar.js';
import { walkCategoryAxis } from './helpers/categoryWalk.js';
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

describe('Find error bars on a bar chart', () => {
  /** Value 0 at y 500, 10 at y 100 (40 px a unit); bars 60 px wide; a black error bar on each, its lower half drawn
   * down into the blue bar. Bar 1: top at value 6, error 7.5 / 5; bar 2: top at value 4, error 5 / 3. */
  const W = 700, H = 560;
  const data = new Uint8ClampedArray(W * H * 4).fill(255);
  const paint = (c: number[], f: (x: number, y: number) => boolean) => {
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) if (f(x + 0.5, y + 0.5)) data.set([...c, 255], (y * W + x) * 4);
  };
  const vy = (v: number) => 500 - 40 * v;
  const bars = [{ x0: 130, top: 6, hi: 7.5, lo: 5 }, { x0: 280, top: 4, hi: 5, lo: 3 }];
  for (const b of bars) {
    const cx = b.x0 + 30;
    paint([31, 119, 180], (x, y) => x >= b.x0 && x <= b.x0 + 60 && y >= vy(b.top) && y <= 500);
    paint([20, 20, 20], (x, y) => Math.abs(x - cx) <= 0.75 && y >= vy(b.hi) && y <= vy(b.lo));
    paint([20, 20, 20], (x, y) => Math.abs(x - cx) <= 8 && (Math.abs(y - vy(b.hi)) <= 0.75 || Math.abs(y - vy(b.lo)) <= 0.75));
  }
  const img = { data, width: W, height: H };

  function barSession() {
    const s = new CalibrationSession<BarAxes>(BAR_AXES_CONFIG);
    s.handleCalibrationClick(80, 500);
    s.confirmCalibrationValues(['0']);
    s.handleCalibrationClick(80, 100);
    s.confirmCalibrationValues(['10']);
    walkCategoryAxis(s, { from: { x: 80, y: 500 }, to: { x: 680, y: 500 }, count: 4 });
    expect(s.runCalibration()).toBe(true);
    for (const b of bars) {
      s.addDataPoint(b.x0, 500); // a bar is captured as two opposite corners
      s.addDataPoint(b.x0 + 60, vy(b.top));
    }
    return s;
  }

  it('given black error bars drawn into blue bars, each bar gets its upper and its lower end, at the caps', () => {
    const s = barSession();
    const r = s.findErrorBars({ targetIndex: 0, baseName: 'SD', image: img });
    expect(r.refusal).toBeNull();
    expect(r.absent).toEqual([]);
    expect(r.found).toBe(4);
    const got = s.getResolvedErrorBars(0);
    expect(got).toHaveLength(2);
    got.forEach((g, i) => {
      expect(g.yUpper, `bar ${i + 1} upper`).toBeCloseTo(bars[i]!.hi, 1);
      expect(g.yLower, `bar ${i + 1} lower`).toBeCloseTo(bars[i]!.lo, 1);
    });
  });

  it('given a data area whose top edge cuts through an error bar, that bar\'s upper end is still found above it', () => {
    const s = barSession();
    // the top edge at value 7, below bar 1's upper cap at 7.5 (y 200 = value 7.5; y 220 = value 7)
    s.setDataArea({ x: 80, y: 220, width: 600, height: 280 });
    const r = s.findErrorBars({ targetIndex: 0, baseName: 'SD', image: img });
    expect(r.absent).toEqual([]);
    expect(s.getResolvedErrorBars(0)[0]!.yUpper).toBeCloseTo(7.5, 1);
  });

  it('and the whiskers are drawn from the middle of each bar\'s top, where the figure draws them', () => {
    const s = barSession();
    s.findErrorBars({ targetIndex: 0, baseName: 'SD', image: img });
    for (const w of s.getErrorWhiskers()) {
      expect([160, 310]).toContain(Math.round(w.bar.from.x));
      // and the cap is ON the error bar, so the whisker is upright, not leaning to the bar's corner (David's grouped
      // bar chart, 2026-12-20)
      expect(Math.abs(w.bar.to.x - w.bar.from.x), 'an upright whisker').toBeLessThan(0.01);
    }
  });
});

describe('Find error bars on outlined bars (David\'s Sales Forecast Accuracy figure, 2026-12-20)', () => {
  it('given light-blue bars with black outlines and black error bars, each bar gets both ends, and nothing is listed', () => {
    const W = 700, H = 560;
    const data = new Uint8ClampedArray(W * H * 4).fill(255);
    const paint = (c: number[], f: (x: number, y: number) => boolean) => {
      for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) if (f(x + 0.5, y + 0.5)) data.set([...c, 255], (y * W + x) * 4);
    };
    const vy = (v: number) => 500 - 40 * v;
    const bars = [{ x0: 130, top: 6, hi: 6.8, lo: 5.2 }, { x0: 280, top: 2, hi: 2.6, lo: 1.4 }];
    for (const b of bars) {
      const cx = b.x0 + 30;
      paint([20, 20, 20], (x, y) => x >= b.x0 - 1 && x <= b.x0 + 61 && y >= vy(b.top) - 1 && y <= 501);
      paint([170, 205, 232], (x, y) => x >= b.x0 + 1 && x <= b.x0 + 59 && y >= vy(b.top) + 1 && y <= 499);
      paint([20, 20, 20], (x, y) => Math.abs(x - cx) <= 0.9 && y >= vy(b.hi) && y <= vy(b.lo));
      paint([20, 20, 20], (x, y) => Math.abs(x - cx) <= 7 && (Math.abs(y - vy(b.hi)) <= 0.9 || Math.abs(y - vy(b.lo)) <= 0.9));
    }
    const s = new CalibrationSession<BarAxes>(BAR_AXES_CONFIG);
    s.handleCalibrationClick(80, 500);
    s.confirmCalibrationValues(['0']);
    s.handleCalibrationClick(80, 100);
    s.confirmCalibrationValues(['10']);
    walkCategoryAxis(s, { from: { x: 80, y: 500 }, to: { x: 680, y: 500 }, count: 4 });
    expect(s.runCalibration()).toBe(true);
    for (const b of bars) {
      s.addDataPoint(b.x0, 500);
      s.addDataPoint(b.x0 + 60, vy(b.top));
    }
    const r = s.findErrorBars({ targetIndex: 0, baseName: 'SD', image: { data, width: W, height: H } });
    expect(r.absent).toEqual([]);
    expect(r.found).toBe(4);
    s.getResolvedErrorBars(0).forEach((g, i) => {
      expect(g.yUpper, `bar ${i + 1} upper`).toBeCloseTo(bars[i]!.hi, 1);
      expect(g.yLower, `bar ${i + 1} lower`).toBeCloseTo(bars[i]!.lo, 1);
    });
  });
});

describe('Find error bars on a real seaborn bar chart (errorbar="sd": uncapped, dark gray, half inside the bar)', () => {
  // fixtures/errorbars/make.py renders it with seaborn 0.13 and writes the true pixels from matplotlib's transforms
  const fx = JSON.parse(readFileSync('engine/__tests__/fixtures/errorbars/sns-bar-sd.json', 'utf8'));
  const img = readPng('engine/__tests__/fixtures/errorbars/sns-bar-sd.png');
  // ⚑ An uncapped end is recorded where the figure's ink ends. matplotlib draws lines with PROJECTING ends by default
  // (rcParams lines.solid_capstyle), so the ink runs up to half a stem width (seaborn's ~3.75 px stem: ~1.9 px) past
  // the data; ggplot draws butt ends, exactly at it. The record keeps what is drawn; which convention to correct for
  // is open for David (docs/error-bars-design.md).
  it('given its four bars, each bar\'s upper and lower end are recorded within 1.5 px plus half a stem width, uncapped as they are', () => {
    const s = new CalibrationSession<BarAxes>(BAR_AXES_CONFIG);
    s.handleCalibrationClick(fx.cal.zero[0] - 60, fx.cal.zero[1]);
    s.confirmCalibrationValues(['0']);
    s.handleCalibrationClick(fx.cal.twenty[0] - 60, fx.cal.twenty[1]);
    s.confirmCalibrationValues(['20']);
    walkCategoryAxis(s, { from: { x: 60, y: fx.cal.zero[1] }, to: { x: 560, y: fx.cal.zero[1] }, count: 4 });
    expect(s.runCalibration()).toBe(true);
    for (const b of fx.bars) {
      s.addDataPoint(b.corner[0], b.corner[1]);
      s.addDataPoint(b.opposite[0], b.opposite[1]);
    }
    const r = s.findErrorBars({ targetIndex: 0, baseName: 'SD', image: img });
    expect(r.absent).toEqual([]);
    expect(r.found).toBe(8);
    const perPx = 20 / (fx.cal.zero[1] - fx.cal.twenty[1]);
    s.getResolvedErrorBars(0).forEach((g, i) => {
      expect(Math.abs(g.yUpper! - fx.bars[i].hiV) / perPx, `bar ${i + 1} upper, px`).toBeLessThan(1.5 + 1.9);
      expect(Math.abs(g.yLower! - fx.bars[i].loV) / perPx, `bar ${i + 1} lower, px`).toBeLessThan(1.5 + 1.9);
    });
  });
});

describe('Find error bars on David\'s Stata grouped bar chart (2026-12-20: outlined bars, thin gray whiskers, small caps)', () => {
  // the figure as he gave it; gridlines measured at y 198 (0) and 28 (80); Hispanic's three bars by their outlines
  const img = readPng('engine/__tests__/fixtures/errorbars/stata-grouped-bar.png');
  const session = () => {
    const s = new CalibrationSession<BarAxes>(BAR_AXES_CONFIG);
    s.handleCalibrationClick(30, 198);
    s.confirmCalibrationValues(['0']);
    s.handleCalibrationClick(30, 28);
    s.confirmCalibrationValues(['80']);
    walkCategoryAxis(s, { from: { x: 94, y: 198 }, to: { x: 346, y: 198 }, count: 3 });
    expect(s.runCalibration()).toBe(true);
    for (const [c, o] of [[[44, 101], [69, 198]], [[170, 101], [194, 198]], [[295, 96], [320, 198]]] as const) {
      s.addDataPoint(c[0], c[1]);
      s.addDataPoint(o[0], o[1]);
    }
    return s;
  };
  const value = (y: number) => ((198 - y) * 80) / 170;

  it('given the Middle bar\'s whisker, 6 px tall across the bar\'s top outline, both caps are found where they are drawn', () => {
    const s = session();
    s.findErrorBars({ targetIndex: 0, baseName: 'SD', image: img });
    const g = s.getResolvedErrorBars(0)[1]!;
    // the caps: y 97 and y 103 (4 px wide, 1 px stem through the outline at y 101)
    expect(Math.abs(g.yUpper! - value(97)), `upper ${g.yUpper}`).toBeLessThan(value(0) - value(1.5));
    expect(Math.abs(g.yLower! - value(103)), `lower ${g.yLower}`).toBeLessThan(value(0) - value(1.5));
  });

  it('given all three of Hispanic\'s bars, every end is found and none is listed', () => {
    const s = session();
    const r = s.findErrorBars({ targetIndex: 0, baseName: 'SD', image: img });
    expect(r.absent).toEqual([]);
    expect(r.found).toBe(6);
    // the whiskers' ink, measured: Low rows 94 to 106, High rows 72 to 119 (each end's cap row; row centers are +0.5)
    const bars = s.getResolvedErrorBars(0);
    for (const [i, top, bottom] of [[0, 94, 106], [2, 72, 119]] as const) {
      expect(Math.abs(bars[i]!.yUpper! - value(top + 0.5)), `bar ${i + 1} upper`).toBeLessThan(value(0) - value(1.5));
      expect(Math.abs(bars[i]!.yLower! - value(bottom + 0.5)), `bar ${i + 1} lower`).toBeLessThan(value(0) - value(1.5));
    }
  });

  it('given all four series, every whisker of 3 px or more is found within half a pixel of its ink', () => {
    // each bar: its outline's left x, top y and right x; its whisker's ink, top row and bottom row (measured; every
    // whisker the same gray, Asian Low and Black High running deep into their bars)
    const bars: Record<string, (readonly [number, number, number, number, number])[]> = {
      Hispanic: [[44, 101, 69, 94, 106], [170, 101, 194, 97, 103], [295, 96, 320, 72, 119]],
      Asian: [[69, 75, 94, 19, 130], [195, 80, 220, 68, 90], [320, 67, 345, 46, 88]],
      Black: [[94, 96, 119, 92, 100], [220, 95, 245, 85, 104], [345, 97, 371, 19, 174]],
    };
    const s = session();
    Object.entries(bars).forEach(([name, bs], k) => {
      const idx = k === 0 ? 0 : s.addDataset(name);
      s.setActiveDataset(idx);
      if (k > 0) for (const [x0, top, x1] of bs) { s.addDataPoint(x0, top); s.addDataPoint(x1, 198); }
      const r = s.findErrorBars({ targetIndex: idx, baseName: 'SD', image: img });
      expect(r.absent, name).toEqual([]);
      const got = s.getResolvedErrorBars(idx);
      bs.forEach(([, , , top, bottom], i) => {
        expect(Math.abs(got[i]!.yUpper! - value(top + 0.5)), `${name} ${i + 1} upper`).toBeLessThan(value(0) - value(0.5));
        expect(Math.abs(got[i]!.yLower! - value(bottom + 0.5)), `${name} ${i + 1} lower`).toBeLessThan(value(0) - value(0.5));
      });
    });
  });

  it('given White\'s whiskers, 4 px tall and less (two caps touching on the outline), they are listed in Places to check, not guessed', () => {
    const s = session();
    const idx = s.addDataset('White');
    s.setActiveDataset(idx);
    for (const [x0, top, x1] of [[119, 87, 144], [245, 86, 270], [371, 78, 396]] as const) { s.addDataPoint(x0, top); s.addDataPoint(x1, 198); }
    const r = s.findErrorBars({ targetIndex: idx, baseName: 'SD', image: img });
    expect(r.found).toBe(0);
    expect(r.absent.length).toBe(6);
  });

  // David, 2026-12-20: "if one measurement has an error bar, then the expectation is that ALL have one. And if one
  // cannot be detected, that should give a warning ... the expectation is that it is always there."
  it('given another series with error bars, White\'s undetected ends are EXPECTED: not detected, never "not drawn"', () => {
    const s = session();
    expect(s.findErrorBars({ targetIndex: 0, baseName: 'SD', image: img }).found).toBe(6);
    const idx = s.addDataset('White');
    s.setActiveDataset(idx);
    for (const [x0, top, x1] of [[119, 87, 144], [245, 86, 270], [371, 78, 396]] as const) { s.addDataPoint(x0, top); s.addDataPoint(x1, 198); }
    const r = s.findErrorBars({ targetIndex: idx, baseName: 'SD', image: img });
    expect(r.found).toBe(0);
    expect(r.expected).toBe(true);
  });

  it('given one end found in a series, every other end of that series is expected', () => {
    const s = session();
    const r = s.findErrorBars({ targetIndex: 0, baseName: 'SD', image: img });
    expect(r.expected).toBe(true);
  });

  it('given no error bar anywhere in the figure, none is expected', () => {
    const s = session();
    const blank = { width: img.width, height: img.height, data: new Uint8ClampedArray(img.width * img.height * 4).fill(255) };
    const r = s.findErrorBars({ targetIndex: 0, baseName: 'SD', image: blank });
    expect(r.found).toBe(0);
    expect(r.expected).toBe(false);
  });
});

describe('Find error bars on every series at once (David, 2026-12-21)', () => {
  /** Value 0 at y 500, 10 at y 100 (40 px a unit); three bars, each its own series. The first series' bar has no
   * error bar drawn; the other two each carry one, its lower half drawn down into the bar. */
  const W = 700, H = 560;
  const data = new Uint8ClampedArray(W * H * 4).fill(255);
  const paint = (c: number[], f: (x: number, y: number) => boolean) => {
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) if (f(x + 0.5, y + 0.5)) data.set([...c, 255], (y * W + x) * 4);
  };
  const vy = (v: number) => 500 - 40 * v;
  const bars = [{ x0: 130, top: 5, err: null }, { x0: 280, top: 6, err: { hi: 7.5, lo: 5 } }, { x0: 430, top: 4, err: { hi: 5, lo: 3 } }];
  for (const b of bars) {
    const cx = b.x0 + 30;
    paint([31, 119, 180], (x, y) => x >= b.x0 && x <= b.x0 + 60 && y >= vy(b.top) && y <= 500);
    if (!b.err) continue;
    const e = b.err;
    paint([20, 20, 20], (x, y) => Math.abs(x - cx) <= 0.75 && y >= vy(e.hi) && y <= vy(e.lo));
    paint([20, 20, 20], (x, y) => Math.abs(x - cx) <= 8 && (Math.abs(y - vy(e.hi)) <= 0.75 || Math.abs(y - vy(e.lo)) <= 0.75));
  }
  const img = { data, width: W, height: H };

  function threeSeries() {
    const s = new CalibrationSession<BarAxes>(BAR_AXES_CONFIG);
    s.handleCalibrationClick(80, 500);
    s.confirmCalibrationValues(['0']);
    s.handleCalibrationClick(80, 100);
    s.confirmCalibrationValues(['10']);
    walkCategoryAxis(s, { from: { x: 80, y: 500 }, to: { x: 680, y: 500 }, count: 4 });
    expect(s.runCalibration()).toBe(true);
    bars.forEach((b, i) => {
      if (i > 0) s.setActiveDataset(s.addDataset());
      s.addDataPoint(b.x0, 500);
      s.addDataPoint(b.x0 + 60, vy(b.top));
    });
    s.addDataset(); // a fourth series with no points
    return s;
  }

  it('given three series, one press records each series\' error bars into that series\' own columns', () => {
    const s = threeSeries();
    const r = s.findErrorBarsEverySeries({ baseName: 'SD', image: img });
    expect(r.refusal).toBeNull();
    for (const i of [1, 2]) {
      const got = s.getResolvedErrorBars(i);
      expect(got, `series ${i + 1}`).toHaveLength(1);
      expect(got[0]!.yUpper).toBeCloseTo(bars[i]!.err!.hi, 1);
      expect(got[0]!.yLower).toBeCloseTo(bars[i]!.err!.lo, 1);
    }
    expect(r.series.map((x) => [x.name, x.found])).toEqual([['Series 1', 0], ['Series 2', 2], ['Series 3', 2]]);
  });

  it('given a series with no points, it is passed over, not refused', () => {
    const r = threeSeries().findErrorBarsEverySeries({ baseName: 'SD', image: img });
    expect(r.series.map((x) => x.name)).not.toContain('Series 4');
  });

  it('given error bars found in a later series, the first series\' missing ends are expected, never "not drawn"', () => {
    const r = threeSeries().findErrorBarsEverySeries({ baseName: 'SD', image: img });
    expect(r.expected).toBe(true);
    expect(r.series[0]!.absent.map((a) => a.side)).toEqual(['upper', 'lower']);
  });

  it('given a cap the user already dragged in one series, it is left where they put it', () => {
    const s = threeSeries();
    const datum = s.getDatasets()[1]!.getAllPixels()[0]!; // the bar's carrier, slot 0, where a cap drag starts
    expect(s.captureErrorCap({ targetIndex: 1, datumPixel: datum, capPixel: { x: 310, y: vy(8) }, baseName: 'SD' })).toBeNull();
    const r = s.findErrorBarsEverySeries({ baseName: 'SD', image: img });
    expect(r.series[1]!.kept).toBe(2); // the dragged upper and its mirrored lower
    expect(s.getResolvedErrorBars(1)[0]!.yUpper).toBeCloseTo(8, 1);
  });

  it('given no name for the error, it asks for one, once, as the single-series press does', () => {
    const r = threeSeries().findErrorBarsEverySeries({ baseName: ' ', image: img });
    expect(r.refusal).toMatch(/Name the error first/);
  });

  it('and the series the user was working on stays the active one', () => {
    const s = threeSeries();
    s.setActiveDataset(0);
    s.findErrorBarsEverySeries({ baseName: 'SD', image: img });
    expect(s.getActiveDatasetIndex()).toBe(0);
  });
});
