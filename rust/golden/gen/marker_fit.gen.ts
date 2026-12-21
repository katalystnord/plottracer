import { test } from 'vitest';
import { templateOf, fitMarkers, splitBlob, compactBlob, typicalMarker, ONE_MARKER, type BlobPixels } from '../../../algorithms/markerFit';
import { Golden, rng } from './_golden';

/** Marker pixels from a spec, rebuilt identically in the Rust test: shapes unioned in order, first occurrence kept. */
type ShapeSpec =
  | { k: 'disc' | 'square' | 'ring' | 'plus' | 'cross' | 'tri'; r: number; cx: number; cy: number }
  | { k: 'area'; x0: number; y0: number; x1: number; y1: number }
  | { k: 'frame' }
  | { k: 'raw'; pix: number[] };
function shapePixels(s: ShapeSpec, W: number): number[] {
  const p: number[] = [];
  if (s.k === 'raw') return s.pix;
  if (s.k === 'area') { for (let y = s.y0; y < s.y1; y++) for (let x = s.x0; x < s.x1; x++) p.push(y * W + x); return p; }
  if (s.k === 'frame') {
    for (let x = 50; x < 1150; x++) p.push(50 * W + x, 750 * W + x);
    for (let y = 50; y <= 750; y++) p.push(y * W + 50, y * W + 1149);
    return p;
  }
  const R = Math.ceil(s.r);
  for (let y = -R; y <= R; y++) {
    for (let x = -R; x <= R; x++) {
      const d2 = x * x + y * y;
      const inS =
        s.k === 'disc' ? d2 <= s.r * s.r
        : s.k === 'square' ? Math.max(Math.abs(x), Math.abs(y)) <= s.r
        : s.k === 'ring' ? d2 <= s.r * s.r && d2 > (s.r - 1.5) * (s.r - 1.5)
        : s.k === 'plus' ? x === 0 || y === 0
        : s.k === 'cross' ? Math.abs(x) === Math.abs(y)
        : Math.abs(x) * 2 <= y + R;
      if (inS) p.push((y + s.cy) * W + x + s.cx);
    }
  }
  return p;
}
function pixelsOf(specs: ShapeSpec[], W: number): number[] {
  return [...new Set(specs.flatMap((s) => shapePixels(s, W)))];
}

