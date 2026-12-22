import { test } from 'vitest';
import { Calibration } from '../../../core/calibration';
import { Golden, rng } from './_golden';

/**
 * Each case is a sequence: a calibration built with `dim`, then a list of operations, each recorded with what it
 * returned (null for the void ones), so the Rust replays the same state machine.
 */
test('golden: model/calibration', () => {
  const g = new Golden('calibration');
  const r = rng(202);
  const int = (n: number) => Math.floor(r() * n);
  const values: (number | string | null | undefined)[] = [0, 1, -2.5, 1e6, '0', '10', '2024/01/01', 'abc', '', ' 5 ', null, undefined, 'A'];
  const val = () => (r() < 0.5 ? values[int(values.length)] : Math.round(r() * 1000) / 10);
  const coord = () => (r() < 0.05 ? NaN : Math.round(r() * 600 * 2) / 2);
  const idx = () => int(8) - 2;

  for (let c = 0; c < 250; c++) {
    const dims = [undefined, 1, 2, 3, 3];
    const dim = dims[int(dims.length)];
    const cal = new Calibration(dim);
    const ops: { op: string; args: unknown[]; out: unknown }[] = [];
    const nOps = 1 + int(25);
    for (let k = 0; k < nOps; k++) {
      const pick = int(12);
      let op: string;
      let args: unknown[];
      let out: unknown = null;
      if (pick <= 2) {
        op = 'addPoint';
        args = r() < 0.5 ? [coord(), coord(), val(), val()] : [coord(), coord(), val(), val(), val()];
        (cal.addPoint as (...a: unknown[]) => void)(...args);
      } else if (pick === 3) {
        op = 'getPoint'; args = [idx()]; out = cal.getPoint(args[0] as number);
      } else if (pick === 4) {
        op = 'changePointPx'; args = [idx(), coord(), coord()];
        cal.changePointPx(args[0] as number, args[1] as number, args[2] as number);
      } else if (pick === 5) {
        op = 'setDataAt';
        args = r() < 0.5 ? [idx(), val(), val()] : [idx(), val(), val(), val()];
        (cal.setDataAt as (...a: unknown[]) => void)(...args);
      } else if (pick === 6) {
        const thr = [undefined, 0, 10, 50, 1000, NaN][int(6)];
        op = 'findNearestPoint'; args = [coord(), coord(), thr];
        out = cal.findNearestPoint(args[0] as number, args[1] as number, thr);
      } else if (pick === 7) {
        op = 'selectPoint'; args = [idx()]; cal.selectPoint(args[0] as number);
      } else if (pick === 8) {
        const thr = [undefined, 30, 300][int(3)];
        op = 'selectNearestPoint'; args = [coord(), coord(), thr];
        cal.selectNearestPoint(args[0] as number, args[1] as number, thr);
      } else if (pick === 9) {
        op = 'unselectAll'; args = []; cal.unselectAll();
      } else if (pick === 10) {
        op = 'isPointSelected'; args = [idx()]; out = cal.isPointSelected(args[0] as number);
      } else {
        op = 'state'; args = [];
        out = { count: cal.getCount(), dims: cal.getDimensions(), selected: cal.getSelectedPoints() };
      }
      ops.push({ op, args, out });
    }
    // The whole state at the end.
    const points = Array.from({ length: cal.getCount() }, (_, i) => cal.getPoint(i));
    g.add('sequence', { dim, ops: ops.map(({ op, args }) => ({ op, args })) }, () => ({
      results: ops.map((o) => o.out),
      points,
      count: cal.getCount(),
      dims: cal.getDimensions(),
      selected: cal.getSelectedPoints(),
    }));
  }
  g.write();
});
