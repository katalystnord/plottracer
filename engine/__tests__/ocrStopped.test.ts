import { describe, it, expect } from 'vitest';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

/**
 * A READ THAT IS GIVEN UP ON LEAVES THE APP STANDING (2.9.8).
 *
 * The reader's thread used to be ended by force when a read ran out of time. While the native model runtime is
 * computing that aborts the whole process, unsaved work included: 10 of 30 reads stopped at the moments below did it.
 * An abort cannot be caught, so each read is stopped in a process of its own and what is asserted is how that ended.
 */
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');

const READ = `
const fs = require('fs')
const ocr = require('./ui/electron-ocr.cjs')
const png = fs.readFileSync('engine/__tests__/fixtures/ocr/label-flax.png').toString('base64')
const [how, ms] = process.argv.slice(1)
const wait = (n) => new Promise((r) => setTimeout(r, n))
;(async () => {
  if (how === 'late') {
    const first = await ocr.readText(png, Number(ms))
    const next = await ocr.readText(png)
    console.log(JSON.stringify([first.error ? 'refused' : first.text, next.text]))
  } else {
    void ocr.readText(png)
    await wait(Number(ms))
  }
  await ocr.shutdownOcr()
  console.log('ended')
  process.exit(0)
})()`;

function run(how: 'late' | 'quit', ms: number): Promise<{ how: string; ms: number; code: number | null; signal: string | null; out: string }> {
  return new Promise((resolve) => {
    const child = spawn(process.execPath, ['-e', READ, how, String(ms)], { cwd: root });
    let out = '';
    child.stdout.on('data', (d) => (out += d));
    child.on('close', (code, signal) => resolve({ how, ms, code, signal, out }));
  });
}

// from before the models are loaded to after the answer, on a fast computer and a slow one
const MOMENTS = [1, 60, 80, 100, 120, 140, 160, 200, 260, 400];

async function all(how: 'late' | 'quit') {
  const left = [...MOMENTS];
  const done: Awaited<ReturnType<typeof run>>[] = [];
  await Promise.all([0, 1].map(async () => {
    for (let ms = left.shift(); ms !== undefined; ms = left.shift()) done.push(await run(how, ms));
  }));
  return done;
}

describe('a read stopped partway', () => {
  it('is refused when it runs out of time, the process lives, and the next read answers', async () => {
    for (const r of await all('late')) {
      expect([r.code, r.signal], `stopped after ${r.ms} ms: ${r.out}`).toEqual([0, null]);
      expect(r.out, `stopped after ${r.ms} ms`).toMatch(/^\["(refused|Flax[^"]*)","Flax/);
      expect(r.out).toContain('ended');
    }
  }, 120000);

  it('lets the app quit in the middle of it', async () => {
    for (const r of await all('quit')) {
      expect([r.code, r.signal], `quit after ${r.ms} ms: ${r.out}`).toEqual([0, null]);
      expect(r.out).toContain('ended');
    }
  }, 120000);
});
