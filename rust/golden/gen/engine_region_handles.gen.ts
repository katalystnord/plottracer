import { test } from 'vitest';
import { dataAreaCornerFromId, dataAreaCornerMarkers, regionCornerFromId, regionCornerMarkers } from '../../../engine/regionHandles';
import type { NotDataRegion } from '../../../core/plotData';
import { Golden, rng } from './_golden';

/** The legend's, the masks' and the data area's corner grips for seeded rectangles, and every id shape. */
test('golden: engine/region_handles', () => {
  const g = new Golden('engine_region_handles');
  const r = rng(5301);
  const int = (n: number) => Math.floor(r() * n);
  const rect = () => ({ x: r() * 500 - 20, y: r() * 500, width: r() < 0.1 ? 0 : r() * 300 - 30, height: r() * 200 });
  for (let k = 0; k < 60; k++) {
    const regions = Array.from({ length: int(4) }, () => ({ ...rect(), kind: r() < 0.5 ? 'legend' : 'mask' }) as unknown as NotDataRegion);
    const colours = { mask: '#ff0000', legend: '#00aa00' };
    g.add('regionCornerMarkers', { regions: regions.map((x) => ({ ...x, legend: (x as { kind?: string }).kind === 'legend' })), colours }, () => regionCornerMarkers(regions, colours));
    const area = rect();
    const ct = r() < 0.5;
    g.add('dataAreaCornerMarkers', { area, color: '#123', clickThrough: ct }, () => dataAreaCornerMarkers(area, '#123', ct));
  }
  const area = { x: 1, y: 2, width: 3, height: 4 };
  g.add('dataAreaCornerMarkers', { area, color: '#abc', clickThrough: false }, () => dataAreaCornerMarkers(area, '#abc'));
  for (const id of ['region:0:tl', 'region:12:br', 'region:3:bl', 'region:4:tr', 'region::tl', 'region:1:xx', 'region:1:2:tl', 'region:007:tl', 'region:99999999999999999999:tr', 'region:-1:tl', 'xregion:1:tl', 'data-area:tl', '']) {
    g.add('regionCornerFromId', { id }, () => regionCornerFromId(id));
  }
  for (const id of ['data-area:tl', 'data-area:tr', 'data-area:br', 'data-area:bl', 'data-area:', 'data-area:tlx', 'region:0:tl', 'data-area:TL']) {
    g.add('dataAreaCornerFromId', { id }, () => dataAreaCornerFromId(id));
  }
  g.write();
});
