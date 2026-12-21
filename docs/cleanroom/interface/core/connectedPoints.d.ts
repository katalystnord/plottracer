export declare class ConnectedPoints {
    protected _connections: number[][];
    protected _connectivity: number;
    constructor(connectivity: number);
    addConnection(plist: number[]): void;
    getConnectionAt(index: number): number[] | undefined;
    connectionCount(): number;
}
export declare class DistanceMeasurement extends ConnectedPoints {
    constructor();
    getDistance(index: number): number | undefined;
}
export declare class AngleMeasurement extends ConnectedPoints {
    constructor();
}
export declare class AreaMeasurement extends ConnectedPoints {
    constructor();
}
