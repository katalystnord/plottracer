import type { Point2D } from './segmentFill.js';
export interface Blob {
    centroid: Point2D;
    area: number;
    diameter: number;
    bbox: {
        minX: number;
        minY: number;
        maxX: number;
        maxY: number;
    };
    members?: Int32Array;
}
export interface BlobDetectOptions {
    trackMembership?: boolean;
    minDiameter?: number;
    maxDiameter?: number;
}
export declare function detectBlobs(mask: Uint8Array, width: number, height: number, opts?: BlobDetectOptions): Blob[];
export declare function markerCentres(blob: Blob, width: number, opts?: {
    radius?: number;
    keep?: number;
    minDiameter?: number;
}): Point2D[];
