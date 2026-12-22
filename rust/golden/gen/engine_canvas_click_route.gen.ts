import { test } from 'vitest';
import { indexOfPlacedPoint, routeCanvasClick, type CanvasClickInput } from '../../../engine/canvasClickRoute';
import type { ToolMode } from '../../../engine/toolMode';
import { Golden, rng } from './_golden';

const MODES: ToolMode[] = ['pan', 'calibrate', 'place-point', 'select', 'eraser', 'segment-fill', 'color-trace', 'measure', 'image-edit', 'error-bars', 'interpolate', 'find-lines', 'cut', 'extract', 'legend'];

test('golden: engine/canvas_click_route', () => {
  const g = new Golden('engine_canvas_click_route');
  const r = rng(405);
  for (const eyedropper of [null, 'grid', 'series', 'trace', 'find-one'] as const)
    for (const mode of MODES)
      for (const figureCaptured of [false, true])
        for (const hasImage of [undefined, false, true])
          for (const readsCellsFromAGrid of [undefined, false, true]) {
            if (eyedropper !== null && r() < 0.8) continue;
            const input: CanvasClickInput = { eyedropper, mode, figureCaptured };
            if (hasImage !== undefined) input.hasImage = hasImage;
            if (readsCellsFromAGrid !== undefined) input.readsCellsFromAGrid = readsCellsFromAGrid;
            g.add('routeCanvasClick', [{ eyedropper, mode, figureCaptured, hasImage: hasImage ?? null, readsCellsFromAGrid: readsCellsFromAGrid ?? null }], () => routeCanvasClick(input));
          }
  for (let i = 0; i < 100; i++) {
    const pts = Array.from({ length: Math.floor(r() * 5) }, () => ({ px: Math.floor(r() * 5), py: Math.floor(r() * 5) }));
    const px = Math.floor(r() * 5), py = Math.floor(r() * 5), fb = r() < 0.5;
    g.add('indexOfPlacedPoint', [pts, px, py, fb], () => indexOfPlacedPoint(pts, px, py, fb));
  }
  g.write();
});
