import type { Calibration } from '../calibration.js';
export type AxesMetadata = Record<string, unknown>;
export interface Axes {
    calibration: Calibration | null;
    isCalibrated(): boolean;
    pixelToData(px: number, py: number): number[];
    getMetadata(): AxesMetadata;
    setMetadata(obj: AxesMetadata): void;
    name: string;
}
export interface AxesStatic {
    numCalibrationPointsRequired(): number;
    getDimensions(): number;
    getAxesLabels(): string[];
}
