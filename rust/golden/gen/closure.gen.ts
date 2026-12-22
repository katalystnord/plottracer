import { test } from 'vitest';
import { readFileSync } from 'node:fs';
import { inkClosesLoop } from '../../../algorithms/findLines/closure';
import type { Pt } from '../../../algorithms/findLines/geom';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

/** The closure unit tests' clicks round the bundled contour figure's lines, and seeded variations of them. */
test('golden: algorithms/find_lines/closure', () => {
  const g = new Golden('closure');
  const r = rng(31);
  const path = 'samples/contour-potential-energy.png';
  const t = JSON.parse(readFileSync('samples/contour-potential-energy.truth.json', 'utf8'));
  const a = t.calibration.anchors;
  const toPx = (p: { x: number; y: number }): Pt => [
    a.x1.px + (p.x - a.x1.value) * ((a.x2.px - a.x1.px) / (a.x2.value - a.x1.value)),
    a.y1.py + (p.y - a.y1.value) * ((a.y2.py - a.y1.py) / (a.y2.value - a.y1.value)),
  ];
  const img = readPng(path);
  const clicks = (pts: { x: number; y: number }[], step: number, short: number): Pt[] => {
    const p = pts.map(toPx);
    const out: Pt[] = [];
    for (let i = 0; i < p.length - short; i += step) out.push(p[i]!);
    return out;
  };
  const add = (pts: Pt[], ink: [number, number, number], maxGap?: number) =>
    g.add('inkClosesLoop', [path, pts, ink, maxGap ?? null], () => inkClosesLoop(img.data, img.width, img.height, pts, ink, maxGap));
  const INK: [number, number, number] = [0x22, 0x22, 0x22];
  for (const s of t.series as { closed: boolean; points: { x: number; y: number }[] }[]) {
    add(clicks(s.points, 12, s.closed ? 6 : 0), INK);
    add(clicks(s.points.slice(0, Math.floor(s.points.length * 0.6)), 10, 0), INK);
    add(clicks(s.points, 12, 6).map(([x, y]) => [x + 30, y + 30] as Pt), INK);
    for (let k = 0; k < 3; k++) {
      const step = 3 + Math.floor(r() * 20), short = Math.floor(r() * 15);
      const jit = r() * 2;
      const pts = clicks(s.points, step, short).map(([x, y]) => [x + (r() - 0.5) * jit, y + (r() - 0.5) * jit] as Pt);
      add(pts, r() < 0.8 ? INK : [200, 40, 40], r() < 0.7 ? undefined : 10 + r() * 80);
    }
  }
  // the early refusals
  add([[1, 1], [2, 2], [3, 3]], INK);
  add([[100, 100], [120, 100], [130, 120], [120, 140], [100, 140], [90, 120], [100, 100]], INK);
  add([[100, 100], [120, 100], [130, 120], [120, 140], [100, 140], [90, 120], [100.5, 100.2]], INK);
  g.write();
});
