/**
 * core/connectedPoints.ts with its work done by plottracer-core (model::connected_points). Same classes and API;
 * the rustSwap plugin puts this file in the module's place. Each instance holds a Rust container; a connection
 * read back is a copy of the numbers added (the TypeScript hands back the array it was given).
 */
import * as w from './wasm';

export class ConnectedPoints {
  private readonly inner: w.ConnectedPoints;

  constructor(connectivity: number) {
    this.inner = new w.ConnectedPoints(connectivity);
  }

  protected get _connectivity(): number {
    return this.inner.connectivity;
  }

  addConnection(plist: number[]): void {
    this.inner.addConnection(Float64Array.from(plist));
  }

  getConnectionAt(index: number): number[] | undefined {
    const c = this.inner.getConnectionAt(index);
    return c ? Array.from(c) : undefined;
  }

  connectionCount(): number {
    return this.inner.connectionCount();
  }

  protected distanceAt(index: number): number | undefined {
    return this.inner.getDistance(index);
  }
}

export class DistanceMeasurement extends ConnectedPoints {
  constructor() {
    super(2);
  }

  getDistance(index: number): number | undefined {
    return this.distanceAt(index);
  }
}

export class AngleMeasurement extends ConnectedPoints {
  constructor() {
    super(3);
  }
}

export class AreaMeasurement extends ConnectedPoints {
  constructor() {
    super(-1);
  }
}
