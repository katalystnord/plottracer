/**
 * algorithms/heatmapRead.ts with its work done by plottracer-core (algorithms::heatmap_read). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import type { HeatmapCellReading, PixelProjector, ReadHeatmapOptions } from '../../../algorithms/heatmapRead';
import type { ColorScale } from '../../../algorithms/colorScale';
import { scaleIn } from './colorScale';
import { bytesOf } from './marshal';
import * as w from './wasm';

export type { HeatmapCellReading, PixelProjector, ReadHeatmapOptions } from '../../../algorithms/heatmapRead';

const STRIDE = 15;

export function readHeatmap(
  src: Uint8ClampedArray | Uint8Array,
  width: number,
  height: number,
  axes: PixelProjector,
  xDividers: readonly number[],
  yDividers: readonly number[],
  scale: ColorScale,
  options: ReadHeatmapOptions = {},
): HeatmapCellReading[] | null {
  const projector = {
    toPixel: (x: number, y: number) => {
      const p = axes.dataToPixel(x, y);
      return new Float64Array([p.x, p.y]);
    },
    toData: (x: number, y: number) => Float64Array.from(axes.pixelToData?.(x, y) ?? []),
  };
  const opts = new Float64Array([options.inset ?? NaN, options.maxSamplesPerAxis ?? NaN, options.tolerance ?? NaN]);
  const r = w.readHeatmap(
    bytesOf(src), width, height, projector, Float64Array.from(xDividers), Float64Array.from(yDividers), ...scaleIn(scale), opts,
  );
  if (!r) return null;
  const out: HeatmapCellReading[] = [];
  for (let o = 0; o < r.length; o += STRIDE) {
    out.push({
      col: r[o]!,
      row: r[o + 1]!,
      xMin: r[o + 2]!,
      xMax: r[o + 3]!,
      yMin: r[o + 4]!,
      yMax: r[o + 5]!,
      xCentre: r[o + 6]!,
      yCentre: r[o + 7]!,
      rgb: [r[o + 8]!, r[o + 9]!, r[o + 10]!],
      value: r[o + 11] === 1 ? r[o + 12]! : null,
      uniformity: r[o + 13]!,
      samples: r[o + 14]!,
    });
  }
  return out;
}
