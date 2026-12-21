import type { PixelPoint } from './dataset.js';
import { type PrecisionMode } from './exportPrecision.js';
export type ExportValue = string | number | null;
export interface ExportableAxes {
    pixelToData(px: number, py: number): number[];
    getAxesLabels(): string[];
}
export declare function exportLabelsFor(axes: ExportableAxes): string[];
export declare function valueAtPixel(ptIndex: number, axes: ExportableAxes, pixel: PixelPoint, mode?: PrecisionMode): ExportValue[];
