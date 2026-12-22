import { test } from 'vitest';
import { readHeatmapLayer, readNotDataRegions, readDataArea } from '../../../core/plotDataLayers';
import { Golden, rng } from './_golden';

/**
 * The layer readers on loose JSON: every input is what JSON.parse could give (no NaN, no undefined inside), drawn
 * from a pool of values that exercise JavaScript's Number() coercion (null, booleans, padded and hex text, lists)
 * beside well-formed records. A key absent from the input object is absent.
 */
test('golden: model/plot_data_layers', () => {
  const g = new Golden('plot_data_layers');
  const r = rng(4242);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;
  const loose = (): unknown =>
    pick<unknown>([0, 1, -1, 0.5, 1.5, 2, 1e308, -0, 120.25, '0.5', ' 12 ', '', 'abc', '0x10', '1e3', 'Infinity', '-Infinity',
      null, true, false, [], [5], [1, 2], {}, { a: 1 }, '1,2', 0.999999, 1.0000001]);
  const num = (): unknown => (r() < 0.75 ? Math.round((r() - 0.3) * 1000) / 4 : loose());
  const pair = (): unknown => (r() < 0.85 ? { px: num(), py: num() } : loose());
  const maybe = (o: Record<string, unknown>, k: string, v: () => unknown, p = 0.85) => {
    if (r() < p) o[k] = v();
  };
  const dividers = (): unknown => {
    if (r() < 0.1) return loose();
    const n = int(6);
    const out: unknown[] = [];
    let x = r() * 50;
    for (let i = 0; i < n; i++) {
      x += r() * 40;
      out.push(r() < 0.1 ? loose() : r() < 0.15 ? String(x) : x);
    }
    return out;
  };
  const stamp = (): unknown => {
    if (r() < 0.1) return loose();
    const s: Record<string, unknown> = {};
    maybe(s, 'x', () => (r() < 0.9 ? Array.from({ length: r() < 0.9 ? 2 : int(4) }, pair) : loose()));
    maybe(s, 'y', () => (r() < 0.9 ? Array.from({ length: r() < 0.9 ? 2 : int(4) }, pair) : loose()));
    maybe(s, 'key', () => {
      if (r() < 0.1) return loose();
      const k: Record<string, unknown> = {};
      maybe(k, 'at', () => (r() < 0.9 ? Array.from({ length: int(4) }, pair) : loose()));
      maybe(k, 'values', () => (r() < 0.85 ? Array.from({ length: int(4) }, () => (r() < 0.9 ? String(int(100)) : loose())) : loose()));
      maybe(k, 'log', () => (r() < 0.8 ? r() < 0.5 : loose()));
      return k;
    }, 0.5);
    return s;
  };
  const cellKey = () => pick([`${int(5)},${int(5)}`, `${int(5)},${int(5)}`, `${int(5)},${int(5)}`, '1,', 'a,b', '1,2,3', '01,2', ' 1,2', '٣,1']);
  const layer = (): unknown => {
    if (r() < 0.08) return loose();
    const o: Record<string, unknown> = {};
    maybe(o, 'grid', () => {
      if (r() < 0.1) return loose();
      const gr: Record<string, unknown> = {};
      maybe(gr, 'x', dividers, 0.9);
      maybe(gr, 'y', dividers, 0.9);
      maybe(gr, 'axisAt', stamp, 0.6);
      return gr;
    }, 0.7);
    maybe(o, 'labels', () => {
      if (r() < 0.1) return loose();
      const l: Record<string, unknown> = {};
      maybe(l, 'x', () => (r() < 0.85 ? Array.from({ length: int(4) }, () => (r() < 0.8 ? `c${int(9)}` : loose())) : loose()));
      maybe(l, 'y', () => (r() < 0.85 ? Array.from({ length: int(4) }, () => (r() < 0.8 ? `r${int(9)}` : loose())) : loose()));
      return l;
    }, 0.6);
    maybe(o, 'readings', () => {
      if (r() < 0.1) return loose();
      const rd: Record<string, unknown> = {};
      const n = int(6);
      for (let i = 0; i < n; i++) rd[cellKey()] = r() < 0.6 ? r() : r() < 0.5 ? (r() - 0.5) * 4 : loose();
      return rd;
    }, 0.6);
    return o;
  };
  const region = (): unknown => {
    if (r() < 0.1) return loose();
    const o: Record<string, unknown> = {};
    for (const k of ['x', 'y', 'width', 'height']) maybe(o, k, num, 0.92);
    maybe(o, 'kind', () => pick<unknown>(['legend', 'legend', 'Legend', null, 3]), 0.4);
    return o;
  };

  for (let i = 0; i < 700; i++) {
    const raw = layer();
    g.add('readHeatmapLayer', { raw }, () => readHeatmapLayer(raw));
  }
  for (let i = 0; i < 300; i++) {
    const raw = r() < 0.1 ? loose() : Array.from({ length: int(5) }, region);
    g.add('readNotDataRegions', { raw }, () => readNotDataRegions(raw));
  }
  for (let i = 0; i < 300; i++) {
    const raw = region();
    g.add('readDataArea', { raw }, () => readDataArea(raw));
  }
  // Absent arguments.
  g.add('readHeatmapLayer', {}, () => readHeatmapLayer(undefined));
  g.add('readNotDataRegions', {}, () => readNotDataRegions(undefined));
  g.add('readDataArea', {}, () => readDataArea(undefined));
  g.write();
});
