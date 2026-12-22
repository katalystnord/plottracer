import { test } from 'vitest';
import {
  autoExtractAllGreyed, autoExtractFooter, autoExtractLine, autoExtractNotRead, autoExtractTools, entriesFromBars,
  entriesFromInks, errorBarsSeenText, planAutoExtract, shapesCounted, AUTO_EXTRACT_ALL_GREYED,
} from '../../../engine/autoExtract';
import { ALL_AXES_TYPE_CONFIGS } from '../../../engine/axesTypeConfigs';
import type { LegendEntry } from '../../../engine/legendRead';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

const toHex = (data: ArrayLike<number>) => Array.from(data, (v) => v.toString(16).padStart(2, '0')).join('');
/** An image as a palette and one base-36 index character per pixel (synthetic figures use few colors). */
function packed(d: ArrayLike<number>, w: number, h: number): unknown {
  const pal: number[][] = [];
  const keys = new Map<number, number>();
  let idx = '';
  for (let p = 0; p < d.length; p += 4) {
    const k = ((d[p]! << 24) | (d[p + 1]! << 16) | (d[p + 2]! << 8) | d[p + 3]!) >>> 0;
    let j = keys.get(k);
    if (j === undefined) {
      j = pal.length;
      if (j >= 36) return { w, h, hex: toHex(d) };
      keys.set(k, j);
      pal.push([d[p]!, d[p + 1]!, d[p + 2]!, d[p + 3]!]);
    }
    idx += j.toString(36);
  }
  return { w, h, pal, idx };
}

/** Auto-extract's plan for seeded legends and series on every graph type, its report lines, and the entries read from
 * bars and inks on the repository's figures (with their measured data areas and seeded ones) and on synthetic bar
 * charts. */
