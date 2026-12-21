import { Color } from './color.js';
export type PixelMetadata = Record<string, unknown> | null | undefined;
export interface PixelPoint {
    x: number;
    y: number;
    metadata: PixelMetadata;
}
export interface Point2D {
    x: number;
    y: number;
}
export declare class Dataset {
    name: string;
    variableNames: string[];
    colorRGB: Color;
    constructor(dim?: number);
    hasMetadata(): boolean;
    setMetadataKeys(metakeys: string[]): void;
    getMetadataKeys(): string[];
    addPixel(pxi: number, pyi: number, mdata?: PixelMetadata): number;
    getPixel(index: number): PixelPoint;
    getAllPixels(): PixelPoint[];
    setPixelAt(index: number, pxi: number, pyi: number): void;
    setMetadataAt(index: number, mdata: PixelMetadata): void;
    insertPixel(index: number, pxi: number, pyi: number, mdata?: PixelMetadata): void;
    removePixelAtIndex(index: number): void;
    removeLastPixel(): number;
    findNearestPixel(x: number, y: number, threshold?: number | string): number;
    removeNearestPixel(x: number, y: number, threshold?: number): number;
    clearAll(): void;
    reorderPixels(order: readonly number[]): boolean;
    getCount(): number;
    getSlotNames(): string[];
    setSlotNames(pointGroups: string[]): void;
    adoptSlots(pointGroups: string[]): void;
    hasSlots(): boolean;
    getPointGroupsCount(): number;
    getSlotIndexInTuple(tupleIndex: number, pixelIndex: number): number;
    getPixelIndexesInGroup(groupIndex: number): (number | null)[];
    removeSlotFromTuples(groupIndex: number): void;
    addTuple(pixelIndex: number): number | null;
    addEmptyTupleAt(tupleIndex: number): void;
    addToTupleAt(tupleIndex: number, groupIndex: number, pixelIndex: number): void;
    swapTupleSlots(tupleIndex: number, groupA: number, groupB: number): void;
    removeTuple(tupleIndex: number): void;
    removeFromTupleAt(tupleIndex: number, pixelIndex: number): void;
    getTupleIndex(pixelIndex: number): number;
    getTuple(tupleIndex: number): (number | null)[];
    getTupleCount(): number;
    getAllTuples(): (number | null)[][];
    isTupleEmpty(tupleIndex: number): boolean;
    refreshTuplesAfterGroupAdd(count: number): void;
    refreshTuplesAfterPixelRemoval(removedPixelIndex: number): void;
    getMetadata(): Record<string, unknown>;
    setMetadata(obj: Record<string, unknown>): void;
}
