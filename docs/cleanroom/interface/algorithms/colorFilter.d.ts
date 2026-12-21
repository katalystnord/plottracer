export type RGB = readonly [number, number, number];
export type ColorFilterMode = 'foreground' | 'background';
export interface FilterRegion {
    x: number;
    y: number;
    width: number;
    height: number;
}
export interface ColorFilterResult {
    mask: Uint8Array;
    count: number;
}
export declare function colorFilter(src: Uint8ClampedArray | Uint8Array, width: number, height: number, target: RGB, tolerance: number, mode?: ColorFilterMode, region?: FilterRegion): ColorFilterResult;
export declare function maskToRGBA(mask: Uint8Array, width: number, height: number, rgba: readonly [number, number, number, number]): Uint8ClampedArray;
