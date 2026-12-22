/**
 * algorithms/categoryExtent.ts with its work done by plottracer-core (algorithms::category_extent). Same exports
 * and types; the rustSwap plugin puts this file in the module's place.
 */
import type { Blob } from '../../../algorithms/blobDetect';
import type { CategoryAxis } from '../../../algorithms/categoryExtent';
import { blobsIn } from './marshal';
import * as w from './wasm';

export type { CategoryAxis } from '../../../algorithms/categoryExtent';
export { SAME_CATEGORY_OVERLAP } from '../../../algorithms/categoryExtent';

const reader = (axis: CategoryAxis, which: number) => (b: Blob): number => {
  const { meta, members } = blobsIn([b]);
  return w.extentRead(axis, which, meta, members);
};

export function extentReaders(categoryAxis: CategoryAxis): {
  valueLo: (b: Blob) => number;
  valueHi: (b: Blob) => number;
  catLo: (b: Blob) => number;
  catHi: (b: Blob) => number;
} {
  return {
    valueLo: reader(categoryAxis, 0),
    valueHi: reader(categoryAxis, 1),
    catLo: reader(categoryAxis, 2),
    catHi: reader(categoryAxis, 3),
  };
}

export function sameCategoryExtent(a: Blob, b: Blob, categoryAxis: CategoryAxis): boolean {
  const { meta, members } = blobsIn([a, b]);
  return w.sameCategoryExtent(meta, members, categoryAxis);
}
