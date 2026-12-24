import { ask } from '../calls.js';
export const runBarDetect = (data, w, h, target, tolerance, mode, region, opts, categories, baseline) => ask('bars', data, { target, tolerance, region, opts, categories, baseline });
