import { test } from 'vitest';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { readTar, entryText } from '../../../engine/tarRead';
import { Golden, rng } from './_golden';

const BLOCK = 512;

/** Write raw bytes (a string's char codes, or bytes) into `buf` at `offset`. */
function put(buf: Uint8Array, offset: number, text: string | Uint8Array): void {
  const b = typeof text === 'string' ? Uint8Array.from(text, (c) => c.charCodeAt(0)) : text;
  for (let i = 0; i < b.length && offset + i < buf.length; i++) buf[offset + i] = b[i]!;
}

interface Entry {
  name: string | Uint8Array;
  data?: Uint8Array;
  typeflag?: number;
  prefix?: string | Uint8Array;
  /** The size field's raw text, to forge a malformed archive. */
  sizeField?: string;
}

function makeTar(entries: Entry[], { endMarker = true, trailing = 0 } = {}): Uint8Array {
  const blocks: Uint8Array[] = [];
  for (const e of entries) {
    const data = e.data ?? new Uint8Array(0);
    const header = new Uint8Array(BLOCK);
    put(header, 0, e.name);
    put(header, 124, e.sizeField ?? data.length.toString(8).padStart(11, '0'));
    header[156] = e.typeflag ?? 0x30;
    put(header, 257, 'ustar');
    if (e.prefix) put(header, 345, e.prefix);
    blocks.push(header);
    if (data.length > 0) {
      const padded = new Uint8Array(Math.ceil(data.length / BLOCK) * BLOCK);
      padded.set(data);
      blocks.push(padded);
    }
  }
  if (endMarker) blocks.push(new Uint8Array(BLOCK), new Uint8Array(BLOCK));
  if (trailing) blocks.push(new Uint8Array(trailing).fill(7));
  const out = new Uint8Array(blocks.reduce((a, b) => a + b.length, 0));
  let at = 0;
  for (const b of blocks) {
    out.set(b, at);
    at += b.length;
  }
  return out;
}

const enc = (s: string) => new TextEncoder().encode(s);
const b64 = (b: Uint8Array) => Buffer.from(b).toString('base64');

