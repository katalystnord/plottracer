import { test } from 'vitest';
import { colourMeasureReading } from '../../../engine/colourMeasure';
import { sampleColorBar, type ColorBarStrip } from '../../../algorithms/colorBar';
import type { ColorScale } from '../../../algorithms/colorScale';
import type { RGB } from '../../../algorithms/colorFilter';
import { Golden, rng } from './_golden';

test('golden: engine/colour_measure', () => {
  const g = new Golden('engine_colour_measure');
  const r = rng(304);
  const W = 201, H = 21;
  const stripOf = (paint: (t: number) => RGB): ColorBarStrip | null => {
    const data = new Uint8ClampedArray(W * H * 4);
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const c = paint(x / (W - 1));
      const i = (y * W + x) * 4;
      data[i] = c[0]; data[i + 1] = c[1]; data[i + 2] = c[2]; data[i + 3] = 255;
    }
    return sampleColorBar(data, W, H, { x: 0, y: 10 }, { x: W - 1, y: 10 }).strip;
  };
  const grey = stripOf((t) => { const v = Math.round(t * 255); return [v, v, v]; })!;
  const diverging = stripOf((t) => { const v = Math.round(Math.abs(2 * t - 1) * 255); return [255, 255 - v, 255 - v]; })!;
  const viridisish = stripOf((t) => [Math.round(68 + 185 * t), Math.round(1 + 230 * t * (1 - t) * 2), Math.round(84 + 50 * (1 - t))])!;
  const strips = [grey, diverging, viridisish];
  // each strip recorded once; a scale names its strip by index (the strip is the INPUT here, as sampled)
  strips.forEach((st, k) => g.add('strip', [k], () => st));
  const spec = (s: ColorScale | null) => (s === null ? null : { strip: strips.indexOf(s.strip), ticks: s.ticks, log: s.log });
  const tick = (x: number, value: number) => ({ point: { x, y: 10 }, value });
  const scales: (ColorScale | null)[] = [null];
  for (const strip of strips) {
    scales.push({ strip, ticks: [tick(0, 0), tick(200, 100)], log: false });
    scales.push({ strip, ticks: [tick(20, 10), tick(180, -5)], log: false });
    scales.push({ strip, ticks: [tick(0, 1), tick(200, 1000)], log: true });
    scales.push({ strip, ticks: [tick(0, -1), tick(200, 1000)], log: true }); // refused: log needs positive
    scales.push({ strip, ticks: [tick(50, 3), tick(50, 7)], log: false }); // refused: ticks coincide
    scales.push({ strip, ticks: [tick(10, 3), tick(150, 3)], log: false }); // refused: equal values
  }
  const colours: RGB[] = [[0, 0, 0], [255, 255, 255], [128, 128, 128], [255, 0, 0], [255, 128, 128], [0, 255, 0], [140, 116, 60]];
  for (const s of scales) {
    for (const c of colours) g.add('colourMeasureReading', [c, spec(s)], () => colourMeasureReading(c, s));
    for (let i = 0; i < 25; i++) {
      const c: RGB = [Math.floor(r() * 256), Math.floor(r() * 256), Math.floor(r() * 256)];
      const t = r();
      const onKey = s ? s.strip.samples[Math.floor(t * s.strip.samples.length)]!.rgb : c;
      const pick = r() < 0.6 ? ([...onKey] as RGB) : c;
      g.add('colourMeasureReading', [pick, spec(s)], () => colourMeasureReading(pick, s));
    }
  }
  g.write();
});
