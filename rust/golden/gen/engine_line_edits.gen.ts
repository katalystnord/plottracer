import { test } from 'vitest';
import { cutLine, insertionIndex, isClosedLine, joinLines, thinFoundLine, type LinePoint } from '../../../engine/lineEdits';
import { Golden, rng } from './_golden';

test('golden: engine/line_edits', () => {
  const g = new Golden('engine_line_edits');
  const r = rng(207);
  const pick = <T,>(xs: T[]): T => xs[Math.floor(r() * xs.length)]!;
  const line = (n: number, closed = false): LinePoint[] => {
    let x = r() * 300, y = r() * 300;
    const a = r() * 6.3;
    const pts: LinePoint[] = [];
    for (let i = 0; i < n; i++) {
      x += Math.cos(a + i * 0.1) * (r() < 0.5 ? 1 : 2.5);
      y += Math.sin(a + i * 0.1) * (r() < 0.5 ? 1 : 2.5);
      const role = pick([null, null, null, 'bridged', 'shared'] as const);
      const p: LinePoint = { x: r() < 0.3 ? Math.round(x) : x, y: r() < 0.3 ? Math.round(y) : y, role };
      if (r() < 0.2) p.meta = { role: pick(['anchor', 'interpolated']), k: i };
      pts.push(p);
    }
    if (closed && pts.length) pts.push({ ...pts[0]! });
    return pts;
  };
  for (let i = 0; i < 150; i++) {
    const closed = r() < 0.3;
    const p = line(Math.floor(r() * 12), closed);
    g.add('isClosedLine', [p], () => isClosedLine(p));
    const k = Math.floor(r() * (p.length + 3)) - 1;
    g.add('cutLine', [p, k], () => cutLine(p, k));
  }
  for (let i = 0; i < 200; i++) {
    const a = line(Math.floor(r() * 14));
    let b = line(Math.floor(r() * 14));
    if (r() < 0.25 && a.length && b.length) b = [{ ...a[a.length - 1]! }, ...b];
    if (r() < 0.1 && a.length && b.length) b = [{ x: a[0]!.x + 1, y: a[0]!.y, role: null }, ...b];
    if (r() < 0.1) b = b.map((q) => ({ ...q, x: q.x + 60 }));
    g.add('joinLines', [a, b], () => joinLines(a, b));
  }
  // a line cut, then joined back
  const whole = line(20);
  const [h1, h2] = cutLine(whole, 9) as [LinePoint[], LinePoint[]];
  g.add('joinLines', [h1, h2], () => joinLines(h1, h2));
  for (let i = 0; i < 200; i++) {
    const p = line(Math.floor(r() * 10));
    if (r() < 0.1 && p.length > 1) p[1] = { ...p[0]! };
    const q = r() < 0.5 && p.length ? { x: p[Math.floor(r() * p.length)]!.x + (r() - 0.5) * 8, y: p[Math.floor(r() * p.length)]!.y + (r() - 0.5) * 8 } : { x: r() * 400, y: r() * 400 };
    g.add('insertionIndex', [p, q], () => insertionIndex(p, q));
  }
  for (let i = 0; i < 150; i++) {
    const n = Math.floor(r() * 40);
    const pts: [number, number][] = [];
    let x = r() * 100, y = r() * 100;
    for (let k = 0; k < n; k++) { x += r() * 2; y += (r() - 0.5) * 2; pts.push([x, y]); }
    let role = pick(['measured', 'bridged', 'shared'] as const);
    const roles = pts.map(() => (r() < 0.15 ? (role = pick(['measured', 'bridged', 'shared'] as const)) : role));
    const step = pick([2.5, 2.5, 1, 5, 0]);
    g.add('thinFoundLine', [pts, roles, step], () => thinFoundLine(pts, roles, step));
  }
  g.write();
});
