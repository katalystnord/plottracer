import { test } from 'vitest';
import { Calibration } from '../../../core/calibration';
import { isReshaped, valueCells, valueColumnNames } from '../../../engine/valueColumns';
import { ALL_AXES_TYPE_CONFIGS, type AxesTypeConfig, type CalibratedAxes, type DataPointView } from '../../../engine/axesTypeConfigs';
import { Golden, rng } from './_golden';

type Pt = [number, number, string | null, string | null, string | null];

/** One calibration per type that builds, so the value columns are read through real axes. */
const CALS: Record<string, { dims: number; pts: Pt[]; options: Record<string, string>; globals: Record<string, string> }> = {
  xy: { dims: 2, pts: [[100, 400, '0', null, null], [500, 400, '10', null, null], [100, 400, null, '0', null], [100, 50, null, '100', null]], options: {}, globals: {} },
  bar: { dims: 3, pts: [[60, 400, null, '0', null], [60, 80, null, '100', null], [90, 410, null, null, null], [480, 410, null, null, '5']], options: {}, globals: {} },
  polar: { dims: 2, pts: [[300, 300, null, null, null], [400, 300, '5', '0', null], [500, 300, '10', null, null]], options: { isDegrees: 'true', isCircular: 'true' }, globals: {} },
  ternary: { dims: 3, pts: [[100, 400, null, null, 'A'], [500, 400, null, null, 'B'], [300, 60, null, null, 'C']], options: { isRange100: 'true' }, globals: {} },
  map: { dims: 2, pts: [[100, 200, null, null, null], [400, 200, '10', null, null]], options: {}, globals: {} },
  ccr: { dims: 2, pts: [[200, 150, '2024/01/01 00:00', '0', null], [150, 100, '', '', null], [100, 150, '', '100', null], [0, 250, '', '', null], [0, 50, '', '', null]], options: {}, globals: { startTime: '2024/01/01 00:00' } },
  spider: { dims: 3, pts: [[300, 300, null, '0', null], [300, 200, '10', null, 'A'], [390, 350, '10', null, 'B'], [210, 350, '10', null, 'C']], options: {}, globals: {} },
  pie: { dims: 2, pts: [[450, 300, null, null, null], [300, 450, null, null, null], [150, 300, null, null, null], [300, 150, null, null, null]], options: {}, globals: { total: '100', sweep: '360' } },
};

test('golden: engine/value_columns', () => {
  const g = new Golden('engine_value_columns');
  const r = rng(202);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: readonly T[]): T => xs[int(xs.length)]!;
  if (process.env.TZ !== 'UTC') throw new Error('run with TZ=UTC: the chart recorder reads its times in the process zone');
  for (const c of ALL_AXES_TYPE_CONFIGS as readonly AxesTypeConfig<CalibratedAxes>[]) {
    const base = c.id === 'stacked' || c.id === 'categorical' || c.id === 'span' || c.id === 'boxplot' || c.id === 'candlestick' ? 'bar' : c.id === 'histogram' || c.id === 'heatmap' || c.id === 'contour' ? 'xy' : c.id;
    const spec = CALS[base]!;
    const cal = new Calibration(spec.dims);
    for (const [px, py, dx, dy, dz] of spec.pts) cal.addPoint(px, py, dx as string, dy as string, dz as string);
    const built = c.buildAxes(cal, { options: spec.options, globalValues: spec.globals, imageHeight: 500 });
    if ('error' in built) throw new Error(`${c.id}: ${built.error}`);
    const axes = built.axes;
    const input0 = { id: c.id, dims: spec.dims, points: spec.pts, options: spec.options, globals: spec.globals };
    for (let k = 0; k < 40; k++) {
      const slotNames = Array.from({ length: pick([0, 1, 2, 2, 4, 5, 5]) }, (_, i) => pick(['Corner', 'Q1', 'Low', 'Bin start', `Slot ${i}`]));
      g.add('isReshaped', { ...input0, slotNames }, () => isReshaped(c, slotNames));
      g.add('valueColumnNames', { ...input0, slotNames, withAxes: true }, () => valueColumnNames(c, slotNames, axes));
      g.add('valueColumnNames', { ...input0, slotNames, withAxes: false }, () => valueColumnNames(c, slotNames));
      const n = pick([0, 1, 2, 2, 4, 5]);
      const pts: (DataPointView | null)[] = Array.from({ length: n }, () => {
        if (r() < 0.1) return null;
        const px = 60 + r() * 450, py = 60 + r() * 360;
        return { px, py, data: r() < 0.08 ? null : r() < 0.05 ? [] : axes.pixelToData(px, py) };
      });
      const passSlots = r() < 0.8;
      const apex = r() < 0.2 ? { x: 300 + r() * 20, y: 300 } : r() < 0.5 ? null : undefined;
      const stackBase = r() < 0.3 ? pick([0, 12.5, -3]) : undefined;
      g.add('valueCells', { ...input0, tuple: pts, slotNames: passSlots ? slotNames : null, apex: apex ?? null, stackBase: stackBase ?? null }, () =>
        valueCells(c, pts, axes, passSlots ? slotNames : undefined, apex, stackBase)
      );
    }
  }
  g.write();
});
