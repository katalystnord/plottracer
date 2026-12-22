import { test } from 'vitest';
import path from 'node:path';
import { readFileSync, readdirSync } from 'node:fs';
import { isPdfBytes, isTiffBytes, pagedDocumentFormat } from '../../../engine/pdfDetect';
import { Golden, rng } from './_golden';

const ROOT = path.resolve(__dirname, '../../..');

test('golden: engine/pdfDetect', () => {
  const g = new Golden('engine_pdf_detect');
  const r = rng(98);
  const heads: number[][] = [
    [], [0x25], [0x25, 0x50, 0x44, 0x46], [0x25, 0x50, 0x44, 0x46, 0x2d], [0x25, 0x50, 0x44, 0x47, 0x2d],
    [0x49, 0x49, 0x2a, 0x00], [0x49, 0x49, 0x2a], [0x4d, 0x4d, 0x00, 0x2a, 0], [0x4d, 0x4d, 0x2a, 0x00], [0x49, 0x49, 0x2b, 0x00],
    [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a],
  ];
  for (let i = 0; i < 120; i++) {
    const base = heads[Math.floor(r() * heads.length)]!;
    const tail = Array.from({ length: Math.floor(r() * 4) }, () => Math.floor(r() * 256));
    heads.push([...base.slice(0, Math.floor(r() * (base.length + 1))), ...tail]);
  }
  // the first bytes of the repository's own documents and pictures
  for (const dir of ['samples', 'engine/__tests__/fixtures/vector']) {
    for (const f of readdirSync(path.join(ROOT, dir)).filter((f) => /\.(pdf|png|tif|tiff)$/.test(f)).slice(0, 12)) {
      heads.push(Array.from(readFileSync(path.join(ROOT, dir, f)).subarray(0, 8)));
    }
  }
  for (const h of heads) {
    const b = new Uint8Array(h);
    g.add('detect', [h], () => ({ pdf: isPdfBytes(b), tiff: isTiffBytes(b), format: pagedDocumentFormat(b) }));
  }
  g.write();
});
