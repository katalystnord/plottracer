import { test } from 'vitest';
import { skeletonGraph } from '../../../algorithms/findLines/graph';
import { skeletonize } from '../../../algorithms/findLines/raster';
import { inkCoverage, lineMask, type Box } from '../../../algorithms/findLines/ink';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

function fnvInts(v: ArrayLike<number>): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < v.length; i++) {
    const x = v[i]! | 0;
    for (let k = 0; k < 4; k++) h = Math.imul(h ^ ((x >>> (8 * k)) & 255), 0x01000193) >>> 0;
  }
  return h;
}

const FIGS: { path: string; ink: [number, number, number]; box: Box }[] = [
  { path: 'samples/contour-potential-energy.png', ink: [0x22, 0x22, 0x22], box: { x0: 75.73, y0: 39.33, x1: 872.81, y1: 633.64 } },
  { path: 'samples/xy-multiseries-modulus.png', ink: [39, 174, 96], box: { x0: 86.3, y0: 38.9, x1: 885.7, y1: 637.4 } },
  { path: 'samples/xy-dashed-release.png', ink: [0, 0, 0], box: { x0: 60, y0: 30, x1: 860, y1: 640 } },
  { path: 'algorithms/__tests__/fixtures/findLines/k-cross-0.png', ink: [0x44, 0x44, 0x44], box: { x0: 54.29166666666668, y0: 18, x1: 931.375, y1: 627.3333333333334 } },
  { path: 'algorithms/__tests__/fixtures/findLines/k-runalong-3.png', ink: [0, 0, 0], box: { x0: 54.29166666666668, y0: 18, x1: 931.375, y1: 627.3333333333334 } },
];

test('golden: algorithms/find_lines/graph', () => {
  const g = new Golden('graph');
  const r = rng(23);
  // small random thinned masks, the whole graph recorded
  for (let i = 0; i < 80; i++) {
    const w = 3 + Math.floor(r() * 20), h = 3 + Math.floor(r() * 16);
    const m = new Uint8Array(w * h).map(() => (r() < 0.35 + 0.3 * (i % 2) ? 1 : 0));
    const skel = i % 3 === 0 ? m : skeletonize(m, w, h);
    g.add('skeletonGraph', [Array.from(skel), w, h], () => {
      const { nodes, edges } = skeletonGraph(skel, w, h);
      return { nodes, edges };
    });
  }
  // rings with no node, and a figure eight
  const ring = (w: number, h: number, pts: [number, number][]) => {
    const m = new Uint8Array(w * h);
    for (const [x, y] of pts) m[y * w + x] = 1;
    return m;
  };
  const shapes: [Uint8Array, number, number][] = [
    [ring(6, 6, [[2, 1], [3, 1], [4, 2], [4, 3], [3, 4], [2, 4], [1, 3], [1, 2]]), 6, 6],
    [ring(5, 5, [[2, 1], [3, 2], [2, 3], [1, 2]]), 5, 5],
    [ring(9, 5, [[2, 1], [3, 2], [2, 3], [1, 2], [4, 2], [5, 2], [6, 1], [7, 2], [6, 3]]), 9, 5],
  ];
  for (const [m, w, h] of shapes) g.add('skeletonGraph', [Array.from(m), w, h], () => skeletonGraph(m, w, h));
  // the centerlines of the repository's figures, summarized
  for (const f of FIGS) {
    const img = readPng(f.path);
    const { width: w, height: h } = img;
    const cov = inkCoverage(img.data, w, h, f.ink);
    const skel = skeletonize(lineMask(cov, w, h, f.box, []), w, h);
    g.add('figure', [f.path, f.ink, f.box], () => {
      const { nodes, edges } = skeletonGraph(skel, w, h);
      return {
        nodes: nodes.length,
        kinds: nodes.map((n) => n.kind[0]).join(''),
        nodePix: fnvInts(nodes.flatMap((n) => n.pix.flat())),
        cSum: nodes.reduce((s, n) => s + n.c[0] * 3 + n.c[1], 0),
        edges: edges.length,
        loops: edges.filter((e) => e.loop).length,
        ends: fnvInts(edges.flatMap((e) => [e.a ?? -1, e.b ?? -1])),
        edgePix: fnvInts(edges.flatMap((e) => e.pix.flat())),
      };
    });
  }
  g.write();
});
