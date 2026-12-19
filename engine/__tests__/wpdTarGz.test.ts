import { describe, it, expect } from 'vitest';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { gzipSync } from 'fflate';
import { identifyProject, importDialogExtensions } from '../importRegistry.js';
import { readWpdArchive } from '../wpdImport.js';

/**
 * ⚑⚑ WEBPLOTDIGITIZER SAVES ITS PROJECTS GZIPPED, and has since upstream c773f1e5 (2026-07-27): "Download Project
 * File (.tar.gz)", with a plain .tar only in browsers without the Compression Streams API. tarRead.ts said a
 * .tar.gz would not open because "WPD writes plain uncompressed tar", so every project saved by a current WPD was
 * refused as a file PlotTracer does not recognise (Tenet 6: we read other tools' files faithfully).
 */
const REPO = path.resolve(__dirname, '../..');

function wpdProject(compress: boolean): Uint8Array {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-wpdgz-'));
  const proj = path.join(dir, 'project');
  fs.mkdirSync(proj);
  fs.copyFileSync(path.join(REPO, 'engine/__tests__/fixtures/wpd/wpd4.json'), path.join(proj, 'wpd.json'));
  fs.writeFileSync(path.join(proj, 'info.json'), '{"version":[4,0],"json":"wpd.json","images":["figure.png"]}');
  fs.copyFileSync(path.join(REPO, 'samples/errorbar-tensile-cure.png'), path.join(proj, 'figure.png'));
  execFileSync('tar', [compress ? '-czf' : '-cf', 'p', 'project/'], { cwd: dir });
  const bytes = new Uint8Array(fs.readFileSync(path.join(dir, 'p')));
  fs.rmSync(dir, { recursive: true, force: true });
  return bytes;
}

describe('a WebPlotDigitizer project saved as .tar.gz', () => {
  it('is recognised as a WebPlotDigitizer project', () => {
    expect(identifyProject(wpdProject(true))?.id).toBe('wpd');
  });

  it('opens with the same figures, datasets and image as the same project saved as .tar', () => {
    const gz = readWpdArchive(wpdProject(true));
    const tar = readWpdArchive(wpdProject(false));
    if ('error' in gz) throw new Error(gz.error);
    if ('error' in tar) throw new Error(tar.error);
    expect(gz.wpdJson).toEqual(tar.wpdJson);
    expect(gz.images.map((i) => [i.name, i.bytes.length])).toEqual(tar.images.map((i) => [i.name, i.bytes.length]));
  });

  it('can be picked in the open dialog by its .gz or .tgz name', () => {
    expect(importDialogExtensions()).toEqual(expect.arrayContaining(['tar', 'gz', 'tgz']));
  });

  it('a gzipped file that is not a tar is not taken for a WebPlotDigitizer project', () => {
    expect(identifyProject(gzipSync(new TextEncoder().encode('not a tar at all')))?.id).not.toBe('wpd');
  });

  it('a damaged gzip is refused with a reason, never a throw', () => {
    const bytes = wpdProject(true).slice(0, 200);
    expect(() => identifyProject(bytes)).not.toThrow();
    const r = readWpdArchive(bytes);
    expect('error' in r).toBe(true);
  });
});

describe('a gzip is inflated within a budget, as a zip is (zipRead.ts)', () => {
  it('a gzip expanding past its budget is refused rather than inflated whole', async () => {
    const { gunzipBounded } = await import('../projectContainer.js');
    const { ZipTooLargeError } = await import('../zipRead.js');
    const bomb = gzipSync(new Uint8Array(4 * 1024 * 1024)); // 4 MB of zeros, a few kB packed
    expect(() => gunzipBounded(bomb, 1024 * 1024, 'refuseOver')).toThrow(ZipTooLargeError);
  });

  it('the sniffer inflates only what it needs to see the first tar header', async () => {
    const { gunzipBounded } = await import('../projectContainer.js');
    const big = gzipSync(new Uint8Array(4 * 1024 * 1024));
    expect(gunzipBounded(big, 512, 'stopAt').length).toBeLessThan(1024 * 1024);
  });
});
