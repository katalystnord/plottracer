import { test } from 'vitest';
import { readFileSync } from 'node:fs';
import { findLines, groupPieces, uncross, unspiral, type FindLinesResult, type FoundLine, type FindLinesOptions } from '../../../algorithms/findLines/lines';
import { findDots, chainDots, chainToLine, type Dot } from '../../../algorithms/findLines/dots';
import { lineInkColour } from '../../../algorithms/findLines/lineKey';
import type { Pt } from '../../../algorithms/findLines/geom';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { dashFigures, DASH_DIR } from '../../../algorithms/__tests__/helpers/dashCorpus';
import { Golden, rng } from './_golden';

type RGB = [number, number, number];
type Box = { x0: number; y0: number; x1: number; y1: number };

/** FNV-1a over the float64 bytes (little-endian) of every number given: pins a long polyline exactly in 8 hex digits. */
function fnvF64(vals: number[]): string {
  const b = new Uint8Array(new Float64Array(vals).buffer);
  let h = 0x811c9dc5;
  for (let i = 0; i < b.length; i++) h = Math.imul(h ^ b[i]!, 0x01000193) >>> 0;
  return h.toString(16);
}
const len = (p: readonly Pt[]) => {
  let s = 0;
  for (let i = 1; i < p.length; i++) s += Math.sqrt((p[i]![0] - p[i - 1]![0]) ** 2 + (p[i]![1] - p[i - 1]![1]) ** 2);
  return s;
};
const ptsHash = (ls: readonly (readonly Pt[])[]) => fnvF64(ls.flatMap((l) => [l.length, ...l.flatMap((p) => [p[0], p[1]])]));
const lineSummary = (l: FoundLine) => ({
  n: l.points.length, first: l.points[0], last: l.points[l.points.length - 1], length: len(l.points), closed: l.closed,
  roles: l.roles.map((r) => r[0]).join(''), gaps: l.gaps.length, hash: fnvF64([...l.points.flatMap((p) => [p[0], p[1]]), ...l.gaps.flatMap(([a, b]) => [...a, ...b])]),
});
/** Every number of the result, but polylines only as summaries plus an exact hash. */
function summary(r: FindLinesResult) {
  return {
    lines: r.lines.map(lineSummary),
    labelInk: { n: r.labelInk.length, hash: ptsHash(r.labelInk) },
    unresolved: { n: r.unresolved.length, hash: ptsHash(r.unresolved) },
    places: r.places,
    lineWidth: r.lineWidth,
  };
}

