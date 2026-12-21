import type { Calibration } from '../calibration.js';
import type { AxesMetadata } from './types.js';
export declare class XYAxes {
    calibration: Calibration | null;
    name: string;
    getBounds(): {
        x1: number;
        x2: number;
        y3: number;
        y4: number;
    };
    isCalibrated(): boolean;
    calibrate(calib: Calibration, isLogX: boolean, isLogY: boolean, noRotationCorrection: boolean): boolean;
    pixelToData(pxi: number, pyi: number): number[];
    dataToPixel(x: number, y: number): {
        x: number;
        y: number;
    };
    isDate(varIndex: number): boolean;
    getInitialDateFormat(varIndex: number): string | null;
    isLogX(): boolean;
    isLogXNegative(): boolean;
    isLogY(): boolean;
    isLogYNegative(): boolean;
    noRotation(): boolean;
    getOrientation(): {
        axes: string;
        direction: string;
        angle: number;
    };
    getMetadata(): AxesMetadata;
    setMetadata(obj: AxesMetadata): void;
    numCalibrationPointsRequired(): number;
    getDimensions(): number;
    getAxesLabels(): string[];
}
