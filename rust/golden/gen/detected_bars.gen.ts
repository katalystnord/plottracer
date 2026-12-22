import { test } from 'vitest';
import {
  withDetectedBars,
  DETECTED_BAR_SCORE,
  SAME_BAR,
  OWN_COLOUR,
  OWN_INK,
  type BarBox,
  type DetectedBarProposal,
} from '../../../algorithms/detectedBars';
import { Golden, rng } from './_golden';

/** The callbacks are recorded as data: `inDataArea` is "the box's center lies in `area`", `belongs` is
 *  "(start.x + start.y) % `mod` is not 0", and `make` tags the box. The Rust test builds the same closures. */
test('golden: algorithms/detected_bars', () => {
  const g = new Golden('detected_bars');
  const r = rng(91);
  const ri = (n: number) => Math.floor(r() * n);
  g.add('constants', [], () => [DETECTED_BAR_SCORE, SAME_BAR, OWN_COLOUR, OWN_INK]);

  type Tagged = BarBox & { tag: string };
  for (let i = 0; i < 400; i++) {
    const boxes: Tagged[] = Array.from({ length: ri(4) }, () => {
      const x = ri(200), y = ri(200);
      return { start: { x, y }, end: { x: x + ri(30), y: y + ri(30) }, tag: 'color' };
    });
    const detected: DetectedBarProposal[] = [];
    for (let k = 0; k < ri(9); k++) {
      const u = r();
      const x0 = r() * 200, y0 = r() * 200;
      const d = { x0, y0, x1: x0 + r() * 40 - 3, y1: y0 + r() * 60 - 3, score: [0.5, 0.49, 0.9, 0.7, 0.7, 1, NaN, Infinity][ri(8)]! };
      if (u < 0.25 && detected.length) {
        // The same bar given twice, slightly shifted.
        const p = detected[ri(detected.length)]!;
        detected.push({ x0: p.x0 + r() * 4, y0: p.y0 + r() * 4, x1: p.x1 + r() * 4, y1: p.y1 + r() * 4, score: r() });
      } else if (u < 0.28) {
        detected.push({ ...d, x0: NaN });
      } else if (u < 0.33) {
        detected.push({ ...d, x0: 10.5, x1: 20.5, y0: -2.5, y1: 30.5 }); // halves round up
      } else detected.push(d);
    }
    const area = { x0: ri(50), y0: ri(50), x1: 150 + ri(60), y1: 150 + ri(60) };
    const mod = 2 + ri(4);
    const inDataArea = (b: BarBox) => {
      const cx = (b.start.x + b.end.x) / 2, cy = (b.start.y + b.end.y) / 2;
      return cx >= area.x0 && cx <= area.x1 && cy >= area.y0 && cy <= area.y1;
    };
    const belongs = (b: BarBox) => (b.start.x + b.start.y) % mod !== 0;
    const make = (b: BarBox): Tagged => ({ start: b.start, end: b.end, tag: 'made' });
    g.add('withDetectedBars', { boxes, detected, area, mod }, () => withDetectedBars(boxes, detected, belongs, inDataArea, make));
  }
  // Exactly at the IoU threshold: [5,25]x[5,15] against [5,15]x[5,15] is 100 / 200.
  {
    const detected = [
      { x0: 5, y0: 5, x1: 25, y1: 15, score: 0.9 },
      { x0: 5, y0: 5, x1: 15, y1: 15, score: 0.8 },
      { x0: 35, y0: 5, x1: 45, y1: 15, score: 0.7 },
    ];
    const area = { x0: -100, y0: -100, x1: 500, y1: 500 };
    const make = (b: BarBox): Tagged => ({ start: b.start, end: b.end, tag: 'made' });
    g.add('withDetectedBars', { boxes: [], detected, area, mod: 1000 }, () =>
      withDetectedBars([] as Tagged[], detected, (b) => (b.start.x + b.start.y) % 1000 !== 0, () => true, make));
  }
  g.write();
});