test('golden: engine/tarRead', () => {
  const g = new Golden('engine_tar_read');
  const record = (archive: Uint8Array) => {
    g.add('readTar', { archive: b64(archive) }, () =>
      readTar(archive).map((e) => ({ name: e.name, type: e.type, data: b64(e.data), text: entryText(e) }))
    );
  };

  // A real archive written by the system tar, as the unit test builds it, and its truncations.
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-golden-tar-'));
  const proj = path.join(dir, 'my paper fig3');
  fs.mkdirSync(proj);
  fs.writeFileSync(path.join(proj, 'wpd.json'), '{"version":[4,0]}');
  fs.writeFileSync(path.join(proj, 'info.json'), '{"version":[4,0],"json":"wpd.json","images":["figure.png"]}');
  fs.writeFileSync(path.join(proj, 'figure.png'), Buffer.from(Array.from({ length: 700 }, (_, i) => (i * 37) & 255)));
  execFileSync('tar', ['--format=ustar', '-cf', 'p.tar', 'my paper fig3/'], { cwd: dir });
  const real = new Uint8Array(fs.readFileSync(path.join(dir, 'p.tar')));
  fs.rmSync(dir, { recursive: true, force: true });
  record(real);
  for (const n of [0, 100, 511, 512, 1023, 1024, 1536, 2048, 2560, 3000, 3584]) record(real.subarray(0, n));

  // The structure tests' archives.
  record(makeTar([{ name: 'a.txt', data: enc('hello') }]));
  record(makeTar([{ name: 'a.txt', data: enc('x'.repeat(600)) }, { name: 'b.txt', data: enc('second') }]));
  record(makeTar([{ name: 'exact', data: new Uint8Array(512).fill(65) }, { name: 'next', data: enc('n') }]));
  record(makeTar([{ name: 'multi', data: new Uint8Array(1500).fill(66) }]));
  record(makeTar([{ name: 'empty' }, { name: 'after', data: enc('z') }]));
  record(makeTar([{ name: 'a', data: enc('1') }], { endMarker: false }));
  record(makeTar([{ name: 'a', data: enc('1') }], { endMarker: false, trailing: 100 }));
  record(new Uint8Array(0));
  record(new Uint8Array(1024));
  record(new Uint8Array(100));
  record(makeTar([{ name: 'zero', typeflag: 0x30 }, { name: 'nul', typeflag: 0 }]));
  record(makeTar([{ name: 'dir', typeflag: 0x35 }, { name: 'slash/', typeflag: 0x30 }, { name: 'slashdata/', data: enc('ignored') }]));
  for (const t of [0x31, 0x32, 0x4c, 0x78, 0x67, 0x4b, 0x20, 0x36, 0xe9, 0x7f]) record(makeTar([{ name: 'odd entry', typeflag: t }]));
  record(makeTar([{ name: 'odd/', typeflag: 0x4c }]));
  record(makeTar([{ name: 'name.json', prefix: 'long/prefix/dir', data: enc('{}') }]));
  record(makeTar([{ name: 'sub', prefix: 'pre', typeflag: 0x35 }]));
  record(makeTar([{ name: 'x', prefix: 'pre/', typeflag: 0x31 }]));
  record(makeTar([{ name: 'big', sizeField: '77777777' }]));
  record(makeTar([{ name: 'big2', data: enc('abc'), sizeField: '00000000004' }]));
  record(makeTar([{ name: '', data: enc('abc') }]));
  record(makeTar([{ name: '', prefix: 'p', data: enc('abc') }]));
  record(makeTar([{ name: 'ok', data: enc('abc') }, { name: '', data: enc('d') }]));
  for (const f of ['  5 ', '\0\0005\0', '0000000005 ', 'xyz', '', '   ', '0x5', '-0', '+5', '5 9', '8', '58', '\t5\n', '-7', '0000000000000000', '7777']) {
    record(makeTar([{ name: 'sized', data: enc('0123456789'), sizeField: f }, { name: 'tail', data: enc('t') }]));
  }
  // Negative sizes (v2.9.1): refused before the type is looked at, whether the cursor would move back or not.
  for (const f of ['-1', '-1000', '-777', '-1000000', ' -5 ']) {
    record(makeTar([{ name: 'neg', data: enc('abc'), sizeField: f }, { name: 'tail', data: enc('t') }]));
    record(makeTar([{ name: 'neg odd', typeflag: 0x32, sizeField: f }]));
    record(makeTar([{ name: 'n', prefix: 'pre', typeflag: 0x35, sizeField: f }]));
  }
  // Names that are not plain ASCII, or that a space would cut short.
  record(makeTar([{ name: 'my paper fig3/wpd.json', data: enc('{"a":1}') }]));
  record(makeTar([{ name: enc('r\u00e9sum\u00e9/\u56fe.png'), data: enc('img') }]));
  record(makeTar([{ name: Uint8Array.from([0xff, 0xfe, 0x41, 0xc3]), data: enc('bad utf8') }]));
  record(makeTar([{ name: Uint8Array.from([0xef, 0xbb, 0xbf, 0x41]), data: Uint8Array.from([0xef, 0xbb, 0xbf, 0x7b, 0x7d]) }]));
  record(makeTar([{ name: 'a'.repeat(100), prefix: 'b'.repeat(155), data: enc('full') }]));
  record(makeTar([{ name: 'text.json', data: Uint8Array.from([0x7b, 0xe2, 0x82, 0x22, 0x7d, 0xc0, 0x80]) }]));

  // Seeded archives: random entries, random damage.
  const r = rng(74);
  for (let k = 0; k < 60; k++) {
    const entries: Entry[] = [];
    const n = 1 + Math.floor(r() * 4);
    for (let i = 0; i < n; i++) {
      const len = Math.floor(r() * 1400);
      const data = Uint8Array.from({ length: len }, () => Math.floor(r() * 256));
      const kind = r();
      entries.push(
        kind < 0.15
          ? { name: `d${i}/`, typeflag: 0x35 }
          : kind < 0.2
            ? { name: `x${i}`, typeflag: 0x32 }
            : { name: `f${i}.bin`, data, prefix: r() < 0.2 ? 'proj' : undefined }
      );
    }
    let archive = makeTar(entries, { endMarker: r() < 0.7 });
    if (r() < 0.4) archive = archive.subarray(0, Math.floor(r() * archive.length));
    if (r() < 0.2) {
      archive = archive.slice();
      archive[Math.floor(r() * archive.length)] ^= 0xff;
    }
    record(archive);
  }
  g.write();
});
