import type { Calibration } from '../calibration.js';
import type { AxesMetadata } from './types.js';
export declare class TernaryAxes {
    calibration: Calibration | null;
    name: string;
    isCalibrated(): boolean;
    calibrate(calib: Calibration, range100: boolean): boolean;
    isRange100(): boolean;
    getCornerNames(): string[];
    pixelToData(pxi: number, pyi: number): number[];
    dataToPixel(_a: number, _b: number, _c?: number): {
        x: number;
        y: number;
    };
    getMetadata(): AxesMetadata;
    setMetadata(obj: AxesMetadata): void;
    numCalibrationPointsRequired(): number;
    getDimensions(): number;
    getAxesLabels(): string[];
}
