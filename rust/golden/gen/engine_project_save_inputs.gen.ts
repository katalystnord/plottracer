import { test } from 'vitest';
import { figureSaveInput, figuresForOpenedProject, sharedProjectSource, sourceDescriptor } from '../../../engine/projectSaveInputs';
import { Golden, rng } from './_golden';

test('golden: engine/project_save_inputs', () => {
  const g = new Golden('engine_project_save_inputs');
  const r = rng(404);
  const pick = <T,>(xs: T[]): T => xs[Math.floor(r() * xs.length)]!;
  for (let i = 0; i < 100; i++) {
    const record = { session: { s: 'rec', n: i }, imageDataURL: 'data:rec', imageFileName: pick(['rec.png', undefined]), measurements: [1], measureScale: null, provenance: { p: 'rec' } };
    const live = { session: { s: 'live', n: i }, imageDataURL: pick(['data:live', undefined, '']), imageFileName: pick(['live.png', undefined, '']), measurements: [2, 3], measureScale: { unitPerPx: 2, unit: 'mm' }, provenance: { p: 'live' } };
    const active = r() < 0.6;
    g.add('figureSaveInput', [{ name: 'Fig', active, record, live }], () => figureSaveInput({ name: 'Fig', active, record, live }));
  }
  for (let i = 0; i < 80; i++) {
    const figs = Array.from({ length: Math.floor(r() * 4) }, () => ({ sourcePdf: pick([null, undefined, 'a.pdf', 'b.pdf']) }));
    const live = pick([null, undefined, 'live.pdf']);
    g.add('sharedProjectSource', [figs.map((f) => f.sourcePdf ?? null), live ?? null], () => sharedProjectSource(figs, live));
  }
  const tiff = [0x49, 0x49, 0x2a, 0x00, 1, 2], pdf = [0x25, 0x50, 0x44, 0x46], junk = [1, 2, 3];
  const sniff = (b: Uint8Array) => (b[0] === 0x49 && b[1] === 0x49 ? 'tiff' : b[0] === 0x25 ? 'pdf' : null);
  for (const src of [null, undefined, { name: 'x.tif', bytes: tiff }, { bytes: pdf }, { name: 'y', bytes: junk }, { name: 'z.pdf', bytes: [] as number[] }]) {
    const s = src ? { ...src, bytes: new Uint8Array(src.bytes) } : src;
    g.add('sourceDescriptor', [src ?? null], () => sourceDescriptor(s, sniff));
  }
  for (const n of [0, 1, 2, 3, 5]) for (const a of [-1, 0, 1, 2, 4, 7]) {
    const recs = Array.from({ length: n }, (_, k) => ({ figure: k }));
    g.add('figuresForOpenedProject', [recs, a], () => figuresForOpenedProject(recs, a));
  }
  g.write();
});
