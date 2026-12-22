import { test } from 'vitest';
import { fitToContainer, imageToScreen, isClick, panBy, scaleToSlider, screenToImage, sliderToScale, zoomAt, zoomByFactor, type ViewLimits } from '../../../engine/canvasView';
import { Golden, rng } from './_golden';

test('golden: engine/canvas_view', () => {
  const g = new Golden('engine_canvas_view');
  const r = rng(307);
  const pick = <T,>(xs: T[]): T => xs[Math.floor(r() * xs.length)]!;
  const view = () => ({ scale: pick([1, 0.5, 2, 0.05, 20, r() * 5 + 0.01]), offsetX: (r() - 0.5) * 800, offsetY: (r() - 0.5) * 800 });
  const limits = (): ViewLimits | undefined => (r() < 0.6 ? undefined : { minScale: pick([0.05, 0.1, 0.01]), maxScale: pick([20, 8, 100]) });
  const D = { minScale: 0.05, maxScale: 20 };
  for (let i = 0; i < 150; i++) {
    const a = [pick([800, 1, 4000, 0]), pick([600, 1, 3000, 0]), pick([1024, 500, 100]), pick([768, 300, 2000])].map((v) => v * (0.5 + r()));
    g.add('fitToContainer', a, () => fitToContainer(a[0]!, a[1]!, a[2]!, a[3]!));
    const v = view(), cx = r() * 1000, cy = r() * 800, f = pick([1.1, 1 / 1.1, 2, 0.5, 100, 1e-4, r() * 3]), L = limits();
    g.add('zoomByFactor', [v, cx, cy, f, L ?? D], () => zoomByFactor(v, cx, cy, f, L));
    const wd = pick([-100, 100, -1200, 53, 0, (r() - 0.5) * 3000]);
    g.add('zoomAt', [v, cx, cy, wd, L ?? D], () => zoomAt(v, cx, cy, wd, L));
    const s = pick([1, 0.05, 20, 0.01, 50, r() * 10, 0, -1]);
    g.add('scaleToSlider', [s, L ?? D], () => scaleToSlider(s, L));
    const sl = pick([0, 50, 100, -5, 120, r() * 100]);
    g.add('sliderToScale', [sl, L ?? D], () => sliderToScale(sl, L));
    const dx = (r() - 0.5) * 100, dy = (r() - 0.5) * 100;
    g.add('panBy', [v, dx, dy], () => panBy(v, dx, dy));
    g.add('screenToImage', [v, cx, cy], () => screenToImage(v, cx, cy));
    g.add('imageToScreen', [v, cx, cy], () => imageToScreen(v, cx, cy));
    const ex = cx + pick([0, 3, 4, 5, -2.8, 2.8284271247461903]), ey = cy + pick([0, 3, 4, 2.8284271247461903]);
    const th = r() < 0.5 ? undefined : pick([0, 4, 10]);
    g.add('isClick', [cx, cy, ex, ey, th ?? 4], () => isClick(cx, cy, ex, ey, th));
  }
  g.write();
});
