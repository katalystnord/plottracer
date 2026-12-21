export declare function taninverse(y: number, x: number): number;
export declare function sqDist2d(x1: number, y1: number, x2: number, y2: number): number;
export declare function dist2d(x1: number, y1: number, x2: number, y2: number): number;
export type Mat2x2 = [number, number, number, number];
export type Vec2 = [number, number];
export declare const mat: {
    det2x2(m: Mat2x2): number;
    inv2x2(m: Mat2x2): Mat2x2;
    mult2x2(m1: Mat2x2, m2: Mat2x2): Mat2x2;
    mult2x2Vec(m: Mat2x2, v: Vec2): Vec2;
    multVec2x2(v: Vec2, m: Mat2x2): Vec2;
};
export interface CubicSpline {
    x: number[];
    y: number[];
    len: number;
    d: number[];
}
export interface Circle {
    x0: number;
    y0: number;
    radius: number;
}
export declare function getCircleFrom3Pts(pts: [Vec2, Vec2, Vec2]): Circle;
export declare function fitCircle(pts: readonly Vec2[]): Circle | null;
export interface Ellipse {
    x0: number;
    y0: number;
    ax: number;
    ay: number;
    bx: number;
    by: number;
}
export declare function fitEllipse(pts: readonly Vec2[]): Ellipse | null;
export declare function circleFitResidual(pts: readonly Vec2[], circle: Circle): number;
export declare function normalizeAngleDeg(angleDeg: number): number;
export declare function sineBetween(ax: number, ay: number, bx: number, by: number): number;
export declare const MIN_READABLE_SINE = 0.01;
