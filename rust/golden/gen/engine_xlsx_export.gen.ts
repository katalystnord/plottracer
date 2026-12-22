import { test, vi } from 'vitest';
import { unzipSync, strFromU8 } from 'fflate';
import { sectionsToXlsx } from '../../../engine/xlsxExport';
import type { Cell, TableSection } from '../../../engine/tableFormats';
import { Golden, encode, rng } from './_golden';
// eslint-disable-next-line @typescript-eslint/no-require-imports
const theme1: string = require('exceljs/lib/xlsx/xml/theme1.js');

/** The archive as a reader sees it: entries in order with method, flags and the DOS time/date words (walking the
 * local headers), then each entry's uncompressed text. Compressed bytes are not compared: JSZip's deflate and
 * miniz_oxide's legitimately differ. */
function describe(bytes: Uint8Array) {
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const entries: { name: string; method: number; flags: number; time: number; date: number }[] = [];
  let o = 0;
  while (o + 30 <= bytes.length && dv.getUint32(o, true) === 0x04034b50) {
    const csize = dv.getUint32(o + 18, true);
    const nl = dv.getUint16(o + 26, true);
    const el = dv.getUint16(o + 28, true);
    entries.push({
      name: strFromU8(bytes.subarray(o + 30, o + 30 + nl)),
      method: dv.getUint16(o + 8, true),
      flags: dv.getUint16(o + 6, true),
      time: dv.getUint16(o + 10, true),
      date: dv.getUint16(o + 12, true),
    });
    o += 30 + nl + el + csize;
  }
  const files = unzipSync(bytes);
  // exceljs's theme is 8 KB of constant XML: compared in full once (the `theme1` case), then by reference
  const texts = Object.entries(files).map(([k, f]) => (k === 'xl/theme/theme1.xml' && strFromU8(f) === theme1 ? '=THEME' : strFromU8(f)));
  return { entries, names: Object.keys(files), texts };
}

const tag = (c: Cell) => (typeof c === 'number' ? { n: c } : { s: c });
const tagSection = (s: TableSection) => ({
  ...(s.title === undefined ? {} : { title: s.title }),
  header: s.header.map(tag),
  rows: s.rows.map((row) => row.map(tag)),
});

const PIECES = [
  'a', 'Fit', 'x', 'Data', 'Sheet 2', ' ', '  ', '&', '<', '>', '"', "'", '/', '\\', ':', '*', '?', '[', ']', '\t', '\n', '\r',
  '\u0000', '\u0001', '\u000b', '\u001f', '\u007f', '\u0085', '\u00a0', '\u2028', '\ufeff', 'é', 'Å', 'İ', 'Σ', '😀', 'µm', 'History',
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
  if (k < 0.17) return -0;
  if (k < 0.22) return 1e21 * (1 + r());
  if (k < 0.27) return 1e-7 * r();
  if (k < 0.4) return Math.round((r() - 0.5) * 1000);
  return (r() - 0.5) * 10 ** Math.floor(r() * 12 - 4);
}
function cellOf(r: () => number): Cell {
  const k = r();
  if (k < 0.15) return '';
  if (k < 0.55) return number(r);
  if (k < 0.62) return ['a', 'x', 'Fit', 'NaN'][Math.floor(r() * 4)]!; // repeats exercise the shared-string table
  return text(r, 4);
}
function titleOf(r: () => number): string | undefined {
  const k = r();
  if (k < 0.3) return undefined;
  if (k < 0.35) return '';
  if (k < 0.5) return ['Fit', 'fit', 'Data', 'Sheet 2', 'Measurements', 'history', 'Sheet'][Math.floor(r() * 7)];
  if (k < 0.52) return 'History';
  if (k < 0.54) return r() < 0.5 ? "'quoted" : "end'";
  if (k < 0.66) {
    const pad = 'T'.repeat(25 + Math.floor(r() * 10));
    return r() < 0.5 ? pad + '😀😀😀' : pad + text(r, 4);
  }
  return text(r, 6);
}
function sectionsOf(r: () => number): TableSection[] {
  const n = Math.floor(r() * 5);
  const out: TableSection[] = [];
  for (let i = 0; i < n; i++) {
    const width = Math.floor(r() * 5);
    const header = Array.from({ length: width }, () => cellOf(r));
    const rows = Array.from({ length: Math.floor(r() * 5) }, () => Array.from({ length: Math.floor(r() * (width + 2)) }, () => cellOf(r)));
    const title = titleOf(r);
    out.push(title === undefined ? { header, rows } : { title, header, rows });
  }
  return out;
}

