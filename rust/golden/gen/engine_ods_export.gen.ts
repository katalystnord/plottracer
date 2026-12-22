import { test, vi } from 'vitest';
import { unzipSync, strFromU8 } from 'fflate';
import { sectionsToOds } from '../../../engine/odsExport';
import type { Cell, TableSection } from '../../../engine/tableFormats';
import { Golden, rng } from './_golden';

/** The archive as a reader sees it: entries in order with their compression method (walking the local headers),
 * each entry's uncompressed text, and the fixed-offset bytes a sniffer reads. Compressed bytes are not compared:
 * fflate's and miniz_oxide's deflate streams legitimately differ. */
function describe(bytes: Uint8Array) {
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const entries: { name: string; method: number }[] = [];
  let o = 0;
  while (o + 30 <= bytes.length && dv.getUint32(o, true) === 0x04034b50) {
    const method = dv.getUint16(o + 8, true);
    const csize = dv.getUint32(o + 18, true);
    const nl = dv.getUint16(o + 26, true);
    const el = dv.getUint16(o + 28, true);
    entries.push({ name: strFromU8(bytes.subarray(o + 30, o + 30 + nl)), method });
    o += 30 + nl + el + csize;
  }
  const files = unzipSync(bytes);
  return {
    entries,
    names: Object.keys(files),
    texts: Object.values(files).map((f) => strFromU8(f)),
    sniff: strFromU8(bytes.subarray(30, 38 + 47), true),
  };
}

/** Cells tagged by kind, since "NaN" the text and NaN the number encode alike. */
const tag = (c: Cell) => (typeof c === 'number' ? { n: c } : { s: c });
const tagSection = (s: TableSection) => ({
  ...(s.title === undefined ? {} : { title: s.title }),
  header: s.header.map(tag),
  rows: s.rows.map((row) => row.map(tag)),
});

const PIECES = [
  'a', 'Fit', 'fit', 'FIT', 'x', 'Data', 'Sheet 2', ' ', '  ', '&', '<', '>', '"', "'", '/', '\\', ':', '*', '?', '[', ']',
  '\t', '\n', '\r', '\u0000', '\u0001', '\u0008', '\u000b', '\u000c', '\u001f', '\u007f', '\u0085', '\u009f', '\u00a0',
  '\u2028', '\ufeff', '\ufffe', '\uffff', 'é', 'Å', 'ß', 'İ', 'Σ', 'ΟΣ', '😀', '𝔸', '&amp;', ']]>', 'µm',
];

function text(r: () => number, max: number): string {
  const n = Math.floor(r() * max);
  let s = '';
  for (let i = 0; i < n; i++) s += PIECES[Math.floor(r() * PIECES.length)];
  return s;
}

function number(r: () => number): number {
  const k = r();
  if (k < 0.05) return NaN;
  if (k < 0.08) return Infinity;
  if (k < 0.1) return -Infinity;
  if (k < 0.15) return 0;
  if (k < 0.2) return 1e21 * (1 + r());
  if (k < 0.25) return 1e-7 * r();
  if (k < 0.4) return Math.round((r() - 0.5) * 1000);
  return (r() - 0.5) * 10 ** Math.floor(r() * 12 - 4);
}

function cellOf(r: () => number): Cell {
  const k = r();
  if (k < 0.15) return '';
  if (k < 0.55) return number(r);
  if (k < 0.6) return ['NaN', 'Infinity', '0', '1e21'][Math.floor(r() * 4)]!;
  return text(r, 5);
}

function titleOf(r: () => number): string | undefined {
  const k = r();
  if (k < 0.25) return undefined;
  if (k < 0.3) return '';
  if (k < 0.45) return ['Fit', 'fit', 'Data', 'Sheet 2', 'Measurements'][Math.floor(r() * 5)];
  if (k < 0.6) {
    // near the 100-unit cap, with a surrogate pair straddling it sometimes
    const pad = 'T'.repeat(90 + Math.floor(r() * 15));
    return r() < 0.5 ? pad + '😀😀😀' : pad + text(r, 6);
  }
  return text(r, 8);
}

function sectionsOf(r: () => number): TableSection[] {
  const n = Math.floor(r() * 6);
  const out: TableSection[] = [];
  for (let i = 0; i < n; i++) {
    const width = Math.floor(r() * 5);
    const header = Array.from({ length: width }, () => cellOf(r));
    const rows = Array.from({ length: Math.floor(r() * 6) }, () => Array.from({ length: Math.floor(r() * (width + 2)) }, () => cellOf(r)));
    const title = titleOf(r);
    out.push(title === undefined ? { header, rows } : { title, header, rows });
  }
  return out;
}

test('golden: engine/ods_export', () => {
  const g = new Golden('engine_ods_export');
  const r = rng(2410);
  const long = 'T'.repeat(99);
  // the unit tests' documents
  const fixed: TableSection[][] = [
    [{ header: ['x', 'y'], rows: [[1, 2.5], [3, ''], ['n/a', 4]] }, { title: 'Measurements', header: ['what', 'value'], rows: [['slope', 0.42]] }],
    [{ header: ['a & b', '<x>'], rows: [['"q"', 1]] }],
    [{ title: 'Fit', header: ['a'], rows: [] }, { title: 'Fit', header: ['a'], rows: [] }, { title: 'Fit', header: ['a'], rows: [] }],
    [{ title: long, header: ['a'], rows: [] }, { title: long, header: ['a'], rows: [] }, { title: long, header: ['a'], rows: [] }],
    [{ title: 'Run 1/2', header: ['a'], rows: [] }, { title: 'Run 2:', header: ['a'], rows: [] }, { title: '[*?]', header: ['a'], rows: [] }],
    [{ title: 'T'.repeat(120), header: ['a'], rows: [] }],
    [{ header: ['a'], rows: [] }, { header: ['a'], rows: [] }, { header: ['a'], rows: [] }],
    [{ title: 'Se\u0001ries', header: ['x', '\u0000\u0008\u000b\u000c\u001f\u007f\u0085'], rows: [['a\tb\nc\rd', 1, NaN, Infinity, -Infinity, -0]] }],
    [{ title: 'Fit\u0001', header: ['a'], rows: [] }, { title: 'Fit', header: ['a'], rows: [] }, { title: 'fIT', header: ['a'], rows: [] }],
    [{ title: 'Data', header: [], rows: [] }, { header: [], rows: [[]] }, { title: 'Sheet 2', header: [], rows: [] }],
    [],
  ];
  const docs = [...fixed];
  for (let i = 0; i < 300; i++) docs.push(sectionsOf(r));
  for (const doc of docs) g.add('sectionsToOds', [doc.map(tagSection)], () => describe(sectionsToOds(doc)));

  // the entries' DOS time comes from the local clock: pin it, and record the zone's offset at that instant
  vi.useFakeTimers({ toFake: ['Date'] });
  try {
    for (const ms of [Date.UTC(2026, 11, 22, 1, 2, 59, 500), Date.UTC(2024, 6, 1, 23, 59, 58), Date.UTC(1980, 0, 1, 12), Date.UTC(1979, 11, 31, 0), Date.UTC(2099, 11, 31, 12), Date.UTC(2100, 0, 2)]) {
      vi.setSystemTime(ms);
      const offsetMs = -new Date(ms).getTimezoneOffset() * 60000;
      g.add('dosTime', [ms, offsetMs], () => {
        const bytes = sectionsToOds([{ header: ['a'], rows: [] }]);
        return new DataView(bytes.buffer, bytes.byteOffset).getUint32(10, true);
      });
    }
  } finally {
    vi.useRealTimers();
  }
  g.write();
});
