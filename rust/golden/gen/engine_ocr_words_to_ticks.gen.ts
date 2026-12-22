import { test } from 'vitest';
import { readFileSync, writeFileSync } from 'node:fs';
import { wordsToTicks, type OcrWord } from '../../../engine/ocrWordsToTicks';
import { deskewBand } from '../../../engine/ocrDeskew';
import { Golden, rng } from './_golden';

/** `toSource` as plain data: null is the identity; otherwise the straightened frame of a w x h band turned by
 * `radians` (deskewBand's own map), shifted by the band's origin in the figure. */
/** The en and em dashes, built from their code points. */
const EN = String.fromCharCode(0x2013), EM = String.fromCharCode(0x2014);

type Frame = { w: number; h: number; radians: number; ox: number; oy: number } | null;
function sourceOf(f: Frame): (x: number, y: number) => { x: number; y: number } {
  if (!f) return (x, y) => ({ x, y });
  const b = deskewBand(new Uint8ClampedArray(f.w * f.h * 4), f.w, f.h, f.radians);
  return (x, y) => { const p = b.toSource(x, y); return { x: p.x + f.ox, y: p.y + f.oy }; };
}

test('golden: engine/ocrWordsToTicks', () => {
  const g = new Golden('engine_ocr_words_to_ticks');
  const r = rng(8);
  const ri = (n: number) => Math.floor(r() * n);
  const add = (words: OcrWord[], frame: Frame, dividers: { x: number; y: number }[], along: 'x' | 'y', axisAt: number) =>
    g.add('wordsToTicks', [words, frame, dividers, along, axisAt], () => wordsToTicks({ words, toSource: sourceOf(frame), dividers, along, axisAt }));
  // the unit tests' own words
  const DIV = [0, 100, 200, 300, 400].map((x) => ({ x, y: 200 }));
  const w = (text: string, x0: number, x1: number, y0 = 210, y1 = 225, confidence = 90): OcrWord => ({ text, confidence, bbox: { x0, y0, x1, y1 } });
  add([w('Day', 20, 50, 211, 225), w('3', 54, 62, 210, 224)], null, DIV, 'x', 200);
  add([w('dose', 52, 80, 228, 242), w('High', 20, 48, 211, 225), w('(mg)', 20, 46, 229, 243)], null, DIV, 'x', 200);
  add([w('Kenaf', 20, 80), w('Jute', 120, 180), w('Flax', 320, 380)], null, DIV, 'x', 200);
  add([w('Sea', 20, 60, 210, 225), w('island', 20, 80, 230, 245)], null, DIV, 'x', 200);
  add([w('Sea', 20, 60, 210, 225, 96), w('isiand', 20, 80, 230, 245, 41)], null, DIV, 'x', 200);
  add([w('Kenaf', 210, 260, 20, 80)], null, DIV.map((d) => ({ x: 200, y: d.x })), 'y', 200);
  add([w('  ', 20, 30), w('Kenaf', 20, 80)], null, DIV, 'x', 200);
  add([w('2021-01-01', -40, -20)], null, DIV, 'x', 200);
  add([w('2021-01-08', 420, 440)], null, DIV, 'x', 200);
  add([w('-', 20, 30), w(EN, 120, 130), w('pH 7.4', 140, 180), w('n=12', 320, 360), w('Ö', 220, 230), w('٣', 240, 250)], null, DIV, 'x', 200);
  add([w('Q1', 20, 40, 210, 225, 74), w('EE', 20, 60, 150, 170, 16), w('A', 50, 60, 180, 190, 10), w('-', 30, 40, 201, 203, 0)], null, DIV, 'x', 200);
  add([w('x', 10, 20)], null, [{ x: 0, y: 0 }], 'x', 0);
  // seeded: words scattered around a band, read in a turned frame, along either dimension, dividers either way
  const texts = ['Kenaf', 'Jute', '2021-01-08', '-', EM, ' ', '', 'pH 7.4', 'Q3', 'EEE', 'Sea', 'island', '0', '·', 'α-helix'];
  for (let c = 0; c < 250; c++) {
    const n = 2 + ri(6), pitch = 30 + r() * 80, start = r() * 50;
    const along = r() < 0.7 ? 'x' : 'y';
    const axisAt = 100 + r() * 300;
    let dividers = Array.from({ length: n + 1 }, (_, i) => (along === 'x' ? { x: start + i * pitch, y: axisAt } : { x: axisAt, y: start + i * pitch }));
    if (r() < 0.2) dividers = dividers.reverse();
    const frame: Frame = r() < 0.4 ? null : { w: Math.round(n * pitch + 40), h: 40 + ri(60), radians: [Math.PI / 4, -Math.PI / 4, Math.PI / 2, 0.3, (r() - 0.5) * 2][ri(5)]!, ox: start - 20, oy: axisAt };
    const words: OcrWord[] = Array.from({ length: ri(14) }, () => {
      const x0 = r() * (n * pitch + 80) - 40, y0 = r() * 120 - 20, bw = 5 + r() * 50, bh = 6 + r() * 14;
      return { text: texts[ri(texts.length)]!, confidence: r() < 0.1 ? 0 : Math.round(r() * 100), bbox: { x0, y0, x1: x0 + bw, y1: y0 + bh } };
    });
    add(words, frame, dividers, along, axisAt);
  }
  g.write();
  // The dash characters as {U+2013} and {U+2014}: the repository refuses them in any spelling, so the replay decodes these
  const file = 'rust/golden/data/engine_ocr_words_to_ticks.json';
  writeFileSync(file, readFileSync(file, 'utf8').split(EN).join('{U+2013}').split(EM).join('{U+2014}'));
});
