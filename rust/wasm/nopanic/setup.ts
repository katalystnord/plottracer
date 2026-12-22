// Runs after each test file of the no-panic config: fuzz the calls that file made into the wasm (harness.ts).
import { afterAll, expect } from 'vitest';
import { fuzzRecorded } from './harness';

afterAll(async () => {
  await fuzzRecorded(expect.getState().testPath ?? 'unknown');
}, 3_600_000);
