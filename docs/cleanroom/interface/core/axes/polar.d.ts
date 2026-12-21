import type { Calibration } from '../calibration.js';
import type { AxesMetadata } from './types.js';
export declare class PolarAxes {
    calibration: Calibration | null;
    name: string;
    isCalibrated(): boolean;
    calibrate(calib: Calibration, is_degrees: boolean, is_clockwise: boolean, is_log_r: boolean, is_circular?: boolean): boolean;
    isCircularPlot(): boolean;
    isThetaDegrees(): boolean;
    isThetaClockwise(): boolean;
    isRadialLog(): boolean;
    pixelToData(pxi: number, pyi: number): number[];
    dataToPixel(_r: number, _theta: number): {
        x: number;
        y: number;
    };
    getMetadata(): AxesMetadata;
    setMetadata(obj: AxesMetadata): void;
    numCalibrationPointsRequired(): number;
    getDimensions(): number;
    getAxesLabels(): string[];
}
