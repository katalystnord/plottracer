/**
 * algorithms/ruleJoin.ts with its work done by plottracer-core (algorithms::rule_join). Same exports and types;
 * the rustSwap plugin puts this file in the module's place.
 */
import type { Blob } from '../../../algorithms/blobDetect';
import type { SeveringRule } from '../../../algorithms/ruleJoin';
import { blobsIn, blobsOut, withOriginals } from './marshal';
import * as w from './wasm';

export type { SeveringRule } from '../../../algorithms/ruleJoin';

export function joinAcrossRule(blobs: readonly Blob[], categoryAxis: 'x' | 'y', rule: SeveringRule): { blobs: Blob[]; joined: number } {
  const { meta, members } = blobsIn(blobs);
  const r = w.joinAcrossRule(meta, members, categoryAxis, rule.atPixel, rule.tolerancePx);
  const joined = r.joined;
  return { blobs: withOriginals(blobsOut(r), blobs), joined };
}
