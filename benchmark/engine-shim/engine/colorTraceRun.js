import { ask } from '../calls.js';
export const runColorTrace = (data, w, h, target, tolerance, mode, region) => ask('trace', data, { target, tolerance, region });
