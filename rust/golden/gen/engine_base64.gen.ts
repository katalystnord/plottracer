import { test } from 'vitest';
import { bytesToBase64, base64ToBytes } from '../../../engine/base64';
import { Golden, rng } from './_golden';

test('golden: engine/base64', () => {
  const g = new Golden('engine_base64');
  const r = rng(11);
  // Bytes: empty, every length mod 3, every byte value, and one past the 32K chunk boundary.
  const lengths = [0, 1, 2, 3, 4, 5, 6, 7, 31, 32, 33, 255, 256, 0x8000 - 1, 0x8000, 0x8000 + 1, 70000];
  for (const n of lengths) {
    const b = new Uint8Array(n);
    for (let i = 0; i < n; i++) b[i] = Math.floor(r() * 256);
    g.add('bytesToBase64', { hex: Buffer.from(b).toString('hex') }, () => bytesToBase64(b));
  }
  const all = new Uint8Array(256).map((_, i) => i);
  g.add('bytesToBase64', { hex: Buffer.from(all).toString('hex') }, () => bytesToBase64(all));
  for (let k = 0; k < 120; k++) {
    const n = Math.floor(r() * 40);
    const b = new Uint8Array(n);
    for (let i = 0; i < n; i++) b[i] = Math.floor(r() * 256);
    g.add('bytesToBase64', { hex: Buffer.from(b).toString('hex') }, () => bytesToBase64(b));
  }
  // Decoding: valid, padded, unpadded, whitespace anywhere, and every way atob refuses.
  const fixed = [
    '', 'QQ', 'QQ=', 'QQ==', 'Q', 'QQ===', 'Q Q = =', 'QR==', '!!!!', 'QUJD\n', 'QU=J', 'ÿÿ', '====', '=', 'QUJD=',
    'QUJD==', 'QUI=', 'QUI', 'Q\tU\fJ\rD', 'QU\u000bJD', 'QUJ\u00a0D', 'QUJ-', 'QUJ_', '  ', 'A', 'AB', 'ABC', 'ABCD',
    'AAAA====', 'AA==AA==', 'A===', 'AB=C', '😀', 'QUJDRA', 'QUJDRA=', 'QUJDRA==',
  ];
  const dec = (s: string) => Buffer.from(base64ToBytes(s)).toString('hex');
  for (const s of fixed) g.add('base64ToBytes', s, () => dec(s));
  const chars = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/= \n\t\r\f!-_.';
  for (let k = 0; k < 600; k++) {
    let s = '';
    const n = Math.floor(r() * 14);
    const pool = r() < 0.5 ? 64 : chars.length;
    for (let i = 0; i < n; i++) s += chars[Math.floor(r() * pool)];
    if (r() < 0.3) s += r() < 0.5 ? '=' : '==';
    g.add('base64ToBytes', s, () => dec(s));
  }
  // Round trips of the encoder's own output.
  for (let k = 0; k < 50; k++) {
    const n = Math.floor(r() * 30);
    const b = new Uint8Array(n);
    for (let i = 0; i < n; i++) b[i] = Math.floor(r() * 256);
    const s = bytesToBase64(b);
    g.add('base64ToBytes', s, () => dec(s));
  }
  g.write();
});