test('golden: engine/auto_extract', () => {
  const g = new Golden('engine_auto_extract');
  const r = rng(3810);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: readonly T[]): T => xs[int(xs.length)]!;
  const p = (x: number) => r() < x;

  g.add('constants', {}, () => ({ AUTO_EXTRACT_ALL_GREYED }));
  const configs = [
    ...ALL_AXES_TYPE_CONFIGS.map((c) => ({ id: c.id, autoExtractKind: c.autoExtractKind })),
    { id: 'xy', autoExtractKind: 'none' as const }, { id: 'heatmap', autoExtractKind: 'curve' as const }, { id: 'polar', autoExtractKind: 'bounding-box' as const },
    { id: 'contour', autoExtractKind: undefined }, { id: 'map', autoExtractKind: 'along-axes' as const },
  ];
  const plainCfg = (c: (typeof configs)[number]) => ({ id: c.id, autoExtractKind: c.autoExtractKind ?? null });
  for (const c of configs) {
    g.add('autoExtractTools', { config: plainCfg(c) }, () => autoExtractTools(c));
    for (const byHand of [true, false]) g.add('autoExtractAllGreyed', { config: plainCfg(c), byHand }, () => autoExtractAllGreyed(c, { byHand }));
    g.add('autoExtractAllGreyed', { config: plainCfg(c), byHand: false }, () => autoExtractAllGreyed(c));
  }

  const PALETTE: [number, number, number][] = [[31, 78, 121], [255, 127, 14], [0, 0, 0], [10, 10, 10], [44, 160, 44], [214, 39, 40], [40, 90, 130]];
  const box = { x0: 1, y0: 2, x1: 30, y1: 12 };
  for (let k = 0; k < 600; k++) {
    const c = pick(configs);
    const entries: LegendEntry[] = Array.from({ length: int(6) }, () => ({
      name: pick(['', ' ', 'Blend A', ' Blend B ', 'Series 1', 'Series 2', 'Fit', 'Measured']),
      colour: p(0.15) ? null : (p(0.3) ? pick(PALETTE).map((v) => Math.min(255, v + int(30))) : pick(PALETTE)) as [number, number, number],
      sample: pick(['swatch', 'line', 'marker', null] as const),
      textBox: box,
      sampleBox: null,
    }));
    const series = Array.from({ length: int(5) }, (_, i) => ({
      index: p(0.1) ? i + 3 : i,
      name: pick(['Series 1', 'Series 2', 'Blend A', ' Fit', 'Series 3', '']),
      pointCount: p(0.5) ? 0 : 1 + int(20),
      ...(p(0.7) ? { color: pick(PALETTE).map((v) => Math.max(0, v - int(30))) } : {}),
    }));
    g.add('planAutoExtract', { config: plainCfg(c), entries, series: series.map((s) => ({ ...s, color: s.color ?? null })) }, () => planAutoExtract(c, entries, series));
  }

  for (const n of [0, 1, 2, 7]) {
    for (const noun of ['bar', 'box', 'bin']) g.add('shapesCounted', { n, noun }, () => shapesCounted(n, noun));
    g.add('autoExtractNotRead', { name: `S${n}` }, () => autoExtractNotRead(`S${n}`));
    g.add('errorBarsSeenText', { name: 'Cure A', count: n }, () => errorBarsSeenText('Cure A', n));
  }
  for (const b of [true, false]) g.add('autoExtractFooter', { b }, () => autoExtractFooter(b));
  for (let k = 0; k < 60; k++) {
    const read: { points: number; lines?: number; gaps?: number; shapes?: { count: number; noun: string } } = { points: int(4) };
    if (p(0.5)) read.lines = int(3);
    if (p(0.5)) read.gaps = int(3);
    if (p(0.3)) read.shapes = { count: int(3), noun: pick(['bar', 'box']) };
    g.add('autoExtractLine', { name: 'Blend A', read: { lines: read.lines ?? null, gaps: read.gaps ?? null, shapes: read.shapes ?? null, points: read.points } }, () => autoExtractLine('Blend A', read));
  }

  // the real figures, decoded on both sides; a checksum first so a decoder difference is named as one
  const files = [
    'samples/xy-stress-strain.png', 'samples/xy-multiseries-modulus.png', 'samples/scatter-crosslink-modulus.png', 'samples/xy-dashed-release.png',
    'ui/__tests__/fixtures/autoExtract/markers-scatter.png', 'samples/errorbar-failure-time-asymmetric.png', 'samples/errorbar-tensile-cure.png',
    'samples/bar-grouped-viability.png', 'samples/bar-hatched-extraction-yield.png', 'samples/bar-stacked-cost.png', 'samples/histogram-pore-size.png',
    'samples/bar-tensile-strength.png', 'samples/contour-potential-energy.png',
  ];
  const measured: Record<string, { x: number; y: number; width: number; height: number }> = {
    'samples/xy-stress-strain.png': { x: 68, y: 39, width: 817, height: 598 },
    'samples/xy-multiseries-modulus.png': { x: 87, y: 39, width: 798, height: 598 },
    'samples/scatter-crosslink-modulus.png': { x: 78, y: 39, width: 797, height: 598 },
    'samples/xy-dashed-release.png': { x: 78, y: 39, width: 797, height: 598 },
    'ui/__tests__/fixtures/autoExtract/markers-scatter.png': { x: 78, y: 21, width: 797, height: 616 },
    'samples/errorbar-failure-time-asymmetric.png': { x: 87, y: 60, width: 783, height: 577 },
    'samples/errorbar-tensile-cure.png': { x: 90, y: 40, width: 776, height: 594 },
  };
  for (const file of files) {
    const img = readPng(file);
    let sum = 0, xor = 0;
    for (let i = 0; i < img.data.length; i++) { sum = (sum + img.data[i]! * ((i % 251) + 1)) % 2147483647; xor ^= img.data[i]! << (i % 24); }
    g.add('checksum', { file }, () => ({ width: img.width, height: img.height, sum, xor }));
    const areas = [
      ...(measured[file] ? [measured[file]!] : []),
      { x: 0, y: 0, width: img.width - 1, height: img.height - 1 },
      ...Array.from({ length: 2 }, () => ({ x: int(img.width / 4), y: int(img.height / 4), width: img.width / 2 + int(img.width / 4), height: img.height / 2 + r() * img.height / 4 })),
    ];
    if (file.startsWith('samples/bar') || file.includes('histogram')) {
      for (let k = 0; k < 8; k++) {
        const bars = Array.from({ length: 1 + int(8) }, () => {
          const x0 = r() * img.width * 0.9, y0 = r() * img.height * 0.9;
          const b: { x0: number; y0: number; x1: number; y1: number; score?: number } = { x0, y0, x1: x0 + 5 + r() * 80, y1: y0 + 5 + r() * 300 };
          if (p(0.5)) b.score = r();
          return b;
        });
        const area = p(0.5) ? null : pick(areas);
        g.add('entriesFromBars', { image: { file }, bars: bars.map((b) => ({ ...b, score: b.score ?? null })), dataArea: area },
          () => entriesFromBars(bars, img.data, img.width, img.height, area).map((e) => ({ ...e, textBox: { x0: e.textBox.x0, y0: e.textBox.y0, x1: e.textBox.x1, y1: e.textBox.y1 } })));
      }
    } else {
      for (const area of areas) g.add('entriesFromInks', { image: { file }, dataArea: area }, () => entriesFromInks(img.data, img.width, img.height, area));
    }
  }

  // synthetic bar charts, as the unit tests draw them: fills, hatches, a gray paper, near-duplicate colors
  const W = 200, H = 120;
  for (let k = 0; k < 24; k++) {
    const paper = p(0.2) ? [200, 200, 200] : [255, 255, 255];
    const d = new Uint8ClampedArray(W * H * 4);
    for (let i = 0; i < W * H; i++) { d[i * 4] = paper[0]!; d[i * 4 + 1] = paper[1]!; d[i * 4 + 2] = paper[2]!; d[i * 4 + 3] = 255; }
    const bars = Array.from({ length: 1 + int(6) }, (_, j) => {
      const x0 = 5 + j * 32, y0 = 10 + int(80);
      return { x0, y0, x1: x0 + 10 + int(18), y1: 110, c: pick(PALETTE), hatch: p(0.2) };
    });
    for (const b of bars) {
      for (let y = b.y0; y < b.y1; y++) for (let x = b.x0; x < b.x1; x++) {
        const i = (y * W + x) * 4;
        const c = b.hatch && (x + y) % 8 < 2 ? [0, 0, 0] : b.c;
        d[i] = c[0]!; d[i + 1] = c[1]!; d[i + 2] = c[2]!;
      }
    }
    const boxes = bars.map((b) => {
      const o: { x0: number; y0: number; x1: number; y1: number; score?: number } = { x0: b.x0 + (p(0.2) ? r() * 3 : 0), y0: p(0.1) ? 0 : b.y0, x1: b.x1, y1: b.y1 };
      if (p(0.3)) o.score = pick([0.98, 0.2, 0.5]);
      return o;
    });
    const area = p(0.7) ? null : { x: 0, y: 0, width: 120, height: H };
    g.add('entriesFromBars', { image: packed(d, W, H), bars: boxes.map((b) => ({ ...b, score: b.score ?? null })), dataArea: area },
      () => entriesFromBars(boxes, d, W, H, area).map((e) => ({ ...e, textBox: { x0: e.textBox.x0, y0: e.textBox.y0, x1: e.textBox.x1, y1: e.textBox.y1 } })));
    if (k < 8) g.add('entriesFromInks', { image: packed(d, W, H), dataArea: { x: 0, y: 0, width: W - 1, height: H - 1 } }, () => entriesFromInks(d, W, H, { x: 0, y: 0, width: W - 1, height: H - 1 }));
  }
  // synthetic markers on error bars: stems 1 to 5 px, markers 2 to 9 px, caps 1 to 4 px thick, upright and lying,
  // so each threshold of the marker-on-a-bar test is crossed on both sides
  for (let k = 0; k < 40; k++) {
    const EW = 220, EH = 160;
    const d = new Uint8ClampedArray(EW * EH * 4).fill(255);
    const put = (x: number, y: number, c: readonly number[]) => {
      if (x < 0 || y < 0 || x >= EW || y >= EH) return;
      const i = (y * EW + x) * 4;
      d[i] = c[0]!; d[i + 1] = c[1]!; d[i + 2] = c[2]!;
    };
    const ink = pick(PALETTE);
    const sw = 1 + int(5), ms = 2 + int(8), ct = 1 + int(4), lying = p(0.3), n = 1 + int(7);
    for (let j = 0; j < n; j++) {
      const c = 15 + j * 28, mid = 40 + int(80), half = 8 + int(30);
      for (let t = mid - half; t <= mid + half; t++) for (let s = 0; s < sw; s++) lying ? put(t, c + s, ink) : put(c + s, t, ink);
      for (let a = -ms; a <= ms; a++) for (let b = -ms; b <= ms; b++) lying ? put(mid + a, c + b, ink) : put(c + a, mid + b, ink);
      for (const end of [mid - half, mid + half]) for (let a = -5; a <= 5; a++) for (let q = 0; q < ct; q++) lying ? put(end + q, c + a, ink) : put(c + a, end + q, ink);
    }
    if (p(0.4)) for (let x = 5; x < EW - 5; x++) put(x, Math.round(EH / 2 + 30 * Math.sin(x / 20)), [200, 30, 30]);
    const a = { x: 0, y: 0, width: EW - 1, height: EH - 1 };
    g.add('entriesFromInks', { image: packed(d, EW, EH), dataArea: a }, () => entriesFromInks(d, EW, EH, a));
  }
  g.write();
});