test('golden: algorithms/marker_fit', () => {
  const g = new Golden('marker_fit');
  const r = rng(16);
  const W = 1200;
  g.add('ONE_MARKER', [], () => ONE_MARKER);
  const disc = (rad: number, cx = 100, cy = 100): ShapeSpec => ({ k: 'disc', r: rad, cx, cy });
  const sq = (rad: number, cx = 100, cy = 100): ShapeSpec => ({ k: 'square', r: rad, cx, cy });
  // templates as specs; the Rust builds them with templateOf too
  const tplSpecs: ShapeSpec[][] = [[disc(3.5)], [sq(1)], [{ k: 'ring', r: 4, cx: 100, cy: 100 }], [{ k: 'plus', r: 3, cx: 100, cy: 100 }],
    [{ k: 'tri', r: 4, cx: 100, cy: 100 }], [sq(2.5)], [{ k: 'cross', r: 3, cx: 100, cy: 100 }]];
  for (const s of tplSpecs) { const p = pixelsOf(s, W); g.add('templateOf', [s, W], () => templateOf(p, W)); }
  g.add('templateOf', [[{ k: 'raw', pix: [0, 1, 2, 1200, 1201, 2401] }], W], () => templateOf([0, 1, 2, 1200, 1201, 2401], W));
  g.add('templateOf', [[{ k: 'raw', pix: [7, 8] }], 5], () => templateOf([7, 8], 5));
  const tset = (idx: number[]) => idx;
  const cases: { blob: ShapeSpec[]; t: number[]; share?: number }[] = [
    // the unit tests'
    { blob: [disc(3.5, 100, 100), disc(3.5, 105, 101)], t: tset([0, 1]), share: 0.8 },
    { blob: Array.from({ length: 20 }, (_, k) => disc(3.5, 100 + 6 * k, 100 + 6 * k)), t: [0, 1], share: 0.8 },
    ...[1.2, 1.3, 1.4, 1.5].map((big) => ({ blob: [disc(3.5 * big)], t: [0, 1], share: 0.8 })),
    { blob: [{ k: 'area', x0: 100, y0: 100, x1: 500, y1: 400 }], t: [0, 1], share: 0.8 },
    { blob: [{ k: 'frame' }], t: [0, 1], share: 0.8 },
    { blob: [], t: [0] },
    { blob: [disc(3.5)], t: [] },
    { blob: [{ k: 'raw', pix: [5, 6, 7] }], t: [0] },
  ];
  const kinds = ['disc', 'square', 'ring', 'plus', 'cross', 'tri'] as const;
  for (let i = 0; i < 70; i++) {
    const n = 1 + Math.floor(r() * 4);
    const k = kinds[Math.floor(r() * kinds.length)]!;
    const rad = 2 + Math.round(r() * 8) / 2;
    const blob: ShapeSpec[] = Array.from({ length: n }, () => ({ k: r() < 0.7 ? k : kinds[Math.floor(r() * kinds.length)]!, r: rad, cx: 100 + Math.floor(r() * 10), cy: 100 + Math.floor(r() * 10) }));
    if (r() < 0.15) blob.push({ k: 'area', x0: 95, y0: 104, x1: 125, y1: 105 });
    const t = [0, 1, 2, 3, 4, 5, 6].filter(() => r() < 0.35);
    if (t.length === 0) t.push(Math.floor(r() * 7));
    cases.push({ blob, t, ...(r() < 0.5 ? { share: 0.6 + r() * 0.35 } : {}) });
  }
  const templates = tplSpecs.map((s) => templateOf(pixelsOf(s, W), W));
  for (const c of cases) {
    const blob = pixelsOf(c.blob, W);
    const ts = c.t.map((k) => templates[k]!);
    g.add('fitMarkers', [c.blob, W, c.t], () => fitMarkers(blob, W, ts));
    g.add('splitBlob', [c.blob, W, c.t, c.share ?? null], () => (c.share === undefined ? splitBlob(blob, W, ts) : splitBlob(blob, W, ts, c.share)));
  }
  const blobOf = (): BlobPixels => {
    const x0 = Math.floor(r() * 100), y0 = Math.floor(r() * 100);
    const bw = Math.floor(r() * 12), bh = r() < 0.6 ? bw + Math.floor((r() - 0.5) * 4) : Math.floor(r() * 30);
    return { area: r() < 0.05 ? 0 : Math.floor(r() * (bw + 1) * (bh + 1) * 1.2) + 1, bbox: { minX: x0, minY: y0, maxX: x0 + bw, maxY: y0 + bh } };
  };
  for (let i = 0; i < 200; i++) {
    const b = blobOf();
    g.add('compactBlob', [b, true], () => compactBlob(b));
    g.add('compactBlob', [b, false], () => compactBlob(b, false));
  }
  for (let i = 0; i < 150; i++) {
    const blobs = Array.from({ length: Math.floor(r() * 14) }, blobOf);
    const mode = Math.floor(r() * 3);
    const least = r() < 0.7 ? 3 : Math.floor(r() * 5);
    // keep: the default; compact without fill; or every blob of area at least 4
    const keep = mode === 0 ? (b: BlobPixels) => compactBlob(b) : mode === 1 ? (b: BlobPixels) => compactBlob(b, false) : (b: BlobPixels) => b.area >= 4;
    g.add('typicalMarker', [blobs, mode, least], () => { const t = typicalMarker(blobs, keep, least); return t === null ? null : blobs.indexOf(t); });
  }
  g.write();
});
