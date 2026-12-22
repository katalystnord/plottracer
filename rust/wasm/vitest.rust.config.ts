// The swapped modules' own TypeScript unit tests, run against the Rust through the bridges:
// `rust/wasm/build.sh && npx vitest run --config rust/wasm/vitest.rust.config.ts`.
import { defineConfig } from 'vitest/config';
import path from 'node:path';
import { rustSwap, SWAPPED } from './rustSwap';

const testsOf = (m: string) => `${path.dirname(m)}/__tests__/${path.basename(m)}*.test.ts`;

/** A module's tests whose file names do not start with the module's name. */
const OTHER_TESTS: Record<string, string[]> = {
  'algorithms/samplePixel': ['algorithms/__tests__/sampleInk.test.ts'],
  'algorithms/gridRemoval': ['algorithms/__tests__/segmentFillAndGridRemoval.test.ts'],
  'algorithms/errorExtent': ['algorithms/__tests__/errorOnEachEndOfASpan.test.ts'],
  'algorithms/categoryExtent': ['algorithms/__tests__/oneCategoryExtentTest.test.ts'],
  // no unit test of their own; these engine tests are the ones that fail when the module is wrong
  'algorithms/markerShape': ['engine/__tests__/markerSeries.test.ts'],
  'algorithms/ruleJoin': ['engine/__tests__/barDetectBaselineJoin.test.ts'],
  'core/mathFunctions': ['core/__tests__/foundation.test.ts'],
  'core/dateConversion': ['core/__tests__/dateFormatting*.test.ts'],
  'core/inputParser': ['core/__tests__/foundation.test.ts'],
  'core/axes/logScale': ['core/__tests__/logScale.test.ts'],
  // the measurement containers are tested through the project file that holds them
  // CategoryAxis keeps its geometry in a BandedAxis, so its tests drive the bridged one
  'core/bandedAxis': ['core/__tests__/categoryAxis.test.ts'],
  'core/connectedPoints': ['core/__tests__/plotData{Relations,Accessors,Serialize,Fixtures}.test.ts'],
};

export default defineConfig({
  root: path.resolve(__dirname, '../..'),
  plugins: [rustSwap()],
  test: { include: SWAPPED.flatMap((m) => [testsOf(m), ...(OTHER_TESTS[m] ?? [])]), environment: 'node' },
});
