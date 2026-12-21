import { describe, it, beforeAll, afterAll, expect } from 'vitest';
import { _electron as electron, type ElectronApplication, type Page } from 'playwright-core';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { ozoneArgs } from './e2eContainment.js';
import { suggestGraphType } from '../../engine/figureType.js';

/**
 * ⚑⚑⚑ DRIVES THE PACKAGED BINARY, NOT THE REPO (v2.4).
 *
 * Every other test in this project asks whether the code agrees with itself.
 * This one asks the only question a `files` rule can be wrong about: **is the
 * thing we shipped complete?**
 *
 * ⚠️ WHY IT HAD TO EXIST. v2.4 stopped packaging 107MB of `node_modules` that
 * nothing could reach - the renderer has no `require` at all (contextIsolation,
 * nodeIntegration off, a `file://` document), and main requires only `electron`,
 * `path`, `fs` and the OCR engine (`tesseract.js` then, `onnxruntime-web` since v2.7). That reasoning is sound and it is still only
 * reasoning: a missing transitive dependency shows up ONLY in the packaged app,
 * ONLY when a feature is used, and every test in the repo would stay green.
 * So the three features whose libraries were dropped get driven for real:
 *
 *   · PDF (pdf.js, and its worker)   - `pdfjs-dist`, 18MB, no longer shipped
 *   · XLSX export (exceljs)          - 7.5MB, no longer shipped, lazy-loaded
 *   · reading a label (onnxruntime-web) - the one package that IS still shipped,
 *                                        as one wasm build and three model files
 *   · the graph-type suggestion (v2.7)  - two more model files, in the same worker
 *   · the chart-element detector (v2.7) - one more, in the same worker
 *
 * ⚑ RUN IT AFTER A PACKAGE BUILD:
 *
 *     npm run ui:dist:linux
 *     ls /tmp/.X11-unix/X99 >/dev/null 2>&1 || {
 *       rm -f /tmp/.X99-lock
 *       nohup Xvfb :99 -screen 0 1600x1000x24 >/tmp/xvfb99.log 2>&1 &
 *     }
 *     env -u WAYLAND_DISPLAY DISPLAY=:99 PLOTTRACER_OZONE_PLATFORM=x11 \
 *       PACKAGED_APP=1 npx vitest run ui/__tests__/packagedApp.e2e.test.ts
 *   (PACKAGED_APP_BINARY=<path to the plottracer binary> drives another build)
 *
 * ⚑ OPT-IN, and it REFUSES rather than skipping when the binary is missing. A
 * test that quietly does nothing is the failure mode this project has already
 * paid for twice: read the first line of a run, and a check that did not run
 * must say so.
 */

const REPO_ROOT = path.resolve(__dirname, '../..');
// PACKAGED_APP_BINARY drives another build (a dev build under dist-ui/v2.8-dev) without replacing the release one
const BINARY = process.env['PACKAGED_APP_BINARY'] ?? path.join(REPO_ROOT, 'dist-ui/linux-unpacked/plottracer');
const RUN = process.env['PACKAGED_APP'] === '1';

let app: ElectronApplication;
let page: Page;

