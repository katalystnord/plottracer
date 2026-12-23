import { test } from 'vitest';
import { renderTable, TABLE_FORMAT_EXTENSION, type TableSection, type TableFormat, type Cell } from '../../../engine/tableFormats';
import { Golden, rng } from './_golden';

test('golden: engine/tableFormats', () => {
  const g = new Golden('engine_table_formats');
  const formats: TableFormat[] = ['csv', 'tsv', 'latex', 'matlab', 'python', 'r'];
  for (const f of formats) g.add('TABLE_FORMAT_EXTENSION', f, () => TABLE_FORMAT_EXTENSION[f]);

  const run = (sections: TableSection[]) => {
    for (const format of formats) {
      for (const decimalComma of [false, true]) {
        g.add('renderTable', { sections, format, decimalComma }, () => renderTable(sections, format, { decimalComma }));
      }
    }
  };
  // The unit tests' tables.
  const fixed: TableSection[][] = [
    [{ header: ['x', 'y'], rows: [[1, 2], [3.5, -4]] }],
    [{ header: ['category', 'value'], rows: [['Control', 12], ['5 mM', 62]] }],
    [{ header: ['x', 'y'], rows: [[1, 2]] }, { title: 'Measurements', header: ['tool', 'value'], rows: [['slope', 3]] }],
    [{ header: ['Strain (%)', 'a_1'], rows: [[1, 2]] }],
    [{ header: ['x', 'y'], rows: [[1, '']] }],
    [{ header: ['c', 'v'], rows: [['Control', '']] }],
    [{ title: 'Curve fit', header: ['series'], rows: [['A']] }],
    [{ header: ['c', 'v'], rows: [['Control', ''], ['5 mM', 62]] }],
    [{ header: ['x'], rows: [[Infinity], [-Infinity], [NaN]] }],
    [{ header: ['a\\b'], rows: [[1]] }],
    [{ header: ['x', 'y'], rows: [['line1\nline2', 5]] }],
    [{ header: ['c', 'v'], rows: [['a\\b\nc', 1]] }],
    [{ title: 'first\nsecond', header: ['A\nB', 'y'], rows: [[1, 2]] }],
    [{ header: ['name', 'v'], rows: [['a;b', 1.25]] }],
    [{ header: ['name', 'v'], rows: [['v1.2', 3]] }],
    [{ title: "=cmd|'/C calc'!A0", header: ['=1+1', '+x', '-y', '@z', '\tt', '\rr'], rows: [['=bad', -5, '-6', 1e21, 1e-7, 0.1]] }],
    [{ header: ['if', 'TRUE', '.x', '.1x', '_a', 'a b', '`tick`', '', 3, 'NA_real_', 'ok.name_2', '\u00e9'], rows: [[1, 2], []] }],
    [{ header: [], rows: [] }],
    [],
    [{ title: '', header: ['a'], rows: [] }, { title: '2nd', header: ['b'], rows: [[1]] }, { title: '  Spaced  Out!! ', header: ['c'], rows: [['x']] }],
    [{ title: '\u00c9t\u00e9 data', header: ['k'], rows: [[-0], [5e-324], [1.7976931348623157e308], [123456789012345680000]] }],
    [{ title: 'Ab\u0130c', header: ['q"uote', "s'ingle"], rows: [['say "hi"', "it's"], ['back\\slash', 'r\r\nn']] }],
  ];
  // names that are one variable, and names a language keeps for itself
  const titled = (...titles: string[]): TableSection[] => titles.map((title, i) => ({ title, header: ['x'], rows: [[i]] }));
  fixed.push(titled('Dose +', 'Dose -', 'dose'), titled('Dose', 'Dose 2', 'Dose', 'Dose'), titled('', '', 'data', 'data2', '1st'));
  for (const word of ['For', 'IF', 'lambda', 'Function', 'class', 'end', 'next', 'NaN', 'pi', 'spmd', 'None', 'in']) fixed.push(titled(word, word, `${word} data`));
  for (const s of fixed) run(s);

  const r = rng(7);
  const texts = ['', 'a', 'Control', 'x,y', 'q"q', "it's", 'a\nb', 'r\rs', '\\', '%', '$', '#', '_', '{', '}', '~', '^', '&',
    '=SUM(A1)', '+1', '-2', '@x', '\tx', 'v1.2', ';', '\t', 'NA', 'TRUE', 'if', '.5', '`', 'caf\u00e9', '  sp  ', 'a\r\n\r\nb'];
  const nums = [0, -0, 1, -1, 0.5, 1.25, -3.75, 1e21, 1e-7, 123.456, NaN, Infinity, -Infinity, 5e-324, 2 ** 53, 1 / 3];
  const cell = (): Cell => (r() < 0.5 ? texts[Math.floor(r() * texts.length)]! : nums[Math.floor(r() * nums.length)]!);
  const titles = [undefined, '', 'Data', 'Curve fit', 'Measurements: A', '1st', '_x_', 'a\nb', '=x', '\u00c9', 'Fit (A) #2', 'fit a 2', 'data', 'for'];
  for (let k = 0; k < 120; k++) {
    const sections: TableSection[] = [];
    const ns = 1 + Math.floor(r() * 3);
    for (let s = 0; s < ns; s++) {
      const cols = Math.floor(r() * 4);
      const header = Array.from({ length: cols }, cell);
      const allNum = r() < 0.4;
      const rows = Array.from({ length: Math.floor(r() * 4) }, () =>
        Array.from({ length: r() < 0.2 ? Math.floor(r() * (cols + 2)) : cols }, () =>
          allNum ? (r() < 0.15 ? '' : nums[Math.floor(r() * nums.length)]!) : cell()
        )
      );
      const title = titles[Math.floor(r() * titles.length)];
      sections.push(title === undefined ? { header, rows } : { title, header, rows });
    }
    run(sections);
  }
  g.write();
});
