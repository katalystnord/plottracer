import { test } from 'vitest';
import { exportBaseName, EXPORT_FILTER_NAMES } from '../../../engine/exportNaming';
import { Golden, rng } from './_golden';

test('golden: engine/exportNaming', () => {
  const g = new Golden('engine_export_naming');
  for (const [k, v] of Object.entries(EXPORT_FILTER_NAMES)) g.add('EXPORT_FILTER_NAMES', k, () => v);
  // The unit tests' names, then paths with every awkward part.
  const names: (string | null | undefined)[] = [
    'figure.png', 'scan-03.tiff', '/home/david/papers/fig2.png', 'C:\\Users\\david\\fig2.png', '/tmp/a.b/c/fig2.png',
    'data.tar.gz', 'fig.final.v2.png', 'figure', null, '', undefined, '.gitignore', '   .png', '.', '..', '...',
    'a.', 'a..', '/', '\\', 'dir/', 'dir\\', '  figure .png', ' x ', 'a\nb/c.png', 'a/b\nc/d.png', 'a/b\rc.png',
    'x\u2028/y.png', 'a.b\nc', 'name.\npng', '\u00a0fig\u00a0.png', '\ufefffig.png', 'fig.\u00e9t\u00e9', 'r\u00e9sum\u00e9.pdf',
    'folder.with.dots/', 'C:/mixed\\path/fig.jpeg', '//server/share/f.tif', 'f.png\n', '\n.png',
  ];
  const sources: (string | null | undefined)[] = [undefined, null, '', 'paper.pdf', '/x/y/scan.tiff', '.hidden', '  '];
  for (const n of names) {
    for (const s of sources) {
      g.add('exportBaseName', { image: n, source: s }, () => exportBaseName(n, s));
    }
  }
  const r = rng(5);
  const parts = ['a', 'B', '.', '/', '\\', ' ', '\n', 'png', '\u00e9', '..', '\t', '\r'];
  for (let k = 0; k < 500; k++) {
    let s = '';
    const n = Math.floor(r() * 9);
    for (let i = 0; i < n; i++) s += parts[Math.floor(r() * parts.length)];
    const src = r() < 0.3 ? 'src.dat' : undefined;
    g.add('exportBaseName', { image: s, source: src }, () => exportBaseName(s, src));
  }
  g.write();
});
