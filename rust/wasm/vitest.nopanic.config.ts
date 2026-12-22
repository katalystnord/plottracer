// The no-panic check: every swapped module's TypeScript tests run on the Rust, as in vitest.rust.config.ts, while a
// probe records the calls the bridges make into the wasm; after each file those calls are replayed on a separate
// instance with one argument damaged at a time, and every trap is a finding (rust/wasm/nopanic/harness.ts).
//
//   rust/wasm/build.sh && PLOTTRACER_NOPANIC_OUT=<dir> npx vitest run --config rust/wasm/vitest.nopanic.config.ts
import { defineConfig, mergeConfig } from 'vitest/config';
import fs from 'node:fs';
import path from 'node:path';
import type { Plugin } from 'vite';
import rustConfig from './vitest.rust.config';

const here = __dirname;
const bridges = path.join(here, 'bridge');
const PROBE = '\0plottracer-wasm-probe';

/** Puts the probe between the bridges and the wasm: every exported function of the pkg, wrapped by harness.probe. */
function wasmProbe(): Plugin {
  return {
    name: 'plottracer-wasm-probe',
    enforce: 'pre',
    resolveId(source, importer) {
      return importer?.startsWith(bridges) && source === './wasm' ? PROBE : null;
    },
    load(id) {
      if (id !== PROBE) return null;
      const dts = fs.readFileSync(path.join(here, 'pkg/plottracer_wasm.d.ts'), 'utf8');
      const fns = [...dts.matchAll(/^export function (\w+)\(/gm)].map((m) => m[1]!).filter((f) => f !== 'start');
      return [
        `import * as real from ${JSON.stringify(path.join(bridges, 'wasm.ts'))};`,
        `import { probe } from ${JSON.stringify(path.join(here, 'nopanic/harness.ts'))};`,
        `export * from ${JSON.stringify(path.join(bridges, 'wasm.ts'))};`,
        ...fns.map((f) => `export const ${f} = probe(${JSON.stringify(f)}, real.${f});`),
      ].join('\n');
    },
  };
}

export default mergeConfig(rustConfig, defineConfig({
  plugins: [wasmProbe()],
  // Few at a time: a damaged size can grow one wasm instance to 4 GB before it is refused.
  test: { include: ['rust/wasm/nopanic/unreached.test.ts'], maxWorkers: 3, setupFiles: [path.join(here, 'nopanic/setup.ts')], testTimeout: 600_000, hookTimeout: 3_600_000 },
}));
