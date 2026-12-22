// What utif2 makes of a TIFF's pages in today's app (ui/src/tiffRender.ts). The files in rust/golden/data/tiff were
// written with Pillow, one for each way of storing a picture. Replayed by rust/crates/plottracer-pdf/tests/golden_tiff.rs.
import { it } from 'vitest';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import * as UTIF from 'utif2';

// utif2 looks here for a color converter the app does not load
(globalThis as { window?: object }).window = {};
const dir = path.resolve(__dirname, '../data/tiff');

it('tiff pages', () => {
  const cases = readdirSync(dir).filter((f) => f.endsWith('.tif')).sort().map((file) => {
    const buffer = new Uint8Array(readFileSync(path.join(dir, file))).slice().buffer;
    const pages = UTIF.decode(buffer).map((ifd) => {
      try {
        UTIF.decodeImage(buffer, ifd);
        return { width: ifd.width, height: ifd.height, rgba: Buffer.from(UTIF.toRGBA8(ifd)).toString('base64') };
      } catch (e) {
        return { refused: String(e) };
      }
    });
    return { file, pages };
  });
  writeFileSync(path.resolve(dir, '../tiff.json'), JSON.stringify({ cases }));
});
