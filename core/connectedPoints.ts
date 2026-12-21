// Measurement containers: an ordered list of connections, each a flat list of
// pixel coordinates (x1, y1, x2, y2, ...) for one drawn measurement. Used as
// the in-memory form of a project's saved measurements; the derived values
// live in core/measurementValues.ts.
// Written from docs/cleanroom/spec/core/connectedPoints.md (clean-room rewrite, 2026-12-21)

export class ConnectedPoints {
  protected _connections: number[][] = [];
  /** Points per connection: 2 distance, 3 angle, -1 when it varies (area). */
  protected _connectivity: number;

  constructor(connectivity: number) {
    this._connectivity = connectivity;
  }

  /** Stores the array itself, not a copy, and checks nothing. */
  addConnection(plist: number[]): void {
    this._connections.push(plist);
  }

  getConnectionAt(index: number): number[] | undefined {
    return Number.isInteger(index) && index >= 0 ? this._connections[index] : undefined;
  }

  connectionCount(): number {
    return this._connections.length;
  }
}

/** Two points per connection: [x1, y1, x2, y2]. */
export class DistanceMeasurement extends ConnectedPoints {
  constructor() {
    super(2);
  }

  /** Pixel length of a connection; trailing extra numbers are ignored. */
  getDistance(index: number): number | undefined {
    if (this._connectivity !== 2) return undefined;
    const c = this.getConnectionAt(index);
    if (!c) return undefined;
    const dx = c[0]! - c[2]!;
    const dy = c[1]! - c[3]!;
    return Math.sqrt(dx * dx + dy * dy);
  }
}

/** Three points per connection: arm point, vertex, arm point. */
export class AngleMeasurement extends ConnectedPoints {
  constructor() {
    super(3);
  }
}

/** A polygon per connection, any number of vertices, flattened. */
export class AreaMeasurement extends ConnectedPoints {
  constructor() {
    super(-1);
  }
}
