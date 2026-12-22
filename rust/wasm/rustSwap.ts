/**
 * A Vite plugin that puts a bridge (rust/wasm/bridge/<name>.ts) in place of a TypeScript module, by the module's
 * resolved path, so every importer gets the Rust without a line of the app changing. A bridge's own imports of the
 * original (its types) are left alone.
 */
import path from 'node:path';
import type { Plugin } from 'vite';

const repo = path.resolve(__dirname, '../..');
const bridges = path.join(repo, 'rust/wasm/bridge');

/** The TypeScript modules with a bridge, by repository path without extension. */
export const SWAPPED = [
  'algorithms/colorFilter',
  'algorithms/interpolate',
  'algorithms/histogram',
  'algorithms/samplePixel',
  'algorithms/gridRemoval',
  'algorithms/segmentFill',
  'algorithms/blobDetect',
  'algorithms/curveFit',
  'algorithms/geometry',
  'algorithms/errorBar',
  'algorithms/errorExtent',
  'algorithms/errorCapture',
  'algorithms/errorBarFind',
  'algorithms/axisTicks',
  'algorithms/colorBar',
  'algorithms/colorScale',
  'algorithms/gridDetect',
  'algorithms/heatmapRead',
  'algorithms/nonlinearFit',
  'algorithms/spiderTrace',
  'algorithms/challengeScore',
  'algorithms/markerShape',
  'algorithms/markerFit',
  'algorithms/categoryExtent',
  'algorithms/hatchJoin',
  'algorithms/ruleJoin',
  'algorithms/barSplit',
  'algorithms/barOutline',
  'core/mathFunctions',
  'core/dateConversion',
  'core/inputParser',
  'core/exportPrecision',
  'core/barInterval',
  'core/measurementValues',
  'core/heatmapLabels',
  'core/axes/logScale',
  'core/connectedPoints',
  'core/heatmapGrid',
  'core/bandedAxis',
  'core/categoryAxis',
];

/**
 * Bridged but not swapped: no TypeScript test exercises it, so nothing has shown the bridge right or wrong.
 * algorithms/detectedBars (its only caller, engine/barDetectRun.ts, is never given detector proposals in a test).
 */
export const UNTESTED = ['algorithms/detectedBars'];

export function rustSwap(modules: readonly string[] = SWAPPED): Plugin {
  const map = new Map(modules.map((m) => [path.join(repo, m) + '.ts', path.join(bridges, path.basename(m) + '.ts')]));
  return {
    name: 'plottracer-rust-swap',
    enforce: 'pre',
    async resolveId(source, importer, options) {
      if (!importer || importer.startsWith(bridges)) return null;
      const resolved = await this.resolve(source, importer, { ...options, skipSelf: true });
      const id = resolved?.id.split('?')[0];
      return id && map.has(id) ? map.get(id)! : null;
    },
  };
}