test('golden: engine/xlsx_export', async () => {
  const g = new Golden('engine_xlsx_export');
  const r = rng(2504);
  const NOW = Date.UTC(2026, 11, 22, 1, 2, 59, 500);
  const fixed: TableSection[][] = [
    [{ header: ['x', 'y'], rows: [[1, 2.5], ['', 'a&b'], [NaN, Infinity]] }, { title: 'Fit', header: ['q'], rows: [] }],
    [],
    [{ header: [], rows: [[], [1]] }, { header: ['', ''], rows: [['', ''], ['', 3, '']] }],
    [{ header: [], rows: [[]] }],
    [{ header: [], rows: [] }, { header: [], rows: [[2]] }],
    [{ title: 'History', header: ['a'], rows: [] }],
    [{ title: "'abc", header: ['a'], rows: [] }],
    [{ title: 'x'.repeat(40), header: ['a'], rows: [] }, { title: 'X'.repeat(35), header: ['a'], rows: [] }, { title: ' a:b ', header: ['a'], rows: [] }, { title: 'A B', header: ['a'], rows: [] }, { header: ['a'], rows: [] }, { title: '', header: ['a'], rows: [] }],
    [{ title: 'Fit', header: ['a'], rows: [] }, { title: 'fit', header: ['a'], rows: [] }, { title: 'FIT', header: ['a'], rows: [] }],
    [{ header: ['a', 'a', ' x', 'x\n', 'y\u00a0', '\u0001&<>"\'\u007f\t', 1e21, -0, 1e-7, 123456789012345680000, '\u0001'], rows: [] }],
    [{ title: 'Sheet 2', header: ['a'], rows: [] }, { header: ['b'], rows: [] }],
    [{ header: Array.from({ length: 30 }, (_, i) => `c${i}`), rows: [Array.from({ length: 30 }, (_, i) => i)] }],
  ];
  const docs = [...fixed];
  for (let i = 0; i < 220; i++) docs.push(sectionsOf(r));
  g.cases.push({ fn: 'theme1', input: [], output: theme1 });
  vi.useFakeTimers({ toFake: ['Date'] });
  try {
    vi.setSystemTime(NOW);
    for (const doc of docs) {
      let output: unknown;
      try {
        output = describe(await sectionsToXlsx(doc));
      } catch (e) {
        output = { __throws__: (e as Error).message };
      }
      g.cases.push({ fn: 'sectionsToXlsx', input: encode([doc.map(tagSection), NOW]), output: encode(output) });
    }
    // the clock: JSZip's UTC DOS fields and the core properties' dates
    for (const ms of [Date.UTC(2024, 6, 1, 23, 59, 58), Date.UTC(1980, 0, 1, 12), Date.UTC(2099, 11, 31, 12, 0, 1), Date.UTC(2031, 1, 28, 7, 7, 7, 999)]) {
      vi.setSystemTime(ms);
      const doc: TableSection[] = [{ header: ['a'], rows: [] }];
      g.cases.push({ fn: 'sectionsToXlsx', input: encode([doc.map(tagSection), ms]), output: encode(describe(await sectionsToXlsx(doc))) });
    }
  } finally {
    vi.useRealTimers();
  }
  g.write();
});
