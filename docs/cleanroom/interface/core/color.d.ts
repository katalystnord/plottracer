export declare class Color {
    constructor(r?: number, g?: number, b?: number, a?: number);
    toRGBString(): string;
    toRGBAString(): string;
    serialize(): [number, number, number, number];
    getRGB(): [number, number, number];
    deserialize(data: [number, number, number, number]): void;
}
