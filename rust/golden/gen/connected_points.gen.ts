import { test } from 'vitest';
import { AngleMeasurement, AreaMeasurement, DistanceMeasurement } from '../../../core/connectedPoints';
import { Golden, rng } from './_golden';

/** A case builds one container of `kind`, adds `connections`, then records every query in `queries`. */
test('golden: model/connected_points', () => {
  const g = new Golden('connected_points');
  const r = rng(3);
  const val = () => (r() < 0.06 ? [NaN, Infinity, -Infinity, -0][Math.floor(r() * 4)]! : (r() - 0.3) * 10 ** Math.floor(r() * 6 - 1));
  for (let s = 0; s < 150; s++) {
    const kind = ['distance', 'angle', 'area'][Math.floor(r() * 3)]!;
    const connections = Array.from({ length: Math.floor(r() * 5) }, () => Array.from({ length: Math.floor(r() * 9) }, val));
    const queries = Array.from({ length: 6 }, () => Math.floor(r() * (connections.length + 3)) - 1);
    g.add('container', { kind, connections, queries }, () => {
      const c = kind === 'distance' ? new DistanceMeasurement() : kind === 'angle' ? new AngleMeasurement() : new AreaMeasurement();
      for (const p of connections) c.addConnection(p);
      return {
        count: c.connectionCount(),
        at: queries.map((i) => c.getConnectionAt(i)),
        distance: queries.map((i) => (c instanceof DistanceMeasurement ? c.getDistance(i) : null)),
      };
    });
  }
  g.write();
});
