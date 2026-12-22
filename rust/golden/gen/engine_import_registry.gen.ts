import { test, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import { gzipSync, strToU8 } from 'fflate';
import { IMPORT_FORMATS, identifyProject, unsupportedFileMessage, importDialogExtensions } from '../../../engine/importRegistry';
import { Golden, rng } from './_golden';

/**
 * engine/importRegistry.ts. The inputs are the byte inputs of the other importers' golden files (Engauge
 * documents, StarryDigitizer archives, WebPlotDigitizer tars, our own archives), plus plain JSON, whitespace,
 * gzip that is not a tar, and noise: each is identified, and a foreign project is listed and every figure (and a
 * missing index) opened through the registry, recording the graph type, the axes (type, name, two probes) and the
 * datasets, image and notes it brought. Run with TZ=UTC.
 */
const NOW = Date.UTC(2024, 2, 5, 12);
const PROBES: [number, number][] = [[120, 480], [300, 250]];

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Raw = any;

const b64 = (b: Uint8Array) => Buffer.from(b).toString('base64');
const unb64 = (s: string) => new Uint8Array(Buffer.from(s, 'base64'));
const safely = (f: () => unknown): unknown => {
  try {
    return f();
  } catch (e) {
    return { threw: (e as Error).message };
  }
};

function opened(res: Raw): unknown {
  if ('error' in res) return res;
  return {
    configId: res.configId,
    axes: { name: res.axes.name, type: res.axes.constructor.name, probes: PROBES.map(([x, y]) => res.axes.pixelToData(x, y)) },
    datasets: res.datasets.map((d: Raw) => [d.name, d.getCount()]),
    imageDataURL: res.imageDataURL,
    notes: res.notes,
  };
}

test('golden: engine/import_registry', () => {
  if (process.env.TZ !== 'UTC') throw new Error('run with TZ=UTC');
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  try {
    const g = new Golden('engine_import_registry');
    const r = rng(2508);
    const inputsOf = (name: string, fn: string, key: (i: Raw) => string, every: number) => {
      const data = JSON.parse(readFileSync(`rust/golden/data/${name}.json`, 'utf8'));
      const seen = new Set<string>();
      const out: string[] = [];
      for (const c of data.cases) {
        if (c.fn !== fn) continue;
        const k = key(c.input);
        if (seen.has(k)) continue;
        seen.add(k);
        out.push(k);
      }
      return out.filter((_, i) => i % every === 0);
    };
    const inputs: string[] = [
      ...inputsOf('engine_dig_import', 'countEngaugeFigures', (i) => i.dig, 6),
      ...inputsOf('engine_starry_import', 'listStarryFigures', (i) => i.archive, 2),
      ...inputsOf('engine_wpd_import', 'listWpdProject', (i) => i[0], 1),
      ...inputsOf('engine_project_container', 'readArchive', (i) => i[0], 1),
    ];
    const extra: Uint8Array[] = [
      new Uint8Array(0), strToU8('{"plotTracerProject":1}'), strToU8(' \n\t\r{'), strToU8('['), strToU8(' '.repeat(70) + '{'), strToU8(' '.repeat(63) + '{'),
      gzipSync(strToU8('not a tar at all '.repeat(50))), Uint8Array.from({ length: 300 }, () => Math.floor(r() * 256)), strToU8('<?xml version="1.0"?><svg/>'),
    ];
    for (const e of extra) inputs.push(b64(e));

    for (const s of inputs) {
      const bytes = unb64(s);
      g.add('identify', [s, NOW], () => {
        const format = identifyProject(bytes);
        if (!format) return { id: null };
        if (!format.list) return { id: format.id };
        const listed = safely(() => format.list!(bytes)) as Raw;
        if ('error' in listed || 'threw' in listed) return { id: format.id, listed };
        const indexes = [...listed.figures.map((f: Raw) => f.index), 99];
        return {
          id: format.id,
          listed: {
            figures: listed.figures.map((f: Raw) => ({ index: f.index, name: f.name, configId: f.configId, unsupportedReason: f.unsupportedReason, datasetNames: f.datasetNames })),
            opened: indexes.map((i) => safely(() => opened(listed.open(i)))),
          },
        };
      });
    }
    g.add('table', [], () => ({
      formats: IMPORT_FORMATS.map((f) => [f.id, f.displayName, f.extensions, f.list !== null]),
      message: unsupportedFileMessage(),
      extensions: importDialogExtensions(),
    }));
    g.write();
  } finally {
    vi.useRealTimers();
  }
});
