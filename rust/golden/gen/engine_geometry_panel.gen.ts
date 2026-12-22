import { test } from 'vitest';
import { runGeometry, geometrySummary, getGeometryState, setGeometryState } from '../../../engine/geometryPanel';
import { Dataset } from '../../../core/dataset';
import { Golden, rng } from './_golden';
import { build, randomSpec, STANDARD, type FigureSpec } from './engine_curve_fit_panel.gen';

test('golden: engine/geometry_panel', () => {
  const g = new Golden('engine_geometry_panel');
  const r = rng(2409);
  const base = { calib: STANDARD, logX: false, logY: false, slots: [], ntuples: 0, tuples: [], meta: {} };
  // the unit tests' figures: a 3-4-5 segment, a right triangle, one point, a box plot's five values
  const specs: FigureSpec[] = [
    { ...base, pixels: [[100, 250], [190, 190]] },
    { ...base, pixels: [[100, 250], [250, 250], [250, 175]] },
    { ...base, pixels: [[100, 250]] },
    { ...base, pixels: [] },
    { ...base, pixels: [[100, 250], [100, 250], [100, 250]] },
    { ...base, pixels: [[300, 500], [300, 460], [300, 420], [300, 380], [300, 340]], slots: ['Min', 'Q1', 'Median', 'Q3', 'Max'], ntuples: 1, tuples: [[0, 0, 0], [0, 1, 1], [0, 2, 2], [0, 3, 3], [0, 4, 4]] },
    // two slots that are not an error tail: the type's own, refused
    { ...base, pixels: [[100, 250], [130, 205], [130, 190], [160, 175]], slots: ['Value', 'SD upper'], ntuples: 2, tuples: [[0, 0, 0], [1, 0, 1], [1, 1, 2]] },
    // an XY scatter that acquired error extents is still a traced curve
    { ...base, pixels: [[100, 250], [130, 205], [160, 175]], slots: ['Value', 'SD upper', 'SD lower', 'SD left', 'SD right'], ntuples: 2, tuples: [[0, 0, 0], [1, 0, 1], [1, 1, 2]] },
  ];
  for (let i = 0; i < 300; i++) specs.push(randomSpec(r, 0.1));
  for (const spec of specs) {
    for (const closed of [false, true]) {
      g.add('runGeometry', [spec, closed], () => {
        const { ds, axes } = build(spec);
        return runGeometry(ds, axes, closed);
      });
      const { ds, axes } = build(spec);
      const res = runGeometry(ds, axes, closed);
      if ('geometry' in res) g.add('geometrySummary', [spec, closed], () => geometrySummary(res.geometry));
    }
  }

  // the persisted request: set over other outputs, read back, cleared
  const priors: Record<string, unknown>[] = [
    {}, { curveFit: { fn: 'a*x+b' }, errorRelation: 'symmetric' }, { geometry: { closed: true }, z: 1 }, { a: 1, geometry: null, b: 2 },
  ];
  for (const prior of priors) {
    for (const state of [{ closed: true }, { closed: false }, null]) {
      g.add('setGeometryState', [prior, state], () => {
        const ds = new Dataset();
        ds.setMetadata(prior);
        setGeometryState(ds, state);
        const got = getGeometryState(ds);
        return { stored: JSON.stringify(ds.getMetadata()), present: got !== null, closed: !!(got?.closed ?? false) };
      });
    }
  }
  // whatever a project file carries under "geometry"
  for (const stored of [null, { closed: true }, { closed: false }, {}, true, 0, 'x', [], { closed: 1 }, { closed: 0 }, { closed: 'yes' }, { closed: '' }, { closed: null }, { closed: {} }]) {
    g.add('getGeometryState', [stored], () => {
      const ds = new Dataset();
      ds.setMetadata({ geometry: stored });
      const got = getGeometryState(ds);
      return { present: got !== null, closed: !!(got?.closed ?? false) };
    });
  }
  g.add('getGeometryState', ['__absent__'], () => {
    const got = getGeometryState(new Dataset());
    return { present: got !== null, closed: !!(got?.closed ?? false) };
  });
  g.write();
});
