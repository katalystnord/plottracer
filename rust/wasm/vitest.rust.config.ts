// The swapped modules' own TypeScript unit tests, run against the Rust through the bridges:
// `rust/wasm/build.sh && npx vitest run --config rust/wasm/vitest.rust.config.ts`.
import { defineConfig } from 'vitest/config';
import path from 'node:path';
import { rustSwap, SWAPPED } from './rustSwap';

const testsOf = (m: string) => `${path.dirname(m)}/__tests__/${path.basename(m)}*.test.ts`;

export default defineConfig({
  root: path.resolve(__dirname, '../..'),
  plugins: [rustSwap()],
  test: { include: SWAPPED.map(testsOf), environment: 'node' },
});
