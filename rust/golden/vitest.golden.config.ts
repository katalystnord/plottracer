// Runs the golden-vector generators: `npx vitest run --config rust/golden/vitest.golden.config.ts [name]`.
// Each generator calls the TypeScript on seeded and fixture inputs and writes rust/golden/data/<name>.json,
// which the Rust tests replay. Not part of `npm test`: generators are named *.gen.ts, not *.test.ts.
import { defineConfig } from 'vitest/config';
import path from 'node:path';

export default defineConfig({
  root: path.resolve(__dirname, '../..'),
  test: {
    include: ['rust/golden/gen/**/*.gen.ts'],
    environment: 'node',
    testTimeout: 600000,
  },
});
