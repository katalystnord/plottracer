import { test } from 'vitest';
import { readFileSync } from 'node:fs';
import { readLineKey, keyPosition, keyPositionOfColour, keyValueAt, lineInkColour, keyResolution } from '../../../algorithms/findLines/lineKey';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

/** The key unit tests' figure (a contour plot with a stroked color key), its truth lines' inks, and seeded calls. */
test('golden: algorithms/find_lines/line_key', () => {
  const g = new Golden('line_key');
  const r = rng(37);
  const path = 'algorithms/__tests__/fixtures/findLines/contour-coloured-key.png';
  const t = JSON.parse(readFileSync('algorithms/__tests__/fixtures/findLines/contour-coloured-key.truth.json', 'utf8'));
  const img = readPng(path);
  const a = t.calibration.anchors;
  const toPx = (x: number, y: number) => ({
    x: a.x1.px + (x - a.x1.value) * ((a.x2.px - a.x1.px) / (a.x2.value - a.x1.value)),
    y: a.y1.py + (y - a.y1.value) * ((a.y2.py - a.y1.py) / (a.y2.value - a.y1.value)),
  });
  const corners: [[number, number], [number, number]][] = [
    [[761, 39.5], [790.8, 636.7]], [[790.8, 636.7], [761, 39.5]], [[761, 300], [790.8, 320]], [[700, 650], [800, 690]], [[761, 39.5], [762, 636.7]],
  ];
  for (const [A, B] of corners) {
    g.add('readLineKey', [path, A, B], () => readLineKey(img.data, img.width, img.height, A, B));
  }
  const key = readLineKey(img.data, img.width, img.height, corners[0]![0], corners[0]![1])!;
  for (const p of [[775.9, 636.72], [775.9, 93.64], [0, 0], [800, 300]] as [number, number][]) {
    g.add('keyPosition', [path, corners[0], p], () => keyPosition(key, p));
  }
  for (const L of t.lines as { level: number; points: [number, number][] }[]) {
    const pts = L.points.map(([x, y]) => toPx(x, y));
    g.add('lineInkColour', [path, pts], () => lineInkColour(img.data, img.width, img.height, pts));
    const ink = lineInkColour(img.data, img.width, img.height, pts);
    if (ink) {
      g.add('keyPositionOfColour', [path, corners[0], ink, null], () => keyPositionOfColour(key, ink));
      const md = 5 + r() * 40;
      g.add('keyPositionOfColour', [path, corners[0], ink, md], () => keyPositionOfColour(key, ink, md));
    }
  }
  for (let i = 0; i < 40; i++) {
    const c: [number, number, number] = [Math.floor(r() * 256), Math.floor(r() * 256), Math.floor(r() * 256)];
    g.add('keyPositionOfColour', [path, corners[0], c, null], () => keyPositionOfColour(key, c));
  }
  g.add('lineInkColour', [path, [{ x: -5, y: 3 }, { x: 10, y: 10 }]], () => lineInkColour(img.data, img.width, img.height, [{ x: -5, y: 3 }, { x: 10, y: 10 }]));
  for (let i = 0; i < 300; i++) {
    const ta = { t: r() < 0.1 ? 0.5 : r(), value: r() < 0.15 ? 0 : (r() - 0.2) * 10 ** Math.floor(r() * 6 - 2) };
    const tb = { t: r() < 0.1 ? ta.t : r(), value: (r() - 0.1) * 10 ** Math.floor(r() * 6 - 2) };
    const tt = r() * 1.4 - 0.2, log = r() < 0.4, len = Math.floor(r() * 800);
    g.add('keyValueAt', [tt, ta, tb, log], () => keyValueAt(tt, ta, tb, log));
    g.add('keyResolution', [len, ta, tb, log, tt], () => keyResolution(len, ta, tb, log, tt));
  }
  g.add('keyValueAt', [0.5, { t: 0, value: 1 }, { t: 1, value: 100 }, true], () => keyValueAt(0.5, { t: 0, value: 1 }, { t: 1, value: 100 }, true));
  g.add('keyResolution', [300, { t: 0, value: 10000 }, { t: 1, value: 10010 }, false, 0.3], () => keyResolution(300, { t: 0, value: 10000 }, { t: 1, value: 10010 }, false, 0.3));
  g.write();
});
