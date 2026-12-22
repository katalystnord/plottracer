import { test } from 'vitest';
import { zipSync, deflateSync, strToU8 } from 'fflate';
import { unzipBounded, unzipEntry, MAX_TOTAL_UNCOMPRESSED } from '../../../engine/zipRead';
import { Golden, rng } from './_golden';

const b64 = (b: Uint8Array) => Buffer.from(b).toString('base64');

/** Calls `fn`, recording the files it returns or the error's name and message. */
function outcome(fn: () => Record<string, Uint8Array> | Uint8Array | undefined): unknown {
  try {
    const v = fn();
    if (v === undefined) return { ok: '__undefined__' };
    if (v instanceof Uint8Array) return { ok: b64(v) };
    return { ok: Object.fromEntries(Object.entries(v).map(([k, x]) => [k, b64(x)])) };
  } catch (e) {
    const err = e as Error;
    return { error: { name: err.name, message: err.message } };
  }
}

interface RawEntry {
  name: Uint8Array;
  method: number;
  data: Uint8Array;
  usize: number;
  flags?: number;
  /** Write 0xFFFFFFFF in the central header and the real values in a zip64 extra field. */
  zip64?: boolean;
}

/** A zip written field by field, so damaged and zip64 archives can be built exactly. */
function writeZip(entries: RawEntry[], { eocd64 = false, comment = new Uint8Array(0) } = {}): Uint8Array {
  const parts: number[] = [];
  const u16 = (v: number) => parts.push(v & 255, (v >>> 8) & 255);
  const u32 = (v: number) => parts.push(v & 255, (v >>> 8) & 255, (v >>> 16) & 255, (v >>> 24) & 255);
  const u64 = (v: number) => (u32(v % 4294967296), u32(Math.floor(v / 4294967296)));
  const bytes = (b: Uint8Array) => parts.push(...b);
  const offsets: number[] = [];
  for (const e of entries) {
    offsets.push(parts.length);
    u32(0x04034b50); u16(20); u16(e.flags ?? 0); u16(e.method); u16(0); u16(0x21); u32(0);
    u32(e.data.length); u32(e.usize); u16(e.name.length); u16(0); bytes(e.name); bytes(e.data);
  }
  const cdStart = parts.length;
  entries.forEach((e, i) => {
    const big = e.zip64 === true;
    u32(0x02014b50); u16(45); u16(20); u16(e.flags ?? 0); u16(e.method); u16(0); u16(0x21); u32(0);
    u32(big ? 0xffffffff : e.data.length); u32(big ? 0xffffffff : e.usize);
    u16(e.name.length); u16(big ? 28 : 0); u16(0); u16(0); u16(0); u32(0); u32(big ? 0xffffffff : offsets[i]!);
    bytes(e.name);
    if (big) { u16(1); u16(24); u64(e.usize); u64(e.data.length); u64(offsets[i]!); }
  });
  const cdSize = parts.length - cdStart;
  if (eocd64) {
    const ze = parts.length;
    u32(0x06064b50); u64(44); u16(45); u16(45); u32(0); u32(0); u64(entries.length); u64(entries.length);
    u64(cdSize); u64(cdStart);
    u32(0x07064b50); u32(0); u64(ze); u32(1);
  }
  u32(0x06054b50); u16(0); u16(0);
  u16(eocd64 ? 0xffff : entries.length); u16(eocd64 ? 0xffff : entries.length);
  u32(cdSize); u32(eocd64 ? 0xffffffff : cdStart); u16(comment.length); bytes(comment);
  return Uint8Array.from(parts);
}

/** An archive whose single entry declares `declared` uncompressed bytes (the unit test's bomb). */
function bomb(declared: number): Uint8Array {
  const out = zipSync({ 'project.json': new Uint8Array(64) });
  const put = (at: number, v: number) => {
    out[at] = v & 0xff; out[at + 1] = (v >>> 8) & 0xff; out[at + 2] = (v >>> 16) & 0xff; out[at + 3] = (v >>> 24) & 0xff;
  };
  for (let i = 0; i + 3 < out.length; i++) {
    if (out[i] === 0x50 && out[i + 1] === 0x4b) {
      if (out[i + 2] === 0x03 && out[i + 3] === 0x04) put(i + 22, declared);
      if (out[i + 2] === 0x01 && out[i + 3] === 0x02) put(i + 24, declared);
    }
  }
  return out;
}

