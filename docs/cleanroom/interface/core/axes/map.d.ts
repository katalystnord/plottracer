import type { Calibration } from '../calibration.js';
import type { AxesMetadata } from './types.js';
export type OriginLocation = 'top-left' | 'bottom-left';
export declare class MapAxes {
    calibration: Calibration | null;
    name: string;
    isCalibrated(): boolean;
    calibrate(calib: Calibration, scale_length: number | string, scale_units: string | undefined, origin_location: OriginLocation | null | undefined, image_height: number | string): boolean;
    pixelToData(pxi: number, pyi: number): number[];
    pixelToDataDistance(distancePx: number): number;
    pixelToDataArea(areaPx: number): number;
    dataToPixel(_a: number, _b: number, _c?: number): {
        x: number;
        y: number;
    };
    getScaleLength(): number;
    getUnits(): string | undefined;
    getOriginLocation(): OriginLocation;
    getImageHeight(): number;
    getMetadata(): AxesMetadata;
    setMetadata(obj: AxesMetadata): void;
    numCalibrationPointsRequired(): number;
    getDimensions(): number;
    getAxesLabels(): string[];
}
