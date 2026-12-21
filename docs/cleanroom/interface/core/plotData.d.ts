import { Dataset, type PixelMetadata } from './dataset.js';
import { XYAxes } from './axes/xy.js';
import { BarAxes } from './axes/bar.js';
import { PolarAxes } from './axes/polar.js';
import { TernaryAxes } from './axes/ternary.js';
import { MapAxes, type OriginLocation } from './axes/map.js';
import { ImageAxes } from './axes/image.js';
import { CircularChartRecorderAxes, type RotationDirection, type RotationTime } from './axes/circularChartRecorder.js';
import { SpiderAxes } from './axes/spider.js';
import { PieAxes } from './axes/pie.js';
import { DistanceMeasurement, AngleMeasurement, AreaMeasurement } from './connectedPoints.js';
import { CategoryAxis, type TickConvention } from './categoryAxis.js';
export type AnyAxes = XYAxes | BarAxes | PolarAxes | TernaryAxes | MapAxes | ImageAxes | CircularChartRecorderAxes | SpiderAxes | PieAxes;
export type AnyMeasurement = DistanceMeasurement | AngleMeasurement | AreaMeasurement;
interface DocumentMetadataGroup {
    axes?: Record<string, unknown[]>;
    datasets?: Record<string, unknown[]>;
    measurements?: Record<string, unknown[]>;
}
export interface DocumentMetadata {
    file?: DocumentMetadataGroup;
    page?: DocumentMetadataGroup;
    misc?: unknown;
    [key: string]: unknown;
}
export interface SerializedAxesData {
    name: string;
    type: string;
    file?: unknown;
    page?: unknown;
    metadata?: Record<string, unknown>;
    calibrationPoints?: Array<{
        px: number;
        py: number;
        dx: unknown;
        dy: unknown;
        dz: unknown;
    }>;
    isLogX?: boolean;
    isLogY?: boolean;
    noRotation?: boolean;
    isLog?: boolean;
    isCircular?: boolean;
    isRotated?: boolean;
    hasBaseline?: boolean;
    baselineValue?: number;
    isStacked?: boolean;
    candlesFlipped?: boolean;
    isDegrees?: boolean;
    isClockwise?: boolean;
    isRange100?: boolean;
    isNormalOrientation?: boolean;
    scaleLength?: number;
    unitString?: string | undefined;
    originLocation?: OriginLocation;
    imageHeight?: number;
    startTime?: string | null;
    rotationTime?: RotationTime;
    rotationDirection?: RotationDirection;
}
export interface SerializedPixel {
    x: number;
    y: number;
    metadata?: PixelMetadata;
    value?: number[];
    tuple?: number;
    group?: number;
}
export interface SerializedDatasetData {
    name: string;
    axesName: string;
    colorRGB: [number, number, number, number];
    metadataKeys: string[];
    file?: unknown;
    page?: unknown;
    groupNames?: string[];
    metadata?: Record<string, unknown>;
    data: SerializedPixel[];
    autoDetectionData?: unknown;
    categoryAxisName?: string;
}
export interface SerializedCategoryAxisData {
    name: string;
    categories: string[];
    geometry?: SerializedCategoryGeometry;
}
export interface SerializedCategoryGeometry {
    edges: [{
        x: number;
        y: number;
    }, {
        x: number;
        y: number;
    }];
    convention: TickConvention;
    clicked?: 'ticks';
    ticks: number[];
    adjusted?: boolean;
    marked?: boolean;
    countDeclared?: boolean;
}
export interface SerializedMeasurementData {
    type: 'Distance' | 'Angle' | 'Area';
    name: string;
    axesName?: string;
    file?: unknown;
    page?: unknown;
    data: number[][];
}
export interface SerializedAxisStamp {
    x: [{
        px: number;
        py: number;
    }, {
        px: number;
        py: number;
    }];
    y: [{
        px: number;
        py: number;
    }, {
        px: number;
        py: number;
    }];
    key?: {
        at: {
            px: number;
            py: number;
        }[];
        values: string[];
        log: boolean;
    };
}
export interface SerializedHeatmapLayer {
    grid?: {
        x: number[];
        y: number[];
        axisAt?: SerializedAxisStamp;
    };
    labels?: {
        x: string[];
        y: string[];
    };
    readings?: Record<string, number>;
}
export interface NotDataRegion {
    x: number;
    y: number;
    width: number;
    height: number;
    kind?: 'legend';
}
export interface SerializedPlotData {
    version: [number, number];
    axesColl: SerializedAxesData[];
    datasetColl: SerializedDatasetData[];
    measurementColl: SerializedMeasurementData[];
    categoryAxisColl?: SerializedCategoryAxisData[];
    heatmapLayer?: SerializedHeatmapLayer;
    notDataRegions?: NotDataRegion[];
    dataArea?: {
        x: number;
        y: number;
        width: number;
        height: number;
    };
    misc?: unknown;
}
interface PreV4Data {
    axesType?: string;
    calibration?: Array<{
        px: number;
        py: number;
        dx: unknown;
        dy: unknown;
        dz: unknown;
    }>;
    axesParameters?: Record<string, unknown>;
    dataSeries?: Array<{
        name: string;
        metadataKeys: string[];
        data: Array<{
            x: number;
            y: number;
            metadata?: unknown[];
        }>;
    }>;
    distanceMeasurementData?: number[][];
    angleMeasurementData?: number[][];
}
export declare const DESERIALIZED_AXES_TYPES: ReadonlySet<string>;
export declare class PlotData {
    reset(): void;
    setDataArea(area: {
        x: number;
        y: number;
        width: number;
        height: number;
    } | null): void;
    getDataArea(): {
        x: number;
        y: number;
        width: number;
        height: number;
    } | null;
    setNotDataRegions(regions: readonly NotDataRegion[]): void;
    getNotDataRegions(): NotDataRegion[];
    setHeatmapLayer(layer: SerializedHeatmapLayer | null): void;
    getHeatmapLayer(): SerializedHeatmapLayer | null;
    setTopColors(topColors: unknown): void;
    getTopColors(): unknown;
    addAxes(ax: AnyAxes): void;
    getAxesColl(): AnyAxes[];
    getAxesNames(): string[];
    deleteAxes(ax: AnyAxes): void;
    getAxesCount(): number;
    addCategoryAxis(ax: CategoryAxis): void;
    getCategoryAxisColl(): CategoryAxis[];
    getCategoryAxisCount(): number;
    deleteCategoryAxis(ax: CategoryAxis): void;
    setCategoryAxisForDataset(ds: Dataset, ax: CategoryAxis | null): void;
    getCategoryAxisForDataset(ds: Dataset): CategoryAxis | null | undefined;
    addDataset(ds: Dataset): void;
    getDatasets(): Dataset[];
    getDatasetNames(): string[];
    getDatasetCount(): number;
    addMeasurement(ms: AnyMeasurement, skipAutoAttach?: boolean): void;
    getMeasurementColl(): AnyMeasurement[];
    getMeasurementsByType<T extends AnyMeasurement>(mtype: new () => T): T[];
    deleteMeasurement(ms: AnyMeasurement): void;
    setAxesForDataset(ds: Dataset, ax: AnyAxes | null): void;
    setAxesForMeasurement(ms: AnyMeasurement, ax: AnyAxes | null): void;
    setAutoDetectionDataForDataset(ds: Dataset, autoDetectionData: unknown): void;
    getAxesForDataset(ds: Dataset): AnyAxes | null | undefined;
    getAxesForMeasurement(ms: AnyMeasurement): AnyAxes | null | undefined;
    getAutoDetectionDataForDataset(ds: Dataset): unknown;
    getGridDetectionData(): unknown;
    deleteDataset(ds: Dataset): void;
    deserialize(data: {
        wpd?: PreV4Data & {
            version: number[];
        };
        version?: number[];
    } & Partial<SerializedPlotData>): boolean | DocumentMetadata;
    serialize(documentMetadata?: DocumentMetadata): SerializedPlotData;
}
export {};
