// vitest globalSetup: the run's own temp folder (testRunTemp.ts).
import os from 'node:os';
import { startRunTemp } from './testRunTemp.js';

export default function setup(): () => void {
  return startRunTemp(os.tmpdir(), Date.now(), process.env).end;
}
