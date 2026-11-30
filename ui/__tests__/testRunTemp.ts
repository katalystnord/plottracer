/**
 * Every test run writes its temporary files into a folder of its own, removed
 * when the run ends (David, 2026-11-29: the tests clean up after themselves).
 *
 * ⚑ One folder for the whole run rather than a cleanup in each test, because
 * dozens of tests write into os.tmpdir() (exports, projects, agent folders,
 * profiles) and Electron and Chromium write there too. Pointing TMPDIR, TMP and
 * TEMP at the run's folder catches all of them, the ones written later as well.
 * The workers and the Electron apps they launch inherit the variables.
 *
 * ⚑ A run that is killed never reaches its end, so the next run sweeps folders
 * older than six hours (e2eProfile.ts says why the sweep runs at the start and
 * takes a real clock).
 */
import fs from 'node:fs';
import path from 'node:path';
import { sweepStaleProfiles, SIX_HOURS_MS } from './e2eProfile.js';

export const RUN_TEMP_PREFIX = 'plottracer-test-run-';
const VARS = ['TMPDIR', 'TMP', 'TEMP'] as const;

export function startRunTemp(root: string, now: number, env: NodeJS.ProcessEnv): { dir: string; end: () => void } {
  sweepStaleProfiles(root, now, SIX_HOURS_MS, RUN_TEMP_PREFIX);
  const dir = fs.mkdtempSync(path.join(root, RUN_TEMP_PREFIX));
  const before = VARS.map((v) => [v, env[v]] as const);
  for (const v of VARS) env[v] = dir;
  return {
    dir,
    end: () => {
      for (const [v, was] of before) {
        if (was === undefined) delete env[v];
        else env[v] = was;
      }
      fs.rmSync(dir, { recursive: true, force: true });
    },
  };
}
