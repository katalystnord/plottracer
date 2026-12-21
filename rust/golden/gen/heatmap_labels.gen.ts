import { test } from 'vitest';
import { formatLabelList, labelAt, labelCoverage, parseLabelList, reindexLabels } from '../../../core/heatmapLabels';
import { Golden, rng } from './_golden';

test('golden: model/heatmap_labels', () => {
  const g = new Golden('heatmap_labels');
  const r = rng(13);
  // pieces biased toward what the parser treats specially, plus the whitespace JavaScript's trim does and does not take
  const pieces = ['a', 'BRCA1', 'TP53', ',', ',', '"', '""', ' ', '  ', '\t', '\n', '\u00a0', '\ufeff', '\u0085', '\u2003', 'Treatment A', '10 mg', 'é', '𝛼', '', 'x"y'];
  const text = () => Array.from({ length: Math.floor(r() * 12) }, () => pieces[Math.floor(r() * pieces.length)]!).join('');
  const count = () => {
    const k = r();
    if (k < 0.12) return [NaN, -1, 2.5, Infinity, -0, -Infinity, 0.5][Math.floor(r() * 7)]!;
    return Math.floor(r() * 9);
  };
  const lists: string[][] = [];
  for (let i = 0; i < 500; i++) {
    const t = text();
    g.add('parseLabelList', [t], () => parseLabelList(t));
    lists.push(parseLabelList(t));
  }
  // the agreed cases
  for (const t of ['A, B, C', '', '   ', 'A,,C', '"Treatment A, 10 mg", B', 'say ""hi""', '"say ""hi"""', ',', 'a,"b,c",,d,', '"unclosed, quote']) {
    g.add('parseLabelList', [t], () => parseLabelList(t));
    lists.push(parseLabelList(t));
  }
  for (const l of lists) {
    const padded = r() < 0.3 ? [...l, '', ''] : l;
    g.add('formatLabelList', [padded], () => formatLabelList(padded));
    const n = count();
    const rev = r() < 0.5;
    g.add('reindexLabels', [l, n, rev], () => reindexLabels(l, n, rev));
    g.add('labelCoverage', [l, n], () => labelCoverage(l, n));
    const idx = r() < 0.15 ? [NaN, -1, 1.5, -0, Infinity][Math.floor(r() * 5)]! : Math.floor(r() * (l.length + 2)) - 1;
    g.add('labelAt', [l, idx], () => labelAt(l, idx));
  }
  g.write();
});
