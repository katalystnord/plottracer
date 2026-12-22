/**
 * core/heatmapLabels.ts with its work done by plottracer-core (model::heatmap_labels). Same exports; the rustSwap
 * plugin puts this file in the module's place.
 */
import * as w from './wasm';

export function parseLabelList(text: string): string[] {
  return w.parseLabelList(text);
}

export function formatLabelList(labels: readonly string[]): string {
  return w.formatLabelList([...labels]);
}

export function labelAt(labels: readonly string[], index: number): string {
  return w.labelAt([...labels], index);
}

export function reindexLabels(labels: readonly string[], cellCount: number, reversed: boolean): string[] {
  return w.reindexLabels([...labels], cellCount, reversed);
}

export function labelCoverage(labels: readonly string[], cellCount: number): string {
  return w.labelCoverage([...labels], cellCount);
}
