import type { Calibration } from '../calibration.js';
import type { AxesMetadata } from './types.js';
export interface Orientation {
    axes: 'X' | 'Y';
    direction: 'increasing' | 'decreasing';
    angle: number;
}
export declare class BarAxes {
    calibration: Calibration | null;
    name: string;
    isCalibrated(): boolean;
    calibrate(calibration: Calibration, isLog: boolean, isRotated: boolean): boolean;
    pixelToData(pxi: number, pyi: number): number[];
    dataToPixel(value: number, _unused?: number): {
        x: number;
        y: number;
    };
    isLog(): boolean;
    isRotated(): boolean;
    setBaseline(has: boolean, value: number): void;
    hasDeclaredBaseline(): boolean;
    setStacked(stacked: boolean): void;
    isStacked(): boolean;
    setCandlesFlipped(flipped: boolean): void;
    candlesFlipped(): boolean;
    getBaselineValue(): number;
    calculateOrientation(): Orientation;
    getOrientation(): Orientation;
    getMetadata(): AxesMetadata;
    setMetadata(obj: AxesMetadata): void;
    numCalibrationPointsRequired(): number;
    getDimensions(): number;
    getAxesLabels(): string[];
}
