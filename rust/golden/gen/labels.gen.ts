import { test } from 'vitest';
import { readFileSync } from 'node:fs';
import { findLines } from '../../../algorithms/findLines/lines';
import { labelSlots, slotCrop, readSlots, levelsFromReads, type LabelSlot } from '../../../algorithms/findLines/labels';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

function fnv(b: ArrayLike<number>): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < b.length; i++) h = Math.imul(h ^ b[i]!, 0x01000193) >>> 0;
  return h.toString(16);
}

/** The label slots of the contour figures' found lines, their crops, and the reading rules on the unit tests' reads
 * plus seeded ones (OCR's stray spaces, minus signs and dropped points). */
test('golden: algorithms/find_lines/labels', () => {
  const g = new Golden('labels');
  const r = rng(43);
  const figs: [string, [number, number, number], { x0: number; y0: number; x1: number; y1: number }][] = [];
  {
    const t = JSON.parse(readFileSync('samples/contour-potential-energy.truth.json', 'utf8'));
    const a = t.calibration.anchors;
    figs.push(['samples/contour-potential-energy.png', [0x22, 0x22, 0x22], { x0: a.x1.px, y0: a.y2.py, x1: a.x2.px, y1: a.y1.py }]);
  }
  {
    const t = JSON.parse(readFileSync('algorithms/__tests__/fixtures/findLines/contour-coloured-key.truth.json', 'utf8'));
    const a = t.calibration.anchors;
    figs.push(['algorithms/__tests__/fixtures/findLines/contour-coloured-key.png', [0x25, 0x85, 0x8e], { x0: a.x1.px, y0: a.y2.py, x1: a.x2.px, y1: a.y1.py }]);
  }
  const allSlots: LabelSlot[] = [];
  for (const [path, ink, box] of figs) {
    const img = readPng(path);
    const res = findLines(img.data, img.width, img.height, ink, box, { contour: true });
    for (const lw of [res.lineWidth, 0.5, 4]) {
      g.add('labelSlots', [res.lines, res.labelInk, lw], () => labelSlots(res.lines, res.labelInk, lw));
    }
    const slots = labelSlots(res.lines, res.labelInk, res.lineWidth);
    allSlots.push(...slots);
    slots.forEach((s, i) => {
      const th = i % 3 === 0 ? 48 : 20 + r() * 60, m = Math.floor(r() * 20), cut = i % 4 === 1 ? null : i % 4 === 2 ? r() : 0.75;
      g.add('slotCrop', [path, s, th, m, cut], () => {
        const c = slotCrop(img.data, img.width, img.height, s, th, m, cut);
        return { width: c.width, height: c.height, hash: fnv(c.data) };
      });
    });
    // slots past the image's edge
    const edge: LabelSlot = { line: 0, p0: [-10, -5], p1: [20, 8], angle: -23, halfH: 6, inkFrom: 2, inkTo: 25 };
    g.add('slotCrop', [path, edge, 48, 12, 0.75], () => { const c = slotCrop(img.data, img.width, img.height, edge, 48, 12, 0.75); return { width: c.width, height: c.height, hash: fnv(c.data) }; });
  }
  const read = (text: string, confidence: number | null = 0.95) => ({ text, confidence });
  const minus = String.fromCodePoint(0x2212), en = String.fromCodePoint(0x2013);
  const sets = [
    [read('10'), read('20'), read('30'), read('4.0', 0.85)],
    [read(`${en}20`), read(`${minus}10`), read('0'), read('10')],
    [read('0'), read('0.5'), read('1'), read('1.5')],
    [read('0.2'), read('0.4'), read('30'), read('0.6')],
    [read('4', 0.5)], [read('02')], [read('a3'), read(`${minus}0.5`)], [read('2'), read('3')],
    [read(' 1 .5\u00a0'), read('\ufeff2.5'), read('3\u00855'), read('\u20034.50'), read('', null), read('-07'), read('1.', 0.99), read('.5'), read('--1')],
    [read('0.4', 0.9)], [read('0.4', 0.8)], [read('0.4', 0.799), read('5', 0.0049), read('5', 0.005)],
  ];
  // texts recorded as code points: the repository refuses an en dash in any file, data included
  const cp = (s: { text: string | null; confidence: number | null }[]) => s.map((x) => ({ text: x.text === null ? null : [...x.text].map((c) => c.codePointAt(0)!), confidence: x.confidence }));
  for (const s of sets) {
    g.add('readSlots', [cp(s), null], () => readSlots(s));
    g.add('readSlots', [cp(s), 0.95], () => readSlots(s, 0.95));
  }
  g.add('readSlots', [[{ text: null, confidence: 0.9 }], null], () => readSlots([{ text: null as unknown as string, confidence: 0.9 }]));
  const pieces = ['0', '1', '2', '5', '.', '-', minus, en, ' ', 'O', 'l', '\t', '00'];
  for (let k = 0; k < 120; k++) {
    const n = 1 + Math.floor(r() * 8);
    const s = Array.from({ length: n }, () => {
      const len = Math.floor(r() * 6);
      const text = Array.from({ length: len }, () => pieces[Math.floor(r() * (r() < 0.7 ? 5 : pieces.length))]).join('');
      return read(text, r() < 0.15 ? null : 0.5 + r() * 0.5);
    });
    const mc = r() < 0.5 ? null : r();
    g.add('readSlots', [cp(s), mc], () => (mc === null ? readSlots(s) : readSlots(s, mc)));
    // their levels, on slots spread over a few lines
    const lines = 1 + Math.floor(r() * 4);
    const slots = s.map((_, i) => ({ ...(allSlots[i % allSlots.length] ?? allSlots[0]!), line: Math.floor(r() * lines) }));
    const reads = mc === null ? readSlots(s) : readSlots(s, mc);
    g.add('levelsFromReads', [lines, slots.map((x) => x.line), reads.map((x) => x.value)], () => levelsFromReads(lines, slots, reads));
  }
  g.write();
});
