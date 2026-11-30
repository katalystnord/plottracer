import { describe, expect, it } from 'vitest';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { RUN_TEMP_PREFIX, startRunTemp } from './testRunTemp.js';
import { SIX_HOURS_MS } from './e2eProfile.js';

// David, 2026-11-29: the tests clean up after themselves. Every run writes into a folder of its own,
// removed when the run ends; one a killed run left behind is swept by the next.
describe('a test run keeps its temporary files to itself', () => {
  const scratch = () => fs.mkdtempSync(path.join(os.tmpdir(), 'run-temp-check-'));

  it('a test writes its temporary files inside the run\'s own folder', () => {
    expect(path.basename(path.dirname(fs.mkdtempSync(path.join(os.tmpdir(), 'x-')))).startsWith(RUN_TEMP_PREFIX)).toBe(true);
  });

  it('the run\'s folder is gone when the run ends, with everything in it', () => {
    const root = scratch();
    const run = startRunTemp(root, Date.now(), {});
    fs.mkdirSync(path.join(run.dir, 'plottracer-agent-folder-abc'));
    fs.writeFileSync(path.join(run.dir, 'plottracer-agent-folder-abc', 'fig.png'), 'x');
    run.end();
    expect(fs.readdirSync(root)).toEqual([]);
    fs.rmSync(root, { recursive: true });
  });

  it('a folder a killed run left behind is swept by the next run, and a live one is not', () => {
    const root = scratch();
    const old = fs.mkdtempSync(path.join(root, RUN_TEMP_PREFIX));
    const live = fs.mkdtempSync(path.join(root, RUN_TEMP_PREFIX));
    const sevenHoursAgo = (Date.now() - SIX_HOURS_MS - 3_600_000) / 1000;
    fs.utimesSync(old, sevenHoursAgo, sevenHoursAgo);
    const run = startRunTemp(root, Date.now(), {});
    expect(fs.existsSync(old)).toBe(false);
    expect(fs.existsSync(live)).toBe(true);
    run.end();
    fs.rmSync(root, { recursive: true });
  });

  it('the temp variables point into the run\'s folder while it runs, and are put back after', () => {
    const root = scratch();
    const env: NodeJS.ProcessEnv = { TMPDIR: '/elsewhere' };
    const run = startRunTemp(root, Date.now(), env);
    expect([env.TMPDIR, env.TMP, env.TEMP]).toEqual([run.dir, run.dir, run.dir]);
    run.end();
    expect(env).toEqual({ TMPDIR: '/elsewhere' });
    fs.rmSync(root, { recursive: true });
  });
});