test('golden: algorithms/find_lines/lines', () => {
  const g = new Golden('lines');
  const r = rng(41);
  const run = (path: string, ink: RGB, box: Box, opts: FindLinesOptions, full = false) => {
    const img = readPng(path);
    g.add(full ? 'findLinesFull' : 'findLines', [path, ink, box, opts], () => {
      const res = findLines(img.data, img.width, img.height, ink, box, opts);
      return full ? res : summary(res);
    });
  };
  // the bundled contour figure, in full: the exactness of every stage on one figure
  {
    const t = JSON.parse(readFileSync('samples/contour-potential-energy.truth.json', 'utf8'));
    const a = t.calibration.anchors;
    const box = { x0: a.x1.px, y0: a.y2.py, x1: a.x2.px, y1: a.y1.py };
    run('samples/contour-potential-energy.png', [0x22, 0x22, 0x22], box, { contour: true }, true);
    run('samples/contour-potential-energy.png', [0x22, 0x22, 0x22], box, { contour: false });
  }
  // the research figures, as the curve and the contour rule
  for (const name of ['k-cross-0', 'k-runalong-3']) {
    const FIX = 'algorithms/__tests__/fixtures/findLines/';
    const t = JSON.parse(readFileSync(FIX + name + '.truth.json', 'utf8'));
    const [x0, y0, x1, y1] = t.box;
    const c = t.colour === 'black' ? '#000000' : (t.colour as string);
    const rgb: RGB = [parseInt(c.slice(1, 3), 16), parseInt(c.slice(3, 5), 16), parseInt(c.slice(5, 7), 16)];
    run(FIX + name + '.png', rgb, { x0, y0, x1, y1 }, { contour: String(t.kind).startsWith('contour') }, name === 'k-cross-0');
    run(FIX + name + '.png', rgb, { x0, y0, x1, y1 }, { contour: !String(t.kind).startsWith('contour') });
  }
  // dashed release, with and without the legend masked
  {
    const BOX = { x0: 77.53, y0: 39.33, x1: 875.25, y1: 636.72 };
    const L = { x0: 720.3, y0: 541.8, x1: 868.3, y1: 629.8 };
    run('samples/xy-dashed-release.png', [0x11, 0x11, 0x11], BOX, { contour: false });
    run('samples/xy-dashed-release.png', [0x11, 0x11, 0x11], BOX, { contour: false, masks: [{ x0: L.x0 - 4, y0: L.y0 - 4, x1: L.x1 + 4, y1: L.y1 + 4 }] });
    run('samples/xy-dashed-release.png', [0x11, 0x11, 0x11], BOX, { contour: false, masks: [{ x0: 716, y0: 538, x1: 872, y1: 634 }] }, true);
  }
  // four colored series with markers, each with and without the others' inks
  {
    const INKS: RGB[] = [[31, 78, 121], [192, 57, 43], [39, 174, 96], [142, 68, 173]];
    const box = { x0: 86.3, y0: 38.9, x1: 885.7, y1: 637.4 };
    const masks = [{ x0: 772.9, y0: 46.8, x1: 876.9, y1: 131.6 }];
    for (const ink of INKS) {
      run('samples/xy-multiseries-modulus.png', ink, box, { contour: false, masks, otherInks: INKS.filter((o) => o !== ink) });
      run('samples/xy-multiseries-modulus.png', ink, box, { contour: false, masks });
    }
    const t = JSON.parse(readFileSync('samples/xy-multiseries-modulus.truth.json', 'utf8'));
    const a = t.calibration.anchors;
    run('samples/xy-multiseries-modulus.png', [0xc0, 0x39, 0x2b], { x0: a.x1.px, y0: a.y2.py, x1: a.x2.px, y1: a.y1.py }, { contour: false, masks: [{ x0: 772, y0: 44, x1: 880, y1: 136 }] });
  }
  // stress-strain: the ink read off the truth's own points
  {
    const path = 'samples/xy-stress-strain.png';
    const t = JSON.parse(readFileSync('samples/xy-stress-strain.truth.json', 'utf8'));
    const a = t.calibration.anchors;
    const toPx = (p: { x: number; y: number }) => ({
      x: a.x1.px + ((p.x - a.x1.value) * (a.x2.px - a.x1.px)) / (a.x2.value - a.x1.value),
      y: a.y1.py + ((p.y - a.y1.value) * (a.y2.py - a.y1.py)) / (a.y2.value - a.y1.value),
    });
    const img = readPng(path);
    const ink = lineInkColour(img.data, img.width, img.height, t.series[0].points.map(toPx));
    if (ink) run(path, [ink[0], ink[1], ink[2]], { x0: a.x1.px, y0: a.y2.py, x1: a.x2.px, y1: a.y1.py }, { contour: false });
  }
  // levels each in their own color
  {
    const path = 'algorithms/__tests__/fixtures/findLines/contour-coloured-key.png';
    const t = JSON.parse(readFileSync('algorithms/__tests__/fixtures/findLines/contour-coloured-key.truth.json', 'utf8'));
    const a = t.calibration.anchors;
    const box = { x0: a.x1.px, y0: a.y2.py, x1: a.x2.px, y1: a.y1.py };
    run(path, [0x25, 0x85, 0x8e], box, { contour: true, coloursAreLevels: true });
    run(path, [0x25, 0x85, 0x8e], box, { contour: true });
    run(path, [0x25, 0x85, 0x8e], box, { contour: true, residualTolerance: 30 });
  }
  // spectra: each series, the others' inks known
  for (const name of ['ir-100dpi', 'ir-150dpi', 'ir-noisy', 'ir-two', 'line-through-markers', 'one-narrow-peak', 'raman-sharp']) {
    const DIR = 'algorithms/__tests__/fixtures/findLines/spectra/';
    const t = JSON.parse(readFileSync(`${DIR}${name}.truth.json`, 'utf8'));
    const [x0, y0, x1, y1] = t.box;
    t.series.forEach((s: { colour: RGB }, i: number) => {
      const others = t.series.filter((_: unknown, j: number) => j !== i).map((o: { colour: RGB }) => o.colour);
      run(`${DIR}${name}.png`, s.colour, { x0, y0, x1, y1 }, { contour: false, masks: [], ...(others.length ? { otherInks: others } : {}) }, name === 'one-narrow-peak');
    });
  }
  // the dash-coded corpus, legend masked (dotted rows among them)
  for (const f of dashFigures()) {
    run(`${DASH_DIR}/${f.name}.png`, f.series[0]!.ink, f.box, { contour: false, masks: [f.legend] });
  }

  // --- the exported helpers on their own
  for (let k = 0; k < 40; k++) {
    const pieces: Pt[][] = [];
    const n = 1 + Math.floor(r() * 12);
    for (let i = 0; i < n; i++) {
      const x = r() * 100, y = r() * 100, m = 1 + Math.floor(r() * 8);
      pieces.push(Array.from({ length: m }, () => [x + r() * 10, y + r() * 10] as Pt));
    }
    const gap = r() * 15;
    g.add('groupPieces', [pieces, gap], () => groupPieces(pieces, gap));
  }
  // findDots / chainDots on drawn rows of dots, with text-like clutter
  for (let k = 0; k < 30; k++) {
    const w = 200, h = 150, lw = 1 + r() * 2.5;
    const mask = new Uint8Array(w * h);
    const blob = (cx: number, cy: number, rad: number) => {
      for (let y = Math.floor(cy - rad); y <= Math.ceil(cy + rad); y++)
        for (let x = Math.floor(cx - rad); x <= Math.ceil(cx + rad); x++)
          if (x >= 0 && y >= 0 && x < w && y < h && (x - cx) ** 2 + (y - cy) ** 2 <= rad * rad) mask[y * w + x] = 1;
    };
    const rows = 1 + Math.floor(r() * 3);
    for (let q = 0; q < rows; q++) {
      let x = r() * 40, y = 20 + r() * 110;
      const ang = (r() - 0.5) * 1.2, bend = (r() - 0.5) * 0.08, pitch = 2.65 * lw + r() * 3;
      let a = ang;
      for (let i = 0; i < 8 + Math.floor(r() * 25); i++) {
        blob(x + (r() - 0.5) * 0.6, y + (r() - 0.5) * 0.6, lw / 2 + 0.3);
        x += pitch * Math.cos(a);
        y += pitch * Math.sin(a);
        a += bend;
        if (r() < 0.05) { x += pitch * 2; } // a dot swallowed by a crossing
      }
    }
    for (let i = 0; i < Math.floor(r() * 20); i++) blob(r() * w, r() * h, r() * 4);
    const inB = (p: Pt) => p[0] > 5 && p[1] > 5 && p[0] < w - 5 && p[1] < h - 5;
    const dots = findDots(mask, w, h, lw, inB);
    // the mask as run lengths, alternating, from a run of 0s
    const rle: number[] = [];
    let cur = 0, run = 0;
    for (let i = 0; i < mask.length; i++) {
      if (mask[i] === cur) run++;
      else { rle.push(run); cur = mask[i]!; run = 1; }
    }
    rle.push(run);
    g.add('findDots', [k, lw, w, h, rle], () => ({ n: dots.length, c: dots.map((d) => d.c), pix: fnvF64(dots.flatMap((d) => [d.pix.length, ...d.pix])) }));
    // the chains are replayed on the dots found, given as plain data
    const plain: Dot[] = dots.map((d) => ({ c: d.c, pix: [] }));
    g.add('chainDots', [plain.map((d) => d.c), lw], () => chainDots(plain, lw));
    const ch = chainDots(plain, lw);
    if (ch.length) g.add('chainToLine', [ch[0], plain.map((d) => d.c)], () => chainToLine(ch[0]!, plain));
  }
  // uncross and unspiral: the audit's cases, then seeded tangles
  {
    const sq: Pt[] = [];
    for (let x = 0; x <= 40; x++) sq.push([x, 0]);
    for (let y = 1; y <= 40; y++) sq.push([40, y]);
    for (let x = 39; x >= 0; x--) sq.push([x, 40]);
    for (let y = 39; y >= 0; y--) sq.push([0, y]);
    const roles = sq.map((_, i) => (i >= 15 && i <= 25 ? 'bridged' : 'measured') as FoundLine['roles'][number]);
    const ls: FoundLine[] = [{ points: [...sq, sq[0]!], roles: [...roles, 'measured'], closed: true, gaps: [] }, { points: [[20.5, -5], [20.5, 5]], roles: ['measured', 'measured'], closed: false, gaps: [] }];
    g.add('uncross', [ls, 30], () => uncross(ls));
    const arc = (cx: number, from: number, to: number): Pt[] => {
      const p: Pt[] = [];
      for (let a = from; a <= to; a += 2) p.push([cx + 60 * Math.cos((a * Math.PI) / 180), 100 + 60 * Math.sin((a * Math.PI) / 180)]);
      return p;
    };
    const loopPart = arc(100, 20, 360), tail = arc(300, 0, 700);
    const pts = [...loopPart, [205, 100] as Pt, [230, 100] as Pt, ...tail];
    const rl = pts.map((_, i) => (i >= loopPart.length && i < loopPart.length + 2 ? 'bridged' : 'measured') as FoundLine['roles'][number]);
    const sp: FoundLine[] = [{ points: pts, roles: rl, closed: false, gaps: [[loopPart[loopPart.length - 1]!, [230, 100]]] }];
    g.add('unspiral', [sp, 90], () => unspiral(sp, 90));
  }
  for (let k = 0; k < 40; k++) {
    const ls: FoundLine[] = [];
    for (let q = 0; q < 2 + Math.floor(r() * 4); q++) {
      const cx = 50 + r() * 100, cy = 50 + r() * 100, R = 10 + r() * 50, turns = 0.3 + r() * 1.6, grow = r() * 0.4;
      const points: Pt[] = [];
      const roles: FoundLine['roles'] = [];
      const gaps: [Pt, Pt][] = [];
      const n = 20 + Math.floor(r() * 150);
      let bridging = 0;
      for (let i = 0; i <= n; i++) {
        const t = (i / n) * turns * 2 * Math.PI, rr = R * (1 + grow * (i / n));
        points.push([cx + rr * Math.cos(t), cy + rr * Math.sin(t)]);
        if (bridging === 0 && r() < 0.04) bridging = 2 + Math.floor(r() * 6);
        roles.push(bridging > 0 ? 'bridged' : r() < 0.05 ? 'shared' : 'measured');
        if (bridging > 0) bridging--;
      }
      if (r() < 0.5 && points.length > 6) gaps.push([points[2]!, points[5]!]);
      const closed = r() < 0.25;
      if (closed) { points.push(points[0]!); roles.push(roles[0]!); }
      ls.push({ points, roles, closed, gaps });
    }
    const it = 1 + Math.floor(r() * 30);
    g.add('uncross', [ls, it], () => uncross(ls, it));
    const cg = 20 + r() * 80;
    g.add('unspiral', [ls, cg], () => unspiral(ls, cg));
  }
  g.write();
});
