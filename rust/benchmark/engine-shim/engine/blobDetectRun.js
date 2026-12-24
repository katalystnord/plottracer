import { ask } from '../calls.js';
export const runBlobDetect = (data, w, h, target, tolerance, mode, region, opts) => ask('blobs', data, { target, tolerance, region, opts });