describe.runIf(RUN)('the packaged app is complete', () => {
  beforeAll(async () => {
    if (!fs.existsSync(BINARY)) {
      throw new Error(
        `PACKAGED_APP=1 but there is no packaged app at ${BINARY}. Run \`npm run ui:dist:linux\` first - skipping silently would make this check worthless.`
      );
    }
    app = await electron.launch({
      executablePath: BINARY,
      args: ozoneArgs(),
      timeout: 60000,
      env: { ...process.env, WPD_E2E: '1' },
    });
    page = await app.firstWindow();
    page.on('dialog', (d) => void d.accept());
  }, 120000);

  afterAll(async () => {
    await app?.close();
  });

  const stubOpen = async (filePath: string) => {
    await app.evaluate(({ dialog }, p2) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p2] });
    }, filePath);
  };

  it('renders a PDF page, with pdfjs-dist no longer in the package', async () => {
    await stubOpen(path.join(REPO_ROOT, 'samples/multipage-figures.pdf'));
    await page.getByTestId('open-image-button').click();
    // ⚑ The page LABEL is the observable: it only appears once pdf.js has
    // decoded the document AND its worker has come up, which is the half a
    // missing bundle would break.
    await expect
      .poll(() => page.getByTestId('pdf-page-label').textContent(), { timeout: 60000 })
      .toMatch(/Page 1 \//);
  }, 120000);

  it('writes an XLSX, with exceljs no longer in the package', async () => {
    const out = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'pt-packaged-')), 'export.xlsx');
    await app.evaluate(({ dialog }, p2) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: p2 });
    }, out);
    await stubOpen(path.join(REPO_ROOT, 'samples/bar-tensile-strength.png'));
    await page.getByTestId('open-image-button').click();
    await page.waitForTimeout(1500);
    // A calibrated figure, because an export is of a RECORD - the walk here is
    // the same four clicks ocrLabels.e2e makes, from the same truth file.
    await page.getByTestId('axes-type-trigger').click();
    await page.getByTestId('axes-option-bar').click();
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(300);
    const box = (await page.locator('canvas').first().boundingBox())!;
    const status = await page.getByTestId('view-state').textContent();
    const m = /scale: ([0-9.]+), offset: \(([-0-9.]+), ([-0-9.]+)\)/.exec(status ?? '');
    if (!m) throw new Error(`no view in status line: ${status}`);
    const [scale, ox, oy] = [Number(m[1]), Number(m[2]), Number(m[3])];
    const clickAt = async (px: number, py: number) => {
      await page.mouse.click(box.x + px * scale + ox, box.y + py * scale + oy);
      await page.waitForTimeout(140);
    };
    const confirm = async (v: string) => {
      await page.mouse.move(5, 5);
      await page.waitForTimeout(150);
      await page.locator('[data-testid="data-value-input"]').fill(v, { timeout: 8000, force: true });
      await page.locator('[data-testid="confirm-data-value"]').click({ timeout: 8000, force: true });
      await page.waitForTimeout(160);
    };
    // the data area first, as the calibration card asks (v2.7): a drag round the plot. Missing here since v2.7, so the
    // value box never opened and this test timed out (found 2026-11-06, driving the package after the detector change)
    {
      await page.mouse.move(box.x + 77.53 * scale + ox, box.y + 39.33 * scale + oy);
      await page.mouse.down();
      await page.mouse.move(box.x + 874.05 * scale + ox, box.y + 660.28 * scale + oy, { steps: 5 });
      await page.mouse.up();
      await page.waitForTimeout(150);
    }
    await clickAt(77.53, 660.28);
    await confirm('0');
    await clickAt(77.53, 39.33);
    await confirm('450');
    await clickAt(154.0, 660.28);
    await clickAt(809.0, 660.28);
    await confirm('6');
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(600);

    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-xlsx').click();
    // ⚑ The FILE, not a toast. exceljs is lazy-loaded, so nothing before the
    // bytes are on disk proves the chunk resolved.
    await expect.poll(() => fs.existsSync(out), { timeout: 60000 }).toBe(true);
    // A real workbook, not a zero-byte file left by a failed writer.
    expect(fs.statSync(out).size).toBeGreaterThan(1000);
  }, 120000);

  it('reads a category label, from a tree with one wasm build and no Tesseract files', async () => {
    // ⚑ Case 10 of docs/v2.7-paddle-ocr.md: the reader that answers is the new one, and the old
    // one is gone from the package rather than merely unused.
    const app = path.join(path.dirname(BINARY), 'resources/app');
    expect(fs.readdirSync(path.join(app, 'node_modules')).filter((d) => /tesseract/i.test(d))).toEqual([]);
    for (const f of ['det.onnx', 'rec.onnx', 'rec-chars.json']) {
      expect(fs.existsSync(path.join(app, 'ui/ocr-model', f)), `ui/ocr-model/${f} is missing from the package`).toBe(true);
    }
    // ⚑ Straight at the OCR boundary rather than through the whole calibration
    // walk: what is in question here is whether the packaged tree can LOAD its
    // engine, and the gesture that reaches it is covered in ocrLabels.e2e.
    const png = fs
      .readFileSync(path.join(REPO_ROOT, 'engine/__tests__/fixtures/ocr/label-flax.png'))
      .toString('base64');
    const answer = await page.evaluate(
      (b64) => (window as unknown as { electronAPI: { readText: (s: string) => Promise<{ text?: string; confidence?: number; error?: string }> } }).electronAPI.readText(b64),
      png
    );
    expect(answer.error, 'the packaged app could not start its OCR engine').toBeUndefined();
    expect(answer.text?.trim()).toBe('Flax');
  }, 120000);

  it('suggests a graph type, with both classifier models and Docling\'s licence in the package (v2.7)', async () => {
    const app = path.join(path.dirname(BINARY), 'resources/app');
    for (const f of ['own.onnx', 'docling.onnx', 'LICENSE', 'NOTICE']) {
      expect(fs.existsSync(path.join(app, 'ui/figtype-model', f)), `ui/figtype-model/${f} is missing from the package`).toBe(true);
    }
    // Straight at the worker boundary, as for OCR above.
    const png = fs.readFileSync(path.join(REPO_ROOT, 'samples/bar-tensile-strength.png')).toString('base64');
    const answer = await page.evaluate(
      (b64) => (window as unknown as { electronAPI: { classifyFigure: (s: string) => Promise<{ own?: number[]; docling?: number[]; error?: string }> } }).electronAPI.classifyFigure(b64),
      png
    );
    expect(answer.error, 'the packaged app could not run the graph-type models').toBeUndefined();
    expect(suggestGraphType(answer.own!, answer.docling!).type).toBe('bar');
  }, 120000);

  it('finds a chart\'s plot area and tick labels with RF-DETR, its model in the package and ChartDete\'s pack not (v2.7)', async () => {
    const app = path.join(path.dirname(BINARY), 'resources/app');
    expect(fs.existsSync(path.join(app, 'ui/figdet-model/detector.onnx')), 'ui/figdet-model/detector.onnx is missing from the package').toBe(true);
    expect(fs.existsSync(path.join(app, 'ui/figdet-model/chartdete')), 'ChartDete\'s pack is in the package, which no user path reaches').toBe(false);
    const png = fs.readFileSync(path.join(REPO_ROOT, 'samples/xy-stress-strain.png')).toString('base64');
    const answer = await page.evaluate(
      (b64) => (window as unknown as { electronAPI: { detectChartElements: (s: string) => Promise<{ detections?: { cls: string; score: number }[]; detector?: string; error?: string }> } }).electronAPI.detectChartElements(b64),
      png
    );
    expect(answer.error, 'the packaged app could not run the detector').toBeUndefined();
    // ⚑ WHICH detector answered: ChartDete would find a plot area too, so the case says RF-DETR, the app's detector
    // since 2026-11-06 (ui/electron-ocr-worker.cjs)
    expect(answer.detector, 'the answer came from another detector').toBe('rfdetr');
    const sure = (answer.detections ?? []).filter((d) => d.score >= 0.5);
    expect(sure.some((d) => d.cls === 'plot_area')).toBe(true);
    expect(sure.filter((d) => d.cls === 'x_tick_label').length).toBeGreaterThanOrEqual(5);
  }, 120000);

  it('runs the detector on the native runtime, its library in the package and the CUDA providers not (v2.9)', async () => {
    // ⚑ ui/electron-ort.cjs falls back to wasm when onnxruntime-node does not load, so a dropped native file would
    // cost speed with every answer still right; only this says which runtime the BUILT app actually used.
    const app = path.join(path.dirname(BINARY), 'resources/app');
    const bin = path.join(app, 'node_modules/onnxruntime-node/bin/napi-v6', process.platform, process.arch);
    expect(fs.existsSync(path.join(bin, 'onnxruntime_binding.node')), `${bin}/onnxruntime_binding.node is missing from the package`).toBe(true);
    expect(fs.existsSync(path.join(bin, 'libonnxruntime_providers_cuda.so')), 'the CUDA provider (285MB) is in the package').toBe(false);
    const png = fs.readFileSync(path.join(REPO_ROOT, 'samples/xy-stress-strain.png')).toString('base64');
    const answer = await page.evaluate(
      (b64) => (window as unknown as { electronAPI: { detectChartElements: (s: string) => Promise<{ runtime?: string; error?: string }> } }).electronAPI.detectChartElements(b64),
      png
    );
    expect(answer.error, 'the packaged app could not run the detector').toBeUndefined();
    expect(answer.runtime ?? '', 'the detector ran on wasm: the native runtime did not load from the package').toMatch(/^native-/);
  }, 120000);

  it('sees each bar of a hatched figure whole, with the detector in the package (v2.7)', async () => {
    // the bars path at the worker boundary (ui/electron-ocr-worker.cjs, `options.bars`): only bar boxes come back
    const png = fs.readFileSync(path.join(REPO_ROOT, 'samples/bar-hatched-extraction-yield.png')).toString('base64');
    const answer = await page.evaluate(
      (b64) => (window as unknown as { electronAPI: { detectChartElements: (s: string, o?: { bars?: boolean }) => Promise<{ detections?: { cls: string; score: number }[]; detector?: string; error?: string }> } }).electronAPI.detectChartElements(b64, { bars: true }),
      png
    );
    expect(answer.error, 'the packaged app could not run the detector').toBeUndefined();
    expect(answer.detector).toBe('rfdetr');
    const sure = (answer.detections ?? []).filter((d) => d.score >= 0.5);
    expect(sure.length, JSON.stringify(answer.detections?.slice(0, 5))).toBeGreaterThan(0);
    expect(sure.every((d) => d.cls === 'bar')).toBe(true);
  }, 120000);

  it('finds lines, with the Find lines worker inlined into the packaged page', async () => {
    // ⚑ v2.6 audit B7 moved Find lines into a web worker, inlined as a blob so
    // the package needs no file of its own - this is the only place that proves
    // the BUILT app can start it. The observable is the card's own summary.
    const t = JSON.parse(fs.readFileSync(path.join(REPO_ROOT, 'samples/contour-potential-energy.truth.json'), 'utf8'));
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('example-contour').click();
    await page.waitForTimeout(1500);
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(300);
    const box = (await page.locator('canvas').first().boundingBox())!;
    const status = await page.getByTestId('view-state').textContent();
    const m = /scale: ([0-9.]+), offset: \(([-0-9.]+), ([-0-9.]+)\)/.exec(status ?? '');
    if (!m) throw new Error(`no view in status line: ${status}`);
    const [scale, ox, oy] = [Number(m[1]), Number(m[2]), Number(m[3])];
    const clickAt = async (px: number, py: number) => {
      await page.mouse.click(box.x + px * scale + ox, box.y + py * scale + oy);
      await page.waitForTimeout(140);
    };
    const confirm = async (v: string) => {
      await page.mouse.move(5, 5);
      await page.waitForTimeout(150);
      await page.locator('[data-testid="data-value-input"]').fill(v, { timeout: 8000, force: true });
      await page.locator('[data-testid="confirm-data-value"]').click({ timeout: 8000, force: true });
      await page.waitForTimeout(160);
    };
    const a = t.calibration.anchors;
    // the data area first, as the calibration card asks (v2.7): a drag round the plot. Missing here since v2.7, so the
    // value box never opened and this test timed out (found 2026-11-06, driving the package after the detector change)
    {
      await page.mouse.move(box.x + a.x1.px * scale + ox, box.y + a.y2.py * scale + oy);
      await page.mouse.down();
      await page.mouse.move(box.x + a.x2.px * scale + ox, box.y + a.x1.py * scale + oy, { steps: 5 });
      await page.mouse.up();
      await page.waitForTimeout(150);
    }
    await clickAt(a.x1.px, a.x1.py);
    await confirm(String(a.x1.value));
    await clickAt(a.x2.px, a.x2.py);
    await confirm(String(a.x2.value));
    await confirm(String(a.y1.value));
    await clickAt(a.y2.px, a.y2.py);
    await confirm(String(a.y2.value));
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(600);
    if ((await page.getByTestId('data-extraction-card').count()) === 0) await page.getByTestId('mode-data-extraction').click();
    await page.getByTestId('extract-tool-find-lines').click();
    await page.getByTestId('color-trace-color').fill('#222222');
    await page.getByTestId('find-lines-run').click();
    await expect
      .poll(() => page.getByTestId('find-lines-summary').textContent().catch(() => ''), { timeout: 120000 })
      .toMatch(/7 lines found/);
  }, 180000);

  it('serves agents over MCP, from the main-process file the package ships (v2.7)', async () => {
    // ⚑ Its own profile, so the check never switches agents on in the profile
    // of the person running it.
    const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'pt-packaged-agents-'));
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'pt-packaged-figures-'));
    fs.copyFileSync(path.join(__dirname, '..', '..', 'samples', 'xy-stress-strain.png'), path.join(folder, 'fig.png'));
    fs.writeFileSync(path.join(profile, 'settings.json'), JSON.stringify({ agentsEnabled: true, agentFolder: folder }));
    const agentApp = await electron.launch({
      executablePath: BINARY,
      args: [...ozoneArgs(), `--user-data-dir=${profile}`],
      timeout: 60000,
      env: { ...process.env, WPD_E2E: '1', PLOTTRACER_MCP_PORT: '47897' },
    });
    try {
      await agentApp.firstWindow();
      const tokenFile = path.join(profile, 'agent-token');
      await expect.poll(() => fs.existsSync(tokenFile), { timeout: 20000 }).toBe(true);
      const token = fs.readFileSync(tokenFile, 'utf8').trim();
      const post = (body: unknown, session?: string) =>
        fetch('http://127.0.0.1:47897/mcp', {
          method: 'POST',
          headers: { 'content-type': 'application/json', accept: 'application/json, text/event-stream', authorization: `Bearer ${token}`, ...(session ? { 'mcp-session-id': session } : {}) },
          body: JSON.stringify(body),
          signal: AbortSignal.timeout(15000),
        });
      const init = await post({ jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', clientInfo: { name: 'packaged-check' } } });
      expect(init.status).toBe(200);
      const session = init.headers.get('mcp-session-id')!;
      // an agent told "still starting" tries again, and so does this check
      const getState = async () =>
        ((await (await post({ jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name: 'get_state', arguments: {} } }, session)).json()) as {
          result: { content: { text: string }[] };
        }).result.content[0]?.text ?? '';
      await expect.poll(getState, { timeout: 30000, interval: 500 }).not.toMatch(/still starting/);
      const state = { result: { content: [{ text: await getState() }] } };
      expect(state.result.content[0]?.text).toMatch(/No figure is open/);
      // phase 2 (M6): the folder is read, and a figure opened, by the shipped main process
      const callTool = async (name: string, args: unknown) =>
        ((await (await post({ jsonrpc: '2.0', id: 3, method: 'tools/call', params: { name, arguments: args } }, session)).json()) as {
          result: { content: { text: string }[] };
        }).result.content.map((c) => c.text).join('\n');
      expect(await callTool('list_folder', {})).toContain('fig.png');
      expect(await callTool('open_figure', { path: 'fig.png' })).toMatch(/Opened fig\.png \(\d+ × \d+ pixels\)/);
    } finally {
      await agentApp.close();
      fs.rmSync(profile, { recursive: true, force: true });
      fs.rmSync(folder, { recursive: true, force: true });
    }
  }, 120000);

  it('leaves no language data in the install directory', async () => {
    // ⚠️ The default writes `eng.traineddata` to the working directory, which for
    // an installed app is root-owned. Asserted HERE as well as in the unit test,
    // because this is the only place the working directory is the real one.
    expect(fs.existsSync(path.join(path.dirname(BINARY), 'eng.traineddata'))).toBe(false);
    expect(fs.existsSync(path.join(path.dirname(BINARY), 'resources/app/eng.traineddata'))).toBe(
      false
    );
  });
});
