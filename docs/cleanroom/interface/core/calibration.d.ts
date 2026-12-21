export interface CalibrationPoint {
    px: number;
    py: number;
    dx: number | string | null;
    dy: number | string | null;
    dz: number | string | null;
}
export declare class Calibration {
    constructor(dim?: number);
    getCount(): number;
    getDimensions(): number;
    addPoint(pxi: number, pyi: number, dxi: number | string, dyi: number | string, dzi?: number | string): void;
    getPoint(index: number): CalibrationPoint | null;
    changePointPx(index: number, npx: number, npy: number): void;
    setDataAt(index: number, dxi: number | string, dyi: number | string, dzi?: number | string): void;
    findNearestPoint(x: number, y: number, threshold?: number): number;
    selectPoint(index: number): void;
    selectNearestPoint(x: number, y: number, threshold?: number): void;
    getSelectedPoints(): number[];
    unselectAll(): void;
    isPointSelected(index: number): boolean;
}
