import type { Calibration } from '../calibration.js';
import type { AxesMetadata } from './types.js';
export declare class ImageAxes {
    calibration: Calibration | null;
    name: string;
    isCalibrated(): boolean;
    calibrate(): boolean;
    pixelToData(pxi: number, pyi: number): number[];
    dataToPixel(x: number, y: number): {
        x: number;
        y: number;
    };
    getMetadata(): AxesMetadata;
    setMetadata(obj: AxesMetadata): void;
    numCalibrationPointsRequired(): number;
    getDimensions(): number;
    getAxesLabels(): string[];
}