function corruptSecondEntry(zip: Uint8Array): Uint8Array {
  const out = zip.slice();
  const headers: number[] = [];
  for (let i = 0; i + 3 < out.length; i++) {
    if (out[i] === 0x50 && out[i + 1] === 0x4b && out[i + 2] === 0x03 && out[i + 3] === 0x04) headers.push(i);
  }
  const at = headers[1]!;
  const dataStart = at + 30 + (out[at + 26]! | (out[at + 27]! << 8)) + (out[at + 28]! | (out[at + 29]! << 8));
  for (let i = dataStart; i < Math.min(dataStart + 16, out.length); i++) out[i] = out[i]! ^ 0xff;
  return out;
}

test('golden: engine/zipRead', () => {
  const g = new Golden('engine_zip_read');
  g.add('MAX_TOTAL_UNCOMPRESSED', null, () => MAX_TOTAL_UNCOMPRESSED);
  const bounded = (archive: Uint8Array, maxTotal?: number) =>
    g.add('unzipBounded', { archive: b64(archive), maxTotal: maxTotal ?? null }, () =>
      outcome(() => (maxTotal === undefined ? unzipBounded(archive) : unzipBounded(archive, maxTotal)))
    );
  const entry = (archive: Uint8Array, name: string, maxSize?: number) =>
    g.add('unzipEntry', { archive: b64(archive), name, maxSize: maxSize ?? null }, () =>
      outcome(() => (maxSize === undefined ? unzipEntry(archive, name) : unzipEntry(archive, name, maxSize)))
    );
  const r = rng(2026);
  const text = (n: number) => strToU8(Array.from({ length: n }, () => 'lorem ipsum dolor '[Math.floor(r() * 18)]).join(''));
  const noise = (n: number) => Uint8Array.from({ length: n }, () => Math.floor(r() * 256));

  // The unit tests' archives.
  const ordinary = zipSync({ 'project.json': strToU8('{"a":1}'), 'image.png': new Uint8Array(64) });
  bounded(ordinary);
  entry(ordinary, 'project.json');
  entry(ordinary, 'image.png');
  entry(ordinary, 'missing.json');
  bounded(bomb(4 * 1024 * 1024), 1024);
  bounded(bomb(3 * 1024 * 1024 * 1024));
  entry(bomb(3 * 1024 * 1024 * 1024), 'project.json');
  bounded(bomb(4096));
  bounded(bomb(10));
  bounded(bomb(0));
  entry(bomb(100), 'project.json', 99);
  entry(bomb(100), 'project.json', 100);
  const many = zipSync({ a: new Uint8Array(3000), b: new Uint8Array(3000), c: new Uint8Array(3000), d: new Uint8Array(3000) });
  for (const budget of [0, 2999, 3000, 9000, 11999, 12000, 1e9]) bounded(many, budget);
  const big = zipSync({ 'project.json': strToU8('{"ok":true}'), 'huge.bin': new Uint8Array(200000) });
  entry(big, 'project.json');
  entry(zipSync({ 'project.json': new Uint8Array(4000) }), 'project.json', 1024);
  const starry = zipSync({ 'project.json': strToU8(JSON.stringify({ axisSets: [{ id: 1 }] })), 'image.png': new Uint8Array(4096).fill(7) });
  bounded(corruptSecondEntry(starry));
  entry(corruptSecondEntry(starry), 'project.json');
  entry(corruptSecondEntry(starry), 'image.png');
  bounded(corruptSecondEntry(starry), 100);

  // Every compression level, stored and deflated, small and multi-block.
  for (const level of [0, 1, 4, 6, 9] as const) {
    const z = zipSync({ 't.txt': [text(3000), { level }], 'n.bin': [noise(700), { level }], 'e': [new Uint8Array(0), { level }] });
    bounded(z);
    entry(z, 't.txt');
  }
  bounded(zipSync({ 'big.txt': text(150000) }));
  bounded(zipSync({}));
  bounded(zipSync({ 'dir/': new Uint8Array(0), 'dir/a': strToU8('a') }));

  // Names: UTF-8 flagged and not, so the reader decodes each the way fflate does.
  const nameBytes = [strToU8('r\u00e9sum\u00e9.json'), Uint8Array.from([0xff, 0x41, 0xe9]), Uint8Array.from([0xef, 0xbb, 0xbf, 0x61]), new Uint8Array(0), strToU8('a/b/c.txt')];
  for (const name of nameBytes) {
    for (const flags of [0, 2048]) {
      bounded(writeZip([{ name, method: 0, data: strToU8('hi'), usize: 2, flags }]));
    }
  }
  bounded(writeZip([{ name: strToU8('dup'), method: 0, data: strToU8('1'), usize: 1 }, { name: strToU8('x'), method: 0, data: strToU8('2'), usize: 1 }, { name: strToU8('dup'), method: 0, data: strToU8('3'), usize: 1 }]));
  entry(writeZip([{ name: strToU8('dup'), method: 0, data: strToU8('1'), usize: 1 }, { name: strToU8('dup'), method: 0, data: strToU8('22'), usize: 2 }]), 'dup');

  // Methods fflate does not know, and declared sizes that disagree with the data.
  for (const method of [1, 9, 12, 14, 99]) bounded(writeZip([{ name: strToU8('m'), method, data: strToU8('abc'), usize: 3 }]));
  bounded(writeZip([{ name: strToU8('skip'), method: 12, data: strToU8('abc'), usize: 3 }]), 1);
  const deflated = deflateSync(text(5000), { level: 6 });
  for (const usize of [0, 1, 100, 4999, 5000, 5001, 8000]) bounded(writeZip([{ name: strToU8('d'), method: 8, data: deflated, usize }]));
  const stored = deflateSync(text(400), { level: 0 });
  for (const usize of [0, 399, 400, 401]) bounded(writeZip([{ name: strToU8('s'), method: 8, data: stored, usize }]));
  for (const usize of [0, 5, 17]) bounded(writeZip([{ name: strToU8('empty'), method: 8, data: new Uint8Array(0), usize }]));
  bounded(writeZip([{ name: strToU8('short'), method: 0, data: strToU8('abcdef'), usize: 2 }]));

  // zip64: sizes in the extra field, and the zip64 end record.
  bounded(writeZip([{ name: strToU8('z64'), method: 8, data: deflated, usize: 5000, zip64: true }]));
  bounded(writeZip([{ name: strToU8('z64'), method: 0, data: strToU8('stored64'), usize: 8, zip64: true }], { eocd64: true }));
  bounded(writeZip([{ name: strToU8('a'), method: 0, data: strToU8('A'), usize: 1 }, { name: strToU8('b'), method: 0, data: strToU8('B'), usize: 1 }], { eocd64: true }));
  bounded(writeZip([{ name: strToU8('nox'), method: 0, data: strToU8('x'), usize: 1, zip64: true }].map((e) => e), { eocd64: false }), 1e12);
  {
    // A zip64 marker with no zip64 extra field: fflate refuses it.
    const z = writeZip([{ name: strToU8('bad64'), method: 0, data: strToU8('x'), usize: 1 }], { eocd64: true });
    const cd = z.findIndex((_, i) => z[i] === 0x50 && z[i + 1] === 0x4b && z[i + 2] === 1 && z[i + 3] === 2);
    const patched = z.slice();
    patched.set([0xff, 0xff, 0xff, 0xff], cd + 24);
    bounded(patched);
  }
  bounded(writeZip([{ name: strToU8('c'), method: 0, data: strToU8('commented'), usize: 9 }], { comment: strToU8('a comment PK') }));

  // Truncations of an ordinary archive, and garbage that is not a zip at all.
  const two = zipSync({ 'project.json': strToU8('{"axisSets":[]}'), 'image.png': noise(300) });
  for (let n = 0; n <= two.length; n += Math.max(1, Math.floor(two.length / 23))) bounded(two.subarray(0, n));
  bounded(two.subarray(1));
  bounded(new Uint8Array(0));
  bounded(new Uint8Array(21));
  bounded(new Uint8Array(22));
  bounded(noise(200));
  bounded(Uint8Array.from([0x50, 0x4b, 0x05, 0x06, ...new Uint8Array(18)]));
  bounded(Uint8Array.from([0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0, 3, 0, 3, 0, ...new Uint8Array(10)]));

  // The inflater on damaged and random streams: bit flips in real streams, and pure noise.
  const sources = [deflateSync(text(2000), { level: 1 }), deflateSync(text(2000), { level: 9 }), deflateSync(noise(300), { level: 6 }), deflateSync(strToU8('abcabcabcabc'), { level: 9 })];
  for (let k = 0; k < 220; k++) {
    const src = sources[k % sources.length]!.slice();
    const flips = 1 + Math.floor(r() * 3);
    for (let f = 0; f < flips; f++) src[Math.floor(r() * src.length)] ^= 1 << Math.floor(r() * 8);
    const cut = r() < 0.2 ? src.subarray(0, Math.floor(r() * src.length)) : src;
    bounded(writeZip([{ name: strToU8('x'), method: 8, data: cut, usize: Math.floor(r() * 2500) }]));
  }
  for (let k = 0; k < 220; k++) {
    bounded(writeZip([{ name: strToU8('noise'), method: 8, data: noise(1 + Math.floor(r() * 60)), usize: Math.floor(r() * 300) }]));
  }

  // The end-of-central-directory search window: trailing bytes just inside and just past fflate's limit.
  for (const trailing of [65536, 65537, 65538]) {
    const z = zipSync({ 'w.txt': strToU8('window') });
    const padded = new Uint8Array(z.length + trailing);
    padded.set(z);
    bounded(padded);
  }

  // Hand-written fixed-Huffman streams reaching fflate's table edges: length symbols 284 to 287 and distance codes
  // 30 and 31 (31 has no table entry; fflate's NaN distance copies zeros).
  const fixedStream = (ops: (['lit', number] | ['len', number, number] | ['end'])[]) => {
    const out: number[] = [];
    let acc = 0, n = 0;
    const put = (v: number, bits: number) => {
      for (let i = 0; i < bits; i++) {
        acc |= ((v >> i) & 1) << n;
        if (++n === 8) { out.push(acc); acc = 0; n = 0; }
      }
    };
    const code = (c: number, bits: number) => { for (let i = bits - 1; i >= 0; i--) put((c >> i) & 1, 1); };
    const sym = (s: number) => {
      if (s < 144) code(0x30 + s, 8);
      else if (s < 256) code(0x190 + s - 144, 9);
      else if (s < 280) code(s - 256, 7);
      else code(0xc0 + s - 280, 8);
    };
    put(1, 1); put(1, 2);
    for (const op of ops) {
      if (op[0] === 'lit') sym(op[1]);
      else if (op[0] === 'end') sym(256);
      else { sym(op[1]); if (op[1] >= 265 && op[1] < 285) put(0, Math.floor((op[1] - 261) / 4)); code(op[2], 5); if (op[2] >= 4 && op[2] < 30) put(0, Math.floor(op[2] / 2) - 1); }
    }
    if (n) out.push(acc);
    return Uint8Array.from(out);
  };
  const crafted = [
    [['lit', 97], ['len', 257, 31], ['end']],
    [['lit', 97], ['lit', 98], ['len', 258, 0], ['len', 257, 31], ['end']],
    [['lit', 97], ['len', 284, 0], ['end']],
    [['lit', 97], ['len', 285, 0], ['end']],
    [['lit', 97], ['len', 286, 31], ['end']],
    [['lit', 97], ['len', 287, 31], ['end']],
    [['lit', 97], ['len', 286, 0], ['end']],
    [['lit', 97], ['len', 257, 30], ['end']],
    [['lit', 97], ['len', 257, 1], ['end']],
    [['len', 257, 0], ['end']],
  ] as Parameters<typeof fixedStream>[0][];
  for (const ops of crafted) {
    for (const usize of [10, 400, 70000]) bounded(writeZip([{ name: strToU8('f'), method: 8, data: fixedStream(ops), usize }]));
  }
  g.write();
});
