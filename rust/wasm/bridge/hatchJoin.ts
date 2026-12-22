/**
 * algorithms/hatchJoin.ts with its work done by plottracer-core (algorithms::hatch_join). Same exports and types;
 * the rustSwap plugin puts this file in the module's place.
 */
import type { Blob } from '../../../algorithms/blobDetect';
import type { HatchJoinResult } from '../../../algorithms/hatchJoin';
import { blobsIn, blobsOut, withOriginals } from './marshal';
import * as w from './wasm';

export type { HatchJoinResult } from '../../../algorithms/hatchJoin';
export { MAX_HATCH_GAP_PX, MIN_HATCH_PIECES } from '../../../algorithms/hatchJoin';

export function joinAcrossHatch(blobs: readonly Blob[], categoryAxis: 'x' | 'y', dividers?: readonly number[]): HatchJoinResult {
  const { meta, members } = blobsIn(blobs);
  const r = w.joinAcrossHatch(meta, members, categoryAxis, dividers ? Float64Array.from(dividers) : undefined);
  const joined = r.joined;
  return { blobs: withOriginals(blobsOut(r), blobs), joined };
}
