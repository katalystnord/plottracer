/**
 * Committed Electron + Playwright regression suite for the ui/ Workspace
 * (checkpoint 14, see CLAUDE.md), driven through playwright-core's
 * _electron and launched via vitest. This file replaces the throwaway,
 * write-it-then-delete-it verification scripts used ad hoc for
 * checkpoints 11-13, so the interaction-level regressions those scripts
 * caught (most notably the shared-origin click-swallowing bug found
 * while verifying checkpoint 12) stay caught automatically on every
 * future change instead of only when someone remembers to write a new
 * script.
 *
 * Uses vitest's own `expect` throughout (not @playwright/test's, which
 * isn't a dependency here) -- assertions read locator text via
 * `.textContent()`/`.waitFor()` and compare with plain vitest matchers.
 *
 * Requires `ui/dist/` to exist (see package.json's "pretest" hook,
 * which runs `npm run ui:build` before `vitest run`) since this drives
 * the built static app via ui/electron-dev.cjs --built, not the Vite
 * dev server.
 */
import { describe, it, expect, beforeEach, afterEach } from 'vitest';
import { DEFAULT_PANEL_WIDTH } from '../src/panelWidth.js';
import { _electron as electron, type ElectronApplication, type Page } from 'playwright-core';
import path from 'node:path';
import fs from 'node:fs';
import os from 'node:os';
// Checkpoint 25 (project save/load, see CLAUDE.md) -- these are plain,
// framework-agnostic TS modules with no DOM dependency, so the fixture
// helpers below build a real project file directly in this Node-side test
// process (the same engine code the app itself runs), rather than hand-
// typing project JSON by hand or driving a full calibration through the
// browser just to produce a file to open.
import { CalibrationSession, XY_AXES_CONFIG, SPIDER_AXES_CONFIG, PIE_AXES_CONFIG, BAR_AXES_CONFIG } from '../../engine/calibrationSession.js';
import { serializeProject } from '../../engine/projectFile.js';
import { ALL_AXES_TYPE_CONFIGS } from '../../engine/axesTypeConfigs.js';
import { unzipSync, strFromU8 } from 'fflate';

import { ozoneArgs } from './e2eContainment.js';
import { freshProfile } from './e2eProfile.js';
import { endFailureRecord, startFailureRecord } from './e2eFailureRecord.js';

const REPO_ROOT = path.resolve(__dirname, '../..');

// ⚑ CONTAINMENT - where this run's windows go, decided in ONE place for all
// three Electron e2e files (`./e2eContainment.ts`, which holds the reasoning:
// why it must be a launch ARGUMENT, the three things that look like containment
// and are not, and why an undeclared run now REFUSES instead of launching).
// ⚑ Called AT the launch, not at module scope: a refusal fires at the gesture it
// refuses, so a harness that never launches never refuses.

/**
 * A THROWAWAY PROFILE FOR THE RUN.
 *
 * ⚑⚑ THE SUITE HAD NO PROFILE OF ITS OWN, so it ran against the developer's
 * REAL PlotTracer user-data directory. Two live consequences: the run WROTE
 * into his installed app's storage, and anything the app persists survived from
 * one run to the next - a shared mutable fixture nobody declared.
 *
 * ⚑ The sidebar test found it the expensive way. It asserts the panel opens at
 * its DEFAULT width, then drags the handle to ~563px - which v2.2 made
 * PERSISTENT. So it passed on the first run, stored the width it had just
 * dragged to, and failed on every run after, with no code change in between.
 * A green board went red by itself, which is the worst way to learn this.
 *
 * ⚑ The rule: a test that only passes on a clean profile must be GIVEN a clean
 * profile. Hoping for one makes every future persisted setting - recent files,
 * window geometry, whatever v2.3 adds - a landmine for whichever test runs
 * second. Fixed at the launch, not in the one test that happened to trip it.
 */
/**
 * ⚑ The sweep and the mkdtemp live in `./e2eProfile.ts`, which holds the
 * reasoning: why it is swept at START rather than at exit, and why the clock is
 * an ARGUMENT - this block leaked twice, the second time because it read /tmp's
 * mtime instead of the time, which no test could reach while it was a
 * module-scope side effect here.
 */
const E2E_USER_DATA = freshProfile();
// The agent server's port for this run (v2.7): never the one a PlotTracer the
// developer has open might be using.
process.env.PLOTTRACER_MCP_PORT ??= '47899';


/** The bundled spider example's published ground truth - anchors in IMAGE pixels,
 * plus the values each series states. Read here so the spider trace can be checked
 * against the figure the app itself ships, not against geometry a test invented. */
/** The bundled pie family's published ground truth (v1.6) - read here so the app can
 * be driven against the SAME numbers the figures were rendered from, rather than
 * against geometry a test invented for itself. */
const PIE_TRUTHS = ['pie-filler-composition', 'pie-exploded-market-share', 'donut-donut-flavours', 'pie-tilted-market-segments'].map(
  (name) => ({
    name,
    truth: JSON.parse(fs.readFileSync(path.join(REPO_ROOT, `samples/${name}.truth.json`), 'utf8')) as {
      total: number; sweep: number; tilted?: boolean;
      calibration: { anchors: { outline: { px: number; py: number }[] }; slices: { apex: { px: number; py: number }; startEdge: { px: number; py: number }; endEdge: { px: number; py: number }; exploded: boolean }[] };
      series: { points: { category: string; value: number }[] }[];
    },
  })
);

const spiderTruth = JSON.parse(
  fs.readFileSync(path.join(REPO_ROOT, 'samples/spider-material-profile.truth.json'), 'utf8')
) as {
  axes: { axis: number; name: string; centre: number; max: number }[];
  calibration: { anchors: Record<string, { px: number; py: number }> };
  series: { name: string; points: { axis: number; name: string; value: number }[] }[];
};

/** The bundled bar example's published ground truth (v2.0 Phase 7) -- read here
 * so the bounding-box auto-extract can be checked against the SAME figure and
 * values it was rendered from, not against geometry a test invented. */
const barTruth = JSON.parse(
  fs.readFileSync(path.join(REPO_ROOT, 'samples/bar-tensile-strength.truth.json'), 'utf8')
) as {
  axes: { y: { min: number; max: number } };
  calibration: {
    anchors: {
      p1: { px: number; py: number; value: number };
      p2: { px: number; py: number; value: number };
      // ⚑ The CATEGORY axis's two ends, measured off the figure (v2.3). The first
      // carries no value; the second carries how many categories the figure draws.
      c1: { px: number; py: number };
      c2: { px: number; py: number; value: number };
    };
  };
  series: { points: { category: string; value: number }[] }[];
};

// Checkpoint 94: a saved project is a `.zip` container. Read its project.json
// back for the shape assertions the JSON-blob format used to allow directly.
function readSavedProjectJson(zipPath: string): Record<string, unknown> {
  const entries = unzipSync(fs.readFileSync(zipPath));
  return JSON.parse(strFromU8(entries['project.json']!));
}

// A minimal, valid multi-page PDF built in-process for the PDF e2e (checkpoint
// 96) -- avoids committing a binary fixture and keeps the structure visible.
// Each page is 200x100pt with a filled black square at a page-specific x, so
// the pages render to distinct rasters. Byte offsets are computed so the xref
// table is correct (not relying on pdf.js's recovery).
/** A TIFF of plain gray pages, each [width, height]. */
function tiffOfPages(pages: [number, number][]): Buffer {
  const parts: Buffer[] = [Buffer.from([0x49, 0x49, 42, 0, 8, 0, 0, 0])];
  let at = 8;
  pages.forEach(([w, h], i) => {
    const tags = [[256, w], [257, h], [258, 8], [259, 1], [262, 1], [273, 0], [277, 1], [278, h], [279, w * h]] as [number, number][];
    const size = 2 + 12 * tags.length + 4;
    tags[5]![1] = at + size;
    const ifd = Buffer.alloc(size);
    ifd.writeUInt16LE(tags.length, 0);
    tags.forEach(([tag, value], k) => {
      ifd.writeUInt16LE(tag, 2 + 12 * k);
      ifd.writeUInt16LE(4, 4 + 12 * k);
      ifd.writeUInt32LE(1, 6 + 12 * k);
      ifd.writeUInt32LE(value, 10 + 12 * k);
    });
    at += size + w * h;
    ifd.writeUInt32LE(i + 1 < pages.length ? at : 0, size - 4);
    parts.push(ifd, Buffer.alloc(w * h, 200));
  });
  return Buffer.concat(parts);
}

function makePdf(pageCount: number): Buffer {
  const parts: string[] = [];
  let pos = 0;
  const offsets: number[] = [];
  const push = (s: string) => {
    parts.push(s);
    pos += Buffer.byteLength(s, 'latin1');
  };
  const obj = (id: number, body: string) => {
    offsets[id] = pos;
    push(`${id} 0 obj\n${body}\nendobj\n`);
  };

  push('%PDF-1.4\n');
  const pageIds = Array.from({ length: pageCount }, (_, i) => 3 + i);
  const contentIds = Array.from({ length: pageCount }, (_, i) => 3 + pageCount + i);
  obj(1, '<< /Type /Catalog /Pages 2 0 R >>');
  obj(2, `<< /Type /Pages /Kids [${pageIds.map((id) => `${id} 0 R`).join(' ')}] /Count ${pageCount} >>`);
  pageIds.forEach((id, i) =>
    obj(id, `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents ${contentIds[i]} 0 R >>`)
  );
  contentIds.forEach((id, i) => {
    const stream = `0 0 0 rg ${20 + i * 40} 20 40 40 re f`;
    obj(id, `<< /Length ${Buffer.byteLength(stream, 'latin1')} >>\nstream\n${stream}\nendstream`);
  });
  const size = 3 + 2 * pageCount; // obj 0 (free) + objects 1..(2 + 2*pageCount)
  const xrefStart = pos;
  let xref = `xref\n0 ${size}\n0000000000 65535 f \n`;
  for (let i = 1; i < size; i++) xref += `${String(offsets[i]).padStart(10, '0')} 00000 n \n`;
  push(xref);
  push(`trailer\n<< /Size ${size} /Root 1 0 R >>\nstartxref\n${xrefStart}\n%%EOF\n`);
  return Buffer.from(parts.join(''), 'latin1');
}
const SAMPLE_IMAGE = path.join(REPO_ROOT, 'samples/xy-stress-strain.png');
// The heatmap fixture, which ships the values it was drawn from - so the e2e
// can check the numbers the app puts on screen against the figure's own truth
// rather than against itself (engine/__tests__/fixtures/colorbars/).
const HEATMAP_IMAGE = path.join(REPO_ROOT, 'engine/__tests__/fixtures/colorbars/heatmap-viridis.png');
const HEATMAP_TRUTH = path.join(REPO_ROOT, 'engine/__tests__/fixtures/colorbars/truth.json');
// A 2-page LZW TIFF (B7) - historic scans are commonly (multipage) TIFF.
const MULTIPAGE_TIFF = path.join(REPO_ROOT, 'ui/__tests__/fixtures/multipage.tiff');

let app: ElectronApplication;
let page: Page;
let canvasBox: { x: number; y: number; width: number; height: number };
// Messages of any confirm()/alert() dialogs raised during the current test --
// the unsaved-work guard (checkpoint 37) is auto-accepted by the beforeEach
// handler, and tests that care assert the prompt actually fired via this.
let dialogMessages: string[] = [];

// Launches a fresh Electron instance per test rather than one shared
// instance for all tests. This is the fix for bug #1 in
// project_e2e_suite_known_issues.md (an intermittent full-suite-only
// hang on the Polar calibration test) -- confirmed by 3 consecutive
// clean 158/158 runs after switching, with bug #2 (the pan test's
// test-ordering fragility) already fixed separately so it no longer
// masks/interferes with this. Slower (~70s vs ~50s) but reliable.
beforeEach(async () => {
  app = await electron.launch({
    args: [...ozoneArgs(), `--user-data-dir=${E2E_USER_DATA}`, path.join(REPO_ROOT, 'ui/electron-dev.cjs'), '--built'],
    cwd: REPO_ROOT,
    timeout: 30000,
    // WPD_E2E skips the dev DevTools, which -- docked to the side -- otherwise
    // steal ~555px of viewport width, shrinking the canvas-dominant layout's
    // canvas below what the tests' click coordinates need (checkpoint 39).
    env: { ...process.env, WPD_E2E: '1' },
  });
  page = await app.firstWindow();

  // Auto-accept the unsaved-work confirm() (checkpoint 37): switching axes type
  // or opening a new image/project while there are unsaved points now prompts
  // before discarding. Playwright dismisses (cancels) unhandled dialogs by
  // default, which would silently block those actions mid-test; accepting is
  // the equivalent of a user clicking "Ok". Tests that specifically assert the
  // prompt fires attach their own recording listener on top of this.
  dialogMessages = [];
  page.on('dialog', (dialog) => {
    dialogMessages.push(dialog.message());
    void dialog.accept();
  });

  // Size the window generously so even the widest test coordinate (the P2
  // drag to x=1300) lands on the canvas (checkpoint 39). With DevTools no
  // longer stealing viewport width, setContentSize takes reliably. 1780
  // content width leaves a ~1410px canvas (1780 - ~50px rail - 320px sidebar).
  // Done before the first interaction, so the resize just re-fits.
  await app.evaluate(async ({ BrowserWindow }) => {
    const w = BrowserWindow.getAllWindows()[0];
    if (!w) return;
    w.setContentSize(1780, 1000);
    await new Promise((resolve) => setTimeout(resolve, 200));
  });

  // Stub the native open-dialog in the main process to always return our
  // sample image, same technique used manually since checkpoint 7.
  await app.evaluate(({ dialog }, samplePath) => {
    dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [samplePath] });
  }, SAMPLE_IMAGE);
  await startFailureRecord(app, page);
}, 30000);

afterEach(async ({ task }) => {
  await endFailureRecord(app, page, task.name, task.result?.state === 'fail');
  await app.close();
});

/**
 * Reloads the sample image (resets pan/zoom to the initial fit) and
 * selects the given axes type (which replaces the session with a fresh
 * one -- see engine/calibrationSession.ts). Run at the start of every
 * test so each is independent without needing a fresh Electron launch.
 */
// Waits until the just-loaded image's fit-to-container has *settled*
// (checkpoint 39). The canvas-dominant layout fits the image in an effect
// after layout, and the container size can settle over a couple of frames, so
// the fitted view lands -- and can still shift once -- asynchronously after the
// open-image click. Reading the zoom % or placing calibration clicks before it
// settles gives an inconsistent coordinate mapping (a mid-calibration fit shift
// silently corrupts values). Waits for the view-state readout to be both
// non-initial (fit applied: it re-centers to a non-zero offset) and stable
// across two consecutive reads. Note the fitted *scale* can legitimately be
// 1.000 when the window is large enough to show the image 1:1, so stability --
// not a specific scale -- is the signal. Polls rather than guessing a sleep.
async function waitForImageFitted(timeoutMs = 8000) {
  const INITIAL = 'scale: 1.000, offset: (0.0, 0.0)';
  const start = Date.now();
  let prev: string | null = null;
  while (Date.now() - start < timeoutMs) {
    const text = (await page.getByTestId('view-state').textContent({ timeout: 1000 }).catch(() => null)) ?? '';
    if (text && !text.includes(INITIAL) && text === prev) return; // fitted and stable
    prev = text;
    await page.waitForTimeout(100);
  }
}

// 'errorbar' is deliberately absent (checkpoint 79): the graph type is retired,
// so it is no longer selectable here. Error bars are rail tool 6 now.
/** Drops another picture on the window, answers no to any question, and tells whether one was asked. */
async function asksBeforeReplacing(): Promise<boolean> {
  return page.evaluate(() => {
    const real = window.confirm;
    let n = 0;
    window.confirm = () => {
      n++;
      return false;
    };
    const drop = new DataTransfer();
    drop.items.add(new File([new Uint8Array([1])], 'other.png', { type: 'image/png' }));
    document.querySelector('canvas')!.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: drop }));
    return new Promise<boolean>((done) =>
      setTimeout(() => {
        window.confirm = real;
        done(n > 0);
      }, 300)
    );
  });
}

async function resetWorkspace(
  axesTypeId: 'xy' | 'histogram' | 'heatmap' | 'bar' | 'span' | 'stacked' | 'categorical' | 'boxplot' | 'candlestick' | 'polar' | 'spider' | 'pie' | 'ternary' | 'map' | 'ccr' | 'contour',
  // Checkpoint 103: capture is a MANDATORY first step -- axis calibration is
  // blocked until the figure-of-record is established. So resetWorkspace captures
  // the (whole, fitted) figure by default, matching what a user must do before
  // calibrating; the whole-image capture is a no-op crop (no dimension change, no
  // provenance). Tests of the capture flow itself pass `capture: false` to see
  // the pre-capture state.
  { capture = true }: { capture?: boolean } = {}
) {
  await page.getByTestId('open-image-button').click();
  await waitForImageFitted(); // wait for the async fit-to-container to settle
  // v2.0: the graph-type picker is a card GRID now (GraphTypeCardPicker.tsx,
  // replacing the plain MUI Select AxesTypeSelect.tsx used through checkpoint
  // 35) -- .selectOption() has never applied since 35, and there is no
  // <option>/MenuItem anymore either. Click the trigger to open the
  // FloatingPanel, then click the matching card (axes-option-${id}, the
  // SAME testid convention the old MenuItems used, kept on purpose so this
  // click pattern didn't have to change). No waitForTimeout between these
  // steps: each getByTestId(...).click() already auto-waits for its target
  // to be attached, visible and stable, which covers the popover's own
  // open-transition and the session-replace re-render (checkpoint 36 sleep-trim).
  await page.getByTestId('axes-type-trigger').click();
  await page.getByTestId(`axes-option-${axesTypeId}`).click();
  if (capture) {
    // Establish the figure-of-record (checkpoint 103) -- the confirm is
    // auto-accepted by the beforeEach dialog handler. Whole-image = no-op crop.
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(100);
    // reset-calibration lives on the card only AFTER capture (v0.8: pre-capture
    // the card is the Capture prompt). A no-op on a fresh figure, kept for the
    // same defensive clean-state reason it was here before.
    await page.getByTestId('reset-calibration').click();
  }
  const box = await page.locator('canvas').first().boundingBox();
  if (!box) throw new Error('canvas did not report a bounding box');
  canvasBox = box;
}

/**
 * Decline the offer to reuse the value origin as the category axis's first end.
 *
 * ⚑⚑ WHY A HELPER AND NOT AN INLINE `uncheck()`. `resetWorkspace` ends with a
 * click on `reset-calibration`, and unchecking in the very next statement raced
 * the React cascade that click sets off: the check landed on a node that was
 * being replaced, so the box read unchecked while the state stayed true and the
 * walk took the offer anyway. Settling first makes it deterministic, in ONE
 * place rather than at a dozen call sites.
 *
 * ⚑ Most tests decline because they need a KNOWN axis span (x 100..500) for
 * their band arithmetic to mean anything. The default - three clicks, the offer
 * taken - has its own two tests.
 */
/**
 * Cat 1 and Cat n on the first and last tick marks of a category axis whose outer edges are `from` and `to` (ticks at
 * the category centres), then the count: what the two category prompts ask for (v2.7). With one category there is one
 * tick mark, so its two clicks are the outer edges.
 */
async function clickCategoryTicks(from: [number, number], to: [number, number], count: number) {
  const k = count > 1 ? 1 / (2 * count) : 0;
  await clickAt(from[0] + (to[0] - from[0]) * k, from[1] + (to[1] - from[1]) * k);
  await clickAt(to[0] - (to[0] - from[0]) * k, to[1] - (to[1] - from[1]) * k);
  await confirmValue(String(count));
}

async function declineCommonOrigin() {
  await page.waitForTimeout(150);
  await page.getByTestId('common-origin').uncheck();
}

// Re-reads the canvas's on-screen position -- needed whenever a preceding
// action changes page layout above the canvas (e.g. the "Box Plot Groups"
// button disappearing once applied), which would otherwise leave clickAt's
// cached canvasBox stale and silently offset every subsequent click. Still
// called explicitly in a few places for clarity at the point layout is
// known to shift, but clickAt/dragMarker below both also call it
// unconditionally now (checkpoint 30) -- filling or clicking an input
// below the canvas (e.g. a tuple's category-name field) can make
// Playwright auto-scroll the page to bring it into view, which is a
// layout shift just as real as a button disappearing, just not tied to
// one specific, easy-to-spot action. Root-caused by hand (checkpoint 30's
// new always-visible series-list row pushed enough content below the
// fold that a below-canvas .fill() started triggering this) rather than
// patched at only the one call site that happened to surface it -- the
// same fragility could resurface at any future call site that scrolls,
// so fixing it inside clickAt/dragMarker themselves closes the whole
// class, not just this instance.
async function refreshCanvasBox() {
  const box = await page.locator('canvas').first().boundingBox();
  if (!box) throw new Error('canvas did not report a bounding box');
  canvasBox = box;
}

async function clickAt(lx: number, ly: number) {
  await refreshCanvasBox();
  await page.mouse.click(canvasBox.x + lx, canvasBox.y + ly);
  await page.waitForTimeout(100);
}


/**
 * Click at a FRACTION of the canvas rather than an absolute offset.
 *
 * ⚑⚑ An image is FITTED to its container, so where the figure's ink lands
 * depends on the container's size. A fixed `clickAt(320, 300)` therefore aims at
 * a different part of the picture whenever the window differs, which is how the
 * Trace Challenge's guard failed on some runs and not others with everything
 * else identical. A fraction aims at the same part of the figure at any size.
 */
/**
 * Where an IMAGE pixel currently sits on the canvas, read off the app's own
 * `view-state` readout (`scale: 1.000, offset: (200.0, 105.0)`).
 *
 * ⚑⚑ THE THIRD WAY OF AIMING, AND THE ONLY ONE THAT KNOWS WHAT IT IS POINTING
 * AT. `clickAt` is canvas-local pixels, which move with the fit; `clickFrac` is
 * a fraction of the container, which at least survives a resize but still aims
 * at nothing in particular. A figure's own ink is in IMAGE coordinates, and the
 * committed `.truth.json` files state exactly where the ink is - so a test that
 * converts through the view can click a bar's baseline instead of hoping.
 */
async function imagePoint(ix: number, iy: number): Promise<{ lx: number; ly: number }> {
  const read = await textOf('view-state');
  const m = read.match(/scale: ([\d.]+), offset: \(([-\d.]+), ([-\d.]+)\)/);
  if (!m) throw new Error(`could not read the view state: ${read}`);
  const scale = Number(m[1]);
  return { lx: Number(m[2]) + ix * scale, ly: Number(m[3]) + iy * scale };
}

async function clickFrac(fx: number, fy: number) {
  await refreshCanvasBox();
  await page.mouse.click(canvasBox.x + canvasBox.width * fx, canvasBox.y + canvasBox.height * fy);
  await page.waitForTimeout(100);
}

// Enter Measure mode and wait until the card is actually mounted before any
// canvas click. Clicking mode-measure only queues setMode('measure'); a clickAt
// fired before React flushes that state is routed as the previous mode and the
// measurement is silently lost -- a pre-existing rotating flake in the measure
// tests that lengthening the suite made reproducible. Waiting on measure-card is
// the deterministic "measure mode is armed" signal (the other measure block
// already does this implicitly by clicking a tool button first).
async function enterMeasureMode() {
  await page.getByTestId('mode-measure').click();
  await page.getByTestId('measure-card').waitFor({ state: 'visible' });
}

async function confirmValue(value: string) {
  await page.locator('[data-testid="data-value-input"]').click({ timeout: 5000 });
  await page.keyboard.type(value);
  await page.locator('[data-testid="confirm-data-value"]').click({ timeout: 5000 });
  await page.waitForTimeout(100);
}

// Polar's P1/P2 steps each collect two values (r, θ) from one click -- see
// Workspace.tsx's per-index data-value-input(-N) testids.
async function confirmValues(values: string[]) {
  for (let i = 0; i < values.length; i++) {
    const testId = i === 0 ? 'data-value-input' : `data-value-input-${i}`;
    await page.locator(`[data-testid="${testId}"]`).click({ timeout: 5000 });
    await page.keyboard.type(values[i]!);
  }
  await page.locator('[data-testid="confirm-data-value"]').click({ timeout: 5000 });
  await page.waitForTimeout(100);
}

async function dragMarker(fromLx: number, fromLy: number, toLx: number, toLy: number) {
  await refreshCanvasBox();
  await page.mouse.move(canvasBox.x + fromLx, canvasBox.y + fromLy);
  await page.mouse.down();
  await page.mouse.move(canvasBox.x + toLx, canvasBox.y + toLy, { steps: 5 });
  await page.mouse.up();
  await page.waitForTimeout(150);
}

// A local x-coordinate near the canvas's right edge, but clamped to the
// actual visible viewport -- the canvas (docWidth) can be wider than the
// window's viewport (e.g. the icon-rail layout leaves an 1310px-wide canvas
// in an ~845px viewport), so a raw `canvasBox.width - N` offset can land
// off-screen, where a click/drag reaches nothing at all rather than the
// canvas background. Found investigating project_e2e_suite_known_issues.md's
// pre-existing test-ordering bug -- this test only "passed" as part of the
// full sequential suite because an earlier test happened to leave the page
// scrolled far enough right to cover this gap; run alone, it always failed.
async function safeRightEdgeX(marginFromEdge = 40): Promise<number> {
  const viewportWidth = await page.evaluate(() => window.innerWidth);
  return Math.min(canvasBox.width, viewportWidth - canvasBox.x) - marginFromEdge;
}

// The bottom-bar "view-state" readout renders `scale: N, offset: (X, Y)`; parse
// its offset so the mouse-model pan tests can assert the view actually moved.
async function viewOffset(): Promise<[number, number]> {
  const t = await textOf('view-state');
  const m = t.match(/offset: \(([-\d.]+), ([-\d.]+)\)/);
  if (!m) throw new Error(`view-state did not report an offset: ${t}`);
  return [Number(m[1]), Number(m[2])];
}

async function textOf(testId: string): Promise<string> {
  return (await page.getByTestId(testId).textContent()) ?? '';
}

// MapAxes.pixelToData (core/axes/map.ts) uses the raw image-space pixel
// coordinate directly (data = pixel * scaleLength / dist), not a ratio
// relative to the calibration points the way XY/Bar/Polar/Ternary's
// formulas are -- so, unlike every other axes type's e2e tests, local
// screen coordinates can't stand in for image coordinates here (the
// screen->image affine transform's offset doesn't cancel out). These
// helpers read the real transform back from the "view-state" readout
// (engine/canvasView.ts's screenToImage, applied with the same numbers
// the app itself is using) so Map's expected values can be computed --
// only approximately, though: view-state and the table's "pixel" column
// are both rounded for display (3dp scale, 1dp pixel), so the Map tests
// below use toBeCloseTo with a loose tolerance rather than an exact
// string match the way every other axes type's tests can.
async function getViewState(): Promise<{ scale: number; offsetX: number; offsetY: number }> {
  const text = await textOf('view-state');
  const m = text.match(/scale: ([\d.]+), offset: \(([-\d.]+), ([-\d.]+)\)/);
  if (!m) throw new Error(`unexpected view-state text: ${text}`);
  return { scale: Number(m[1]), offsetX: Number(m[2]), offsetY: Number(m[3]) };
}

function screenToImage(view: { scale: number; offsetX: number; offsetY: number }, sx: number, sy: number) {
  return { x: (sx - view.offsetX) / view.scale, y: (sy - view.offsetY) / view.scale };
}

// Reads the numeric value cells of a spreadsheet data row (checkpoint 57's
// adaptive multi-series table). The row-# cell is dropped and blank cells (a
// series shorter than this row) are filtered, so for a single active series
// row 0 is [x, y] (or [value] for Bar, [a,b,c] for Ternary, ...). Values are
// Intl-formatted (pixel columns are gone), so compared with toBeCloseTo.
// The raw cell text, before the numeric parse -- needed for a date-calibrated
// column (e.g. CCR's Time), which the table formats as a date STRING
// (Workspace.tsx's dateFmt branch), not a raw number.
async function rowCells(rowIndex = 0): Promise<string[]> {
  const cells = await page
    .getByTestId('points-table')
    .locator('tbody tr')
    .nth(rowIndex)
    .locator('td')
    .allInnerTexts();
  return cells
    .slice(1)
    .map((c) => c.trim())
    .filter((c) => c !== '');
}
// ⚑ The A4 brackets come OFF before the parse, and only here: `[8.000]` is the
// same reading as `8.000` wearing a mark that says who took it, so a test about
// the NUMBER must not care. Whether the mark is present is its own assertion,
// on the cell text - never a side effect of a value check reading NaN.
async function rowValues(rowIndex = 0): Promise<number[]> {
  return (await rowCells(rowIndex)).map((c) => Number(c.replace(/^\[(.*)\]$/, '$1')));
}
async function expectRow(expected: number[], rowIndex = 0, digits = 2): Promise<void> {
  const actual = await rowValues(rowIndex);
  expect(actual).toHaveLength(expected.length);
  expected.forEach((v, i) => expect(actual[i]!).toBeCloseTo(v, digits));
}

/**
 * The calibration card's first step on every graph type that is XY in some form (v2.7; David 2026-11-01: "First you
 * do a click drag for the data area. And then set the tick marks for value calibration."): the tips bar asks for a
 * drag from one corner of the plot to the other, and the test does exactly that, in canvas-local pixels.
 */
async function markDataArea(x0: number, y0: number, x1: number, y1: number) {
  // a test that marked it already (to look at the walk after it) goes straight on
  if ((await dataAreaRecorded()) !== null) return;
  expect(await textOf('tips-bar')).toMatch(/Mark the data area: drag a box from one corner of the plot to the opposite corner/);
  await dragMarker(x0, y0, x1, y1);
  await expect.poll(() => dataAreaRecorded()).not.toBeNull();
}
/** The same, in image pixels. */
async function markDataAreaImage(x0: number, y0: number, x1: number, y1: number) {
  const a = await imagePoint(x0, y0), b = await imagePoint(x1, y1);
  await markDataArea(a.lx, a.ly, b.lx, b.ly);
}
/** The data area as recorded, image pixels, or null. */
async function dataAreaRecorded(): Promise<{ x: number; y: number; width: number; height: number } | null> {
  return JSON.parse((await page.getByTestId('data-area').getAttribute('data-rect')) ?? 'null') as { x: number; y: number; width: number; height: number } | null;
}

// Shared XY calibration setup, verified exact throughout checkpoints 3-13:
// X1=0 @ local (100,250), X2=10 @ (400,250), Y1=0 @ (100,250), Y2=10 @ (100,100).
async function calibrateXYStandard() {
  // ⚑⚑ THREE CLICKS, NOT FOUR (v2.3, D2). Y1 is the shared origin: with
  // `commonOrigin` on, which is the default, the app places its pixel from X1
  // and prefills '0', so the user confirms and never clicks. This walked it
  // anyway, and passed because the click landed on the pixel already there.
  //
  // ⚑ THE TEST WAS FAITHFUL TO THE SCREEN; THE SCREEN WAS WRONG. Step 3 read
  // *"Click the pixel position of a known Y value (e.g. Y=0)"* while the pixel
  // was already placed, so the walk did what it was told. That is gate 4 read
  // from the other end: a prompt describing a click the user never makes will
  // produce a test that makes it, and the test then passes whatever the reuse
  // does. Same correction the heatmap walk got in the v2.2 audit, for the same
  // reason, on a type nobody had re-read since.
  // The data area first, as the card asks (v2.7): the plot box these four points span.
  await markDataArea(100, 100, 400, 250);
  await clickAt(100, 250);
  await confirmValue('0');
  await clickAt(400, 250);
  await confirmValue('10');
  await confirmValue('0'); // Y1: shared corner, placed and prefilled already.
  await clickAt(100, 100);
  await confirmValue('10');
  await page.getByTestId('run-calibration').click();
  await page.waitForTimeout(150);
  // ⚑ Calibrate picks no tool since v2.7 (David, 2026-11-01); nearly every caller places points next, so the
  // helper does what that user does next. A test of what Calibrate itself leaves behind does not use this helper.
  await pickTool('place-point');
}

// The Data extraction tool (rail 4, v2.7): one card holding every way to get points - Place points, the automatic
// tools and Split a line. It opens with nothing picked (David, 2026-11-01), so a test picks a tool exactly as a user
// does: open the card from the rail if it is not open, then press the tool in it.
async function pickTool(tool: 'find-lines' | 'color-trace' | 'segment-fill' | 'interpolate' | 'place-point' | 'cut') {
  if ((await page.getByTestId('data-extraction-card').count()) === 0) await page.getByTestId('mode-data-extraction').click();
  await page.getByTestId(`extract-tool-${tool}`).click();
  // Wait until the tool (and thus `mode`) is actually active before returning, or a following canvas click can be
  // routed as the PREVIOUS mode -- the arming race that intermittently flaked the interpolation/guide tests.
  // aria-pressed is `mode === tool`, so this is the deterministic "mode is armed" signal.
  await page.locator(`[data-testid="extract-tool-${tool}"][aria-pressed="true"]`).waitFor({ state: 'visible' });
}

/** [+ Add] is on the Data extraction card since v2.7 (David, 2026-11-02): open the card if it is not, as a user
 * would, and return the button. */
async function addSeriesButton() {
  if ((await page.getByTestId('data-extraction-card').count()) === 0) await page.getByTestId('mode-data-extraction').click();
  return page.getByTestId('add-series');
}
async function addSeries() {
  await (await addSeriesButton()).click();
}


// The automatic tools by their old short names, which the tests below were written against.
async function selectAutoExtract(mech: 'flood' | 'colour' | 'guide' | 'find') {
  await pickTool(({ flood: 'segment-fill', colour: 'color-trace', guide: 'interpolate', find: 'find-lines' } as const)[mech]);
}

/**
 * Name one heatmap band the way a user does now: double-click its name in the
 * Cells table, type, Enter.
 *
 * ⚑ THE BULK COMMA BOXES ARE GONE (2026-09-13). David: *"the order list input
 * should go completely... we do not use it for the other category graphs"* - a
 * bar chart's names are read off the figure or corrected one at a time, and the
 * heatmap's second way of doing the same job is what kept the reader away from
 * it. So the tests name bands the same way the user does.
 */
async function nameHeatmapBand(axis: 'x' | 'y', band: number, name: string): Promise<void> {
  const rows = await page.getByTestId('heatmap-row').count();
  // Any row showing this band will do; the name belongs to the whole band.
  for (let i = 0; i < rows; i += 1) {
    const row = page.getByTestId('heatmap-row').nth(i);
    const cell = row.getByTestId(`heatmap-${axis}-name-${band}`);
    if ((await cell.count()) === 0) continue;
    await cell.first().scrollIntoViewIfNeeded();
    await cell.first().dblclick();
    await page.waitForTimeout(120);
    const editor = row.locator(`input[data-testid="heatmap-${axis}-name-${band}"]`);
    await editor.fill(name);
    await editor.press('Enter');
    await page.waitForTimeout(150);
    return;
  }
  throw new Error(`no ${axis} band ${band} on screen to name`);
}

describe('Workspace: XY axes', () => {
  it('completes a full 4-point calibration and reads back an exact data point', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();

    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);

    await clickAt(250, 175);
    await expectRow([5, 5]);
  });

  it('registers the next calibration click even when it lands on an already-placed handle (shared X1/Y1 origin)', async () => {
    // Regression test for the checkpoint 12 bug: a mousedown landing on a
    // draggable marker used to be swallowed instead of registering as the
    // next calibration step. X1 and Y1 sharing one physical pixel (a
    // common real calibration pattern -- axes crossing at one corner) is
    // exactly the case that exposed it.
    await resetWorkspace('xy');

    await markDataArea(100, 100, 400, 250); // the card asks for the data area first (v2.7)
    await clickAt(100, 250); // X1
    await confirmValue('0');
    await clickAt(400, 250); // X2
    await confirmValue('10');
    // Y1 at the SAME pixel as X1 -- must still register as awaiting-value,
    // not be swallowed by X1's now-placed (but not yet draggable) marker.
    await clickAt(100, 250);
    await page.locator('[data-testid="data-value-input"]').waitFor({ state: 'visible', timeout: 2000 });
    await confirmValue('0');
    await clickAt(100, 100); // Y2
    await confirmValue('10');

    await page.getByTestId('run-calibration').click();
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);
  });

  it('offers a "reuse pixel" shortcut for the shared-origin case instead of requiring a second click', async () => {
    await resetWorkspace('xy');
    // Turn off "common origin" (checkpoint 50, default on) so the *manual*
    // reuse buttons appear -- common origin otherwise auto-reuses X1 for Y1,
    // which is the very shortcut this test drives by hand.
    await declineCommonOrigin();

    await markDataArea(100, 100, 400, 250); // the card asks for the data area first (v2.7)
    await clickAt(100, 250); // X1
    await confirmValue('0');
    await clickAt(400, 250); // X2
    await confirmValue('10');

    // Y1's step: reuse X1's pixel via the shortcut button instead of
    // clicking the canvas again at the same spot.
    await page.getByTestId('reuse-x1').click();
    await page.locator('[data-testid="data-value-input"]').waitFor({ state: 'visible', timeout: 2000 });
    await confirmValue('0');
    await clickAt(100, 100); // Y2
    await confirmValue('10');

    await page.getByTestId('run-calibration').click();
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);

    await pickTool('place-point'); // Calibrate picks no tool (David, 2026-11-01)
    await clickAt(250, 175);
    await expectRow([5, 5]);
  });

  it('drags a placed data point without duplicating it, updating its live data readout', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();

    await clickAt(250, 175); // (5.000, 5.000)
    await expectRow([5, 5]);

    await dragMarker(250, 175, 400, 100); // drag to (10.000, 10.000)

    await expectRow([10, 10]);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(1); // moved, not duplicated
  });

  // ⚑⚑ ANY CHANGE TO THE CALIBRATION LOSES IT (David, 2026-10-31 and 2026-11-01): a drag or a one-pixel nudge
  // makes the figure "Not calibrated" and opens the card on its Calibrate, which reads the data afresh and folds
  // the card again. Until v2.7 a drag or nudge re-calibrated live.
  it('dragging a calibration handle loses the calibration, and Calibrate reads the existing data with the new handle', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // (5.000, 5.000), never moved after this
    await expectRow([5, 5]);

    // Drag Y2 from local (100,100) to (100,0): the Y span for the same 0-10 range grows, so after Calibrate the
    // same pixel reads (250-175)/(250-0) * 10 = 3.000. X is untouched, stays 5.000. The Calibrate tool opens the
    // folded card, and handles are adjustable while it is open.
    await page.getByTestId('mode-calibrate').click();
    await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
    await dragMarker(100, 100, 100, 0);

    expect(await textOf('calib-status')).toContain('Not calibrated');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calib-status')).toMatch(/^Calibrated/);
    await expectRow([5, 3]);
    expect(await page.getByTestId('calib-chip-x1').count(), 'Calibrate folds the card again').toBe(0);
  });

  // ⚑ While Not calibrated the table keeps its rows and greys out the values, which are the last calibration's
  // (David, 2026-11-01: "just greying out the values"). Calibrate reads them again, no longer greyed.
  it('while Not calibrated the table keeps its rows with the last values greyed out, and Calibrate reads them again', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175);
    await expectRow([5, 5]);
    expect(await page.getByTestId('data-table-values').getAttribute('data-greyed')).toBe('false');

    await page.getByTestId('mode-calibrate').click();
    await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
    await dragMarker(100, 100, 100, 0);
    expect(await textOf('calib-status')).toContain('Not calibrated');

    expect(await page.getByTestId('data-table-values').getAttribute('data-greyed')).toBe('true');
    await expectRow([5, 5]);
    // a greyed value is the last calibration's and cannot be edited
    await page.getByTestId('data-value-y-0').dblclick();
    expect(await page.getByTestId('data-edit-y-0').count()).toBe(0);

    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calib-status')).toMatch(/^Calibrated/);
    expect(await page.getByTestId('data-table-values').getAttribute('data-greyed')).toBe('false');
    await expectRow([5, 3]);
  });

  it('a one-pixel nudge of a calibration handle loses the calibration too (checkpoint 127)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // a data point, reads (5, 5)
    await expectRow([5, 5]);

    // In Calibrate mode, click the X2 handle (local 400,250) to select it for the keyboard.
    await page.getByTestId('mode-calibrate').click();
    // ⚑ click what the user would SEE: the canvas's hit test is only rebuilt when Konva next draws, so a click in
    // the same instant selected nothing (failed every run, 2026-10-19). A person always sees the drawn frame first.
    await expect.poll(() => textOf('tips-bar')).toMatch(/click one, then/i);
    await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
    await clickAt(400, 250);
    expect(await textOf('tips-bar')).toMatch(/Handle selected/i);

    await page.keyboard.press('ArrowLeft');
    expect(await textOf('calib-status')).toContain('Not calibrated');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calib-status')).toMatch(/^Calibrated/);
    // X2 moved left: the x axis is compressed, so the fixed point reads a LARGER x; Y is untouched
    const [afterX, afterY] = await rowValues(0);
    expect(afterX!).toBeGreaterThan(5);
    expect(afterY!).toBeCloseTo(5, 5);
  });

  it('after calibration the card is folded, and the Calibrate tool on the rail opens it again', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    expect(await page.getByTestId('calib-chip-x1').count()).toBe(0);
    await page.getByTestId('mode-calibrate').click();
    await expect.poll(() => page.getByTestId('calib-chip-x1').count()).toBe(1);
    expect(await textOf('calib-status')).toMatch(/^Calibrated/);
  });

  it('a calibration point can be placed at any time: press its chip, then click the figure', async () => {
    await resetWorkspace('xy');
    // X2 first, by choice
    await page.getByTestId('calib-chip-pick-x2').click();
    await expect.poll(() => textOf('tips-bar')).toMatch(/X2/);
    await clickAt(400, 250);
    await confirmValue('10');
    // then the walk asks for the first point still missing, X1, and goes on as usual
    await expect.poll(() => textOf('tips-bar')).toMatch(/X1/);
    await clickAt(100, 250);
    await confirmValue('0');
    await confirmValue('0'); // Y1: shared corner, placed and prefilled already
    await clickAt(100, 100);
    await confirmValue('10');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calib-status')).toMatch(/^Calibrated/);
    await pickTool('place-point'); // Calibrate picks no tool (David, 2026-11-01)
    await clickAt(250, 175);
    await expectRow([5, 5]);
  });

  it('does NOT nudge a data point with the arrows outside a data-editing mode (v0.6 gate)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // a data point (5, 5); it becomes the active selection
    await expectRow([5, 5]);

    // Switch to Measure mode WITHOUT clicking a measurement vertex, then press the
    // arrows as if fine-tuning a measurement. The lingering data-point selection
    // must NOT be silently moved - arrow-nudge is gated to Place Point/Interpolate.
    await page.getByTestId('mode-measure').click();
    for (let i = 0; i < 10; i++) await page.keyboard.press('ArrowUp');
    await expectRow([5, 5]); // unchanged - the point did not move
  });

  it('still pans the background after marker interactions', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175);

    // A background point near the canvas's right edge, clamped to the
    // actual viewport -- see safeRightEdgeX's own comment for why a raw
    // `canvasBox.width - N` offset can silently land off-screen.
    const rightEdgeX = await safeRightEdgeX();
    // Mouse model (David 2026-07-20): a left-drag pans only in Pan mode now (a
    // tool-mode left-drag is inert; pan otherwise lives on Ctrl+Left / middle).
    // Switch to Pan to exercise the "background still pans after marker
    // interactions" property this test exists for.
    await page.getByTestId('mode-pan').click();
    const before = await textOf('view-state');
    await dragMarker(rightEdgeX, canvasBox.height - 100, rightEdgeX - 40, canvasBox.height - 60);
    const after = await textOf('view-state');

    expect(after).not.toBe(before);
  });
});

describe('Workspace: tool mode', () => {
  // ⚑ The Data extraction tool (rail 4, v2.7; David 2026-10-31 and 2026-11-01, docs/v2.7-workflow-walk.md): Place
  // point, Auto-extract and Cut in one card, which opens with nothing picked. Calibrate picks no tool after it.
  it('Calibrate picks no tool: the next step is the user\'s, and a click on the figure adds nothing', async () => {
    await resetWorkspace('xy');
    expect(await page.getByTestId('mode-data-extraction').isDisabled()).toBe(true);
    await markDataArea(100, 100, 400, 250); // the card asks for the data area first (v2.7)
    await clickAt(100, 250);
    await confirmValue('0');
    await clickAt(400, 250);
    await confirmValue('10');
    await confirmValue('0');
    await clickAt(100, 100);
    await confirmValue('10');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calib-status')).toMatch(/^Calibrated/);

    expect(await page.getByTestId('mode-data-extraction').isDisabled()).toBe(false);
    expect(await page.getByTestId('mode-data-extraction').getAttribute('aria-pressed')).toBe('false');
    expect(await page.getByTestId('data-extraction-card').count()).toBe(0);
    await clickAt(250, 175);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(0);
  });

  it('Data extraction opens its card with nothing picked; a click adds nothing until Place points is picked', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.getByTestId('mode-pan').click();

    await page.getByTestId('mode-data-extraction').click();
    await page.getByTestId('data-extraction-card').waitFor({ state: 'visible' });
    for (const tool of ['find-lines', 'color-trace', 'segment-fill', 'interpolate', 'place-point', 'cut']) {
      expect(await page.getByTestId(`extract-tool-${tool}`).getAttribute('aria-pressed'), tool).toBe('false');
      expect(await page.getByTestId(`extract-tool-${tool}`).isDisabled(), tool).toBe(false); // XY: every tool applies
    }
    expect(await textOf('tips-bar')).toMatch(/pick a tool in the card/i);
    expect(await page.getByTestId('extract-series-name').inputValue()).toBe('Series 1');
    await clickAt(250, 175);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(0);

    await page.getByTestId('extract-tool-place-point').click();
    await clickAt(250, 175);
    await expectRow([5, 5]);

    // the rail button again folds the card and goes back to the tool before it
    await page.getByTestId('mode-data-extraction').click();
    expect(await page.getByTestId('data-extraction-card').count()).toBe(0);
    expect(await page.getByTestId('mode-pan').getAttribute('aria-pressed')).toBe('true');
  });

  it('the card keeps every tool in its place, greyed where it does not apply: a box plot offers only Place points', async () => {
    await resetWorkspace('boxplot');
    // the bar walk: the value axis (two values) and the category axis (its two ends, and the count)
    await markDataArea(100, 100, 500, 400); // the card asks for the data area first (v2.7)
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    await clickCategoryTicks([100, 400], [500, 400], 4);
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calib-status')).toMatch(/^Calibrated/);

    await page.getByTestId('mode-data-extraction').click();
    for (const tool of ['find-lines', 'color-trace', 'segment-fill', 'interpolate', 'cut']) {
      expect(await page.getByTestId(`extract-tool-${tool}`).isDisabled(), tool).toBe(true);
    }
    expect(await page.getByTestId('extract-tool-place-point').isDisabled()).toBe(false);
    expect(await page.getByTestId('extract-tool-place-point').getAttribute('aria-pressed')).toBe('false');
  });

  it('Pan mode makes clicks inert and turns a would-be handle drag into a background pan instead', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard(); // ends on Place points

    await page.getByTestId('mode-pan').click();
    await clickAt(250, 175); // would be (5.000, 5.000) in Place Point mode
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(0);

    // A drag starting exactly on the Y2 handle: if handles were still
    // draggable here, Konva would consume the drag for the shape and the
    // view would stay put. In Pan mode markers are non-listening, so this
    // must fall through to the Stage background and pan the view instead --
    // proof the handle itself never moved.
    const before = await textOf('view-state');
    await dragMarker(100, 100, 100, 0);
    const after = await textOf('view-state');
    expect(after).not.toBe(before);
  });

  it('switching back to Calibrate mode after calibration ignores clicks (no stray points) but still allows handle drags, which lose the calibration', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard(); // ends on Place points

    await page.getByTestId('mode-calibrate').click();
    await clickAt(250, 175);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(0);

    // Still in Calibrate mode (the card open): the Y2 handle can be dragged.
    await dragMarker(100, 100, 100, 0);
    // ⚑ Any change to the calibration loses it (David, 2026-11-01): Not calibrated until Calibrate is pressed.
    expect(await textOf('calib-status')).toContain('Not calibrated');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calib-status')).toMatch(/^Calibrated/);

    await pickTool('place-point');
    await clickAt(250, 175);
    // Y1@250=0, new Y2@0=10, query at local y=175 -> (250-175)/(250-0)*10 = 3.000.
    await expectRow([5, 3]);
  });

  it('adds a point back into curve order, not at the end (insert-in-place, v1.1 #1)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard(); // ends on Place points
    // On one horizontal line (py=200 -> y=3.333): place the two ends, then a
    // point that belongs BETWEEN them last.
    await clickAt(160, 200); // x=2 (left end)
    await clickAt(340, 200); // x=8 (right end)
    await clickAt(250, 200); // x=5 (middle, added LAST)
    // It slots into the middle row (curve order) rather than appending at row 3.
    await expectRow([2, 3.333], 0);
    await expectRow([5, 3.333], 1);
    await expectRow([8, 3.333], 2);
  });

  it('reorders points into a nearest-neighbour path with Sort ↝ nearest, undoable (checkpoint 130)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard(); // ends on Place points
    // Three points on one horizontal line (py=200 -> y=3.333). Placing them
    // left-to-right, insert-in-place (v1.1 #1) keeps them in order: x=2, 5, 8.
    await clickAt(160, 200); // x=2
    await clickAt(250, 200); // x=5
    await clickAt(340, 200); // x=8
    // Now DRAG the middle point (x=5) out to x=10, past the right one. A drag
    // moves a point without re-running insert-in-place, so the STORED order
    // (2, 10, 8) no longer matches the geometry -- exactly what the manual sort
    // is for (a click-placed series self-orders, so it can't be scrambled by
    // clicking any more; a drag, a blob-detector batch or a loaded project can).
    await dragMarker(250, 200, 400, 200); // x=5 -> x=10
    await expectRow([2, 3.333], 0);
    await expectRow([10, 3.333], 1);
    await expectRow([8, 3.333], 2);

    await page.getByTestId('sort-nn').click();
    await page.waitForTimeout(50);
    // Threaded left-to-right by nearest neighbour: 2, 8, 10.
    await expectRow([2, 3.333], 0);
    await expectRow([8, 3.333], 1);
    await expectRow([10, 3.333], 2);

    // Undo restores the pre-sort (dragged) order.
    await page.getByTestId('undo').click();
    await page.waitForTimeout(50);
    await expectRow([10, 3.333], 1);
  });

  it('numbered keyboard shortcuts (1/2/3) switch tool mode, ignored while a text input has focus', async () => {
    await resetWorkspace('xy');

    await markDataArea(100, 100, 400, 250); // the card asks for the data area first (v2.7)
    await clickAt(100, 250); // X1
    await confirmValue('0');

    // X2's value ('10') contains digit '1' -- typing it while the
    // data-value-input has focus must not be hijacked as a mode switch.
    await clickAt(400, 250); // X2
    await page.locator('[data-testid="data-value-input"]').click({ timeout: 5000 });
    await page.keyboard.type('10');
    expect(await page.getByTestId('mode-pan').getAttribute('aria-pressed')).toBe('false');
    await page.getByTestId('confirm-data-value').click();

    await clickAt(100, 250); // Y1 (shared origin)
    await confirmValue('0');
    await clickAt(100, 100); // Y2
    await confirmValue('10');
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150); // Calibrate picks no tool (David, 2026-11-01)

    // Hotkeys run 0-9 down the rail (2026-07-22 redesign; Edit image and Calibrate traded places, David
    // 2026-10-31; Data extraction on 4 holds Add, Auto-extract and Cut, v2.7): 0 Pan · 1 Edit img · 2 Calibrate ·
    // 3 Legend · 4 Data extraction · 5 Select · 6 Error bars · 7 Measure · 8 Curve fit · 9 Geometry.
    await page.keyboard.press('0');
    expect(await page.getByTestId('mode-pan').getAttribute('aria-pressed')).toBe('true');

    await page.keyboard.press('2');
    expect(await page.getByTestId('mode-calibrate').getAttribute('aria-pressed')).toBe('true');

    await page.keyboard.press('3');
    expect(await page.getByTestId('mode-legend').getAttribute('aria-pressed')).toBe('true');
    expect(await page.getByTestId('legend-card').count()).toBe(1);

    await page.keyboard.press('4');
    expect(await page.getByTestId('mode-data-extraction').getAttribute('aria-pressed')).toBe('true');
    expect(await page.getByTestId('data-extraction-card').count()).toBe(1);

    await page.keyboard.press('5');
    expect(await page.getByTestId('mode-select').getAttribute('aria-pressed')).toBe('true');
  });
});

describe('Workspace: Bar axes', () => {
  // P1=0 @ local (300,400), P2=10 @ (300,100) -- a vertical bar-value scale.
  // Coordinates chosen so every query point's expected value is an exact
  // ratio along the calibration axis (see the XY handle-drag test above
  // for why this is scale/offset-independent).
  async function calibrateBarStandard(categories = 4) {
    await markDataArea(100, 100, 500, 400);
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    // ⚑⚑ …AND THE CATEGORY AXIS, which is the other half of the same walk since
    // v2.3: a bar chart has two axes, and only one of them used to be
    // calibrated. `Cat 1` takes no typed value; `Cat n` carries the count.
    // ⚑ The axis runs x 100..500 - which is what the band arithmetic in these tests
    // is measured against - and the clicks are its first and last tick marks (v2.7).
    await clickCategoryTicks([100, 400], [500, 400], categories);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    // ⚑ Calibrate picks no tool since v2.7 (David, 2026-11-01); the callers place points next, so the helper
    // does what that user does next.
    await pickTool('place-point');
  }

  // A tuple-shaped row's numeric read: tuple-derived-N (the Value cell), never
  // rowValues/expectRow -- that helper reads EVERY non-blank cell text in the
  // row including the trailing "✕" delete button, which is not a blank string
  // and breaks length-based assertions on the tuple table (unlike the old flat
  // per-point table it was written for).
  async function derivedValue(tupleIndex = 0): Promise<number> {
    return Number((await textOf(`tuple-derived-${tupleIndex}`)).replace(/[^0-9.eE+-]/g, ''));
  }

  it('walks a 4-step calibration - two axes - and reads back a bar dragged corner to corner', async () => {
    await resetWorkspace('bar');
    // ⚑ FOUR, not two: the value axis AND the category axis. The old title said
    // "a shorter 2-step calibration", which was true of the value axis and
    // silent about the other one - the reading that let the category axis be a
    // fold-out seeded off P1 for three releases. (The data area comes first since v2.7; then the four.)
    await markDataArea(100, 100, 500, 400);
    expect(await textOf('tips-bar')).toMatch(/1\/4 - P1/);

    await calibrateBarStandard();
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);

    // v2.0: a bar is captured by DRAGGING corner to corner, not one click.
    // Baseline (y=400, value 0) to the midpoint between P1(400) and P2(100)
    // (y=250, value 5) -> derived value exactly 5.000.
    await dragMarker(300, 400, 300, 250);
    expect(await derivedValue()).toBeCloseTo(5, 2);
  });

  it('after Del takes back a bar, the next drag is a bar again, never an error cap', async () => {
    // v2.9.1 (found 2026-12-22 by the Rust port's replays). Del on the newest point walked the slot cursor back
    // through EVERY slot, error slots included, so once any bar carried error the cursor parked on an error slot:
    // the tips bar asked for "SD right" and the next drag recorded nothing. An error slot is filled only by the
    // Error bars tool's drag; nextSlot already never lands on one.
    await resetWorkspace('bar');
    await calibrateBarStandard();
    await dragMarker(300, 400, 300, 250); // bar 3
    await page.getByTestId('mode-error-bars').click();
    await page.getByTestId('error-base-name').fill('SD');
    await dragMarker(300, 250, 300, 230); // its upper cap
    // Back to placing bars, as the Data extraction card asks ("pick a tool in the card").
    await page.getByTestId('mode-data-extraction').click();
    await page.getByTestId('extract-tool-place-point').click();
    await dragMarker(400, 400, 400, 200); // bar 4
    expect(await textOf('points-table')).toMatch(/4-6\.67/);

    await page.keyboard.press('Delete'); // the newest point is selected: bar 4's top
    await page.waitForTimeout(100);
    expect(await textOf('points-table')).not.toMatch(/4-6\.67/);
    // It asks for the corner Del took back, not for an error slot.
    const tip = await textOf('tips-bar');
    expect(tip).toMatch(/Opposite corner/);
    expect(tip).not.toMatch(/SD/);

    await clickAt(400, 200); // the opposite corner, as the tips bar asks
    expect(await textOf('points-table')).toMatch(/4-6\.67/);
  });

  it('dragging a Bar calibration handle loses the calibration, and Calibrate reads the data with it', async () => {
    await resetWorkspace('bar');
    await calibrateBarStandard();
    await dragMarker(300, 400, 300, 250); // baseline to (5.000), never moved after this
    expect(await derivedValue()).toBeCloseTo(5, 2);

    // Drag P2 from local (300,100) to (300,0): P1@400=0, new P2@0=10,
    // query still at local y=250 -> (400-250)/(400-0) * 10 = 3.750.
    await page.getByTestId('mode-calibrate').click(); // handles adjust in Calibrate mode (checkpoint 37)
    // ⚑ the canvas's hit test is rebuilt only when Konva next draws: a person always sees the drawn frame first
    await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
    await dragMarker(300, 100, 300, 0);
    // ⚑ Any change to the calibration loses it (David, 2026-11-01): Not calibrated until Calibrate is pressed.
    expect(await textOf('calib-status')).toContain('Not calibrated');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calib-status')).toMatch(/^Calibrated/);

    expect(await derivedValue()).toBeCloseTo(3.75, 2);
  });

  // ⚑ v2.0: both ends of a bar are measured, not "click anywhere on the value
  // axis" (the wording that invited the midpoint error 59f94a6 blocked on the
  // automated path). Place points is the manual capture tool and the tips bar
  // is the only place the app can say how to aim it.
  it('tells you to drag corner to corner, never "anywhere on the image"', async () => {
    await resetWorkspace('bar');
    await calibrateBarStandard();
    await pickTool('place-point');
    const tip = await textOf('tips-bar');
    expect(tip).toMatch(/opposite corner/i);
    // ⚑ v2.5 says what each corner is FOR rather than asserting a precondition:
    // the far one gives the value, the other the width. Both are still asked
    // for, which is what this guard is actually about (the v1.3 midpoint
    // defect), and the wording now survives a change to the value rule.
    expect(tip).toMatch(/mark both/i);
    expect(tip).toMatch(/width/i);
    expect(tip).not.toMatch(/anywhere on the image/i);
  });

  /**
   * ⚑⚑ A BAR THAT DOES NOT REACH THE ORIGIN IS REPORTED, NOT REFUSED (v2.5).
   *
   * A bar is measured from the origin the FIGURE declares, whatever its near
   * corner did - David: *"They all NEED (for bars) to come to the same common
   * axis."* So the number is always there, and what the panel adds is the
   * observation that this bar does not reach the axis it is measured from,
   * which is how a user discovers their figure is a Span chart.
   *
   * ⚠️ IT WAS A REFUSAL FOR ABOUT SIX HOURS, and the case that killed that is in
   * `barValueFromCommonOrigin.test.ts`: a bar clicked TWO PIXELS below the axis
   * reported nothing at all, so a steady hand was a precondition for getting a
   * number. What only an e2e can show is that the sentence reaches the panel -
   * which is exactly where `crowded` was lost for three releases.
   */
  it('a bar that does not reach the baseline reports its value AND says so', async () => {
    await resetWorkspace('bar');
    await calibrateBarStandard();
    // ⚑ x=350 sits inside category 3 (bands of 100px from x=100), not on a
    // divider. Baseline y=400 is value 0, 30 px to the unit: this bar runs
    // 1.67 to 5.00 and touches nothing.
    await dragMarker(350, 350, 350, 250);

    // ⚑⚑ THE READING STANDS. Measured from the declared origin to the far
    // corner, exactly as a seated bar's is - that is the correction.
    expect(await textOf('bar-cell-0-2')).toMatch(/5/);

    const notice = await textOf('bar-off-baseline');
    expect(notice).toMatch(/does not reach the baseline/);
    expect(notice).toMatch(/value is still measured from it/);
    // Both causes, neither asserted - a hand can miss a two-pixel target.
    expect(notice).toMatch(/clicked short of the baseline/);
    expect(notice).toMatch(/Span chart/);

    // ⚑ And the cell itself says which bar the note is about, on hover.
    expect(await page.getByTestId('bar-cell-0-2').getAttribute('title')).toMatch(
      /does not reach the baseline/
    );

    // A bar dragged from the baseline reports as it always did, and does not
    // pick up the note meant for its neighbour.
    await dragMarker(150, 400, 150, 250);
    expect(await derivedValue(1)).toBeCloseTo(5, 2);
    expect(await textOf('bar-off-baseline')).toMatch(/1 bar/);
  }, 60000);

  /**
   * ⚑⚑ THE BAR TABLE WAS THE LAST ONE THAT COULD NOT BE EDITED (v2.5).
   *
   * XY, spider and the heatmap have edited through the shared `EditableValue`
   * since v2.3. The blocker here was the MODEL rather than the widget: while a
   * bar's value depended on both corners, typing 7 had no single answer. With
   * the origin owned by the figure there is exactly one - the far corner moves -
   * and the engine half is covered by `barValueEditMovesACorner.test.ts`.
   * What only an e2e can show is that the cell is reachable and says so.
   */
  it('a bar value is edited in place, and the reading is marked as the user\u2019s', async () => {
    await resetWorkspace('bar');
    await calibrateBarStandard();
    await dragMarker(150, 400, 190, 250); // a bar worth 5
    expect(await textOf('bar-cell-0-0')).toMatch(/5/);

    await page.getByTestId('bar-value-0-0-0').dblclick();
    await page.getByTestId('bar-edit-0-0-0').fill('7');
    await page.keyboard.press('Enter');
    await page.waitForTimeout(200);

    // ⚑ The number changed because the DATUM moved: the panel reads it back
    // through the axes, so `7` here means the corner is now at 7.
    // ⚑ And it wears the `[ ]` mark - the user's reading, not the pixels'.
    expect(await textOf('bar-cell-0-0')).toMatch(/\[7\]/);
  }, 60000);

  // ⚑ Since v2.7 every way of getting points is a tool in the Data extraction card (4), greyed in place where it
  // does not apply (David, 2026-10-31), so the empty-table hint names the card and never a tool in it: it cannot
  // recommend a tool the card greys, which is the contradiction 9612378 was written to sweep.
  it('the empty-table hint sends a bar chart to Data extraction (4), naming no tool in it', async () => {
    await resetWorkspace('bar');
    await calibrateBarStandard();
    await page.getByTestId('mode-select').click(); // a tool whose canvas click captures nothing
    const hint = await textOf('no-points');
    expect(hint).toMatch(/Data extraction \(4\)/);
    expect(hint).not.toMatch(/Add points|Auto-extract/i);
  });

  it('...and a Box Plot the same way, never to a tool its card greys', async () => {
    await resetWorkspace('boxplot');
    await calibrateBarStandard();
    await page.getByTestId('mode-select').click();
    const hint = await textOf('no-points');
    expect(hint).not.toMatch(/Add points|Auto-extract/i);
    expect(hint).toMatch(/Data extraction \(4\)/);
  });

  // ⚑⚑ v2.3: STACKING IS ASKED ON THE CALIBRATION CARD, and the Series card's
  // `Stack group` free-text field is GONE. David, having got that field working:
  // *"What does stack groups do that series names does not do???"* - and the
  // measured answer was almost nothing, because its only consumer tested it for
  // non-empty and nothing anywhere read the string. *"THIS is where we should
  // ask if the bars are stacked!"*
  it('⚑⚑ "Stacked bars" is a TYPE now, not a question on Bar', async () => {
    // ⚠️ THIS CASE USED TO ASSERT THE OPPOSITE, and its reason was good at the
    // time: the checkbox sat beside `Horizontal bars` because it was the same
    // KIND of question - one fact about how this figure draws its bars, asked
    // once while you are already answering questions about them.
    //
    // What changed is what the answer DOES. A stacked chart reports a different
    // quantity from the same clicks: a magnitude measured from the segment
    // below, where a Bar reports a position measured from the baseline. That is
    // a type, not a rendering option - the same line v2.5 drew taking floating
    // bars out of Bar. David, after meeting the old behaviour in the app: *"we
    // need to take a whole step back, and actively make stacked bar charts its
    // own major chart type."*
    await resetWorkspace('bar');
    const options = await page.getByTestId('axes-options').textContent();
    expect(await page.getByTestId('calib-option-isStacked').count()).toBe(0);
    expect(options).not.toMatch(/Stacked bars/);
    // The question of the same kind that REMAINS is the one that really is a
    // rendering fact: which way the bars run.
    expect(options).toMatch(/Horizontal bars/);
    // ⚑⚑ AND NOTHING AT ALL ABOUT THE ORIGIN (v2.5). The tick box went first - a
    // bar chart whose bars do not share an origin is a Span chart - and then the
    // typed value, because the walk already clicks that line: `Cat 1` is a point
    // ON the axis the bars stand on. Two controls asking for something measured
    // two steps earlier in the same walk.
    expect(options).not.toMatch(/Bars share a baseline/);
    expect(options).not.toMatch(/Baseline value/);
  });

  it('⚑ the per-series "Stack group" field is gone from every type', async () => {
    // It is not moved or renamed: the whole control is deleted. Any non-empty
    // text behaved identically, so a group NAME was never read by anything.
    await resetWorkspace('bar');
    expect(await page.getByTestId('series-stack-group').count()).toBe(0);
    await calibrateBarStandard();
    expect(await page.getByTestId('series-stack-group').count()).toBe(0);
  });

  it('⚑ a stacked segment reads its own height, on the type that owns it', async () => {
    // ⚑ The engine tests cover the chain; this is the on-screen check that the
    // type is reachable from the picker and reports a height once calibrated.
    await resetWorkspace('stacked');
    await calibrateBarStandard();
    // Baseline (value 0) to value 5: nothing below it, so its base is its own
    // near corner, which is on the baseline - and the height is five.
    await dragMarker(300, 400, 300, 250);
    const derived0 = Number((await textOf('tuple-derived-0')).replace(/[^0-9.eE+-]/g, ''));
    expect(derived0).toBeCloseTo(5, 1);
  });

  it('the "Stacked bars" question is Bar-only -- absent for an XY chart', async () => {
    // ⚑ Asserted with the card EXPANDED, which is how a fresh workspace starts:
    // after calibrating it folds and every option is absent, so the same
    // assertion there would pass for the wrong reason.
    await resetWorkspace('xy');
    expect(await page.getByTestId('calib-option-isLogY').count()).toBe(1);
    expect(await page.getByTestId('calib-option-isStacked').count()).toBe(0);
  });

  // ---- v2.1 CATEGORY TICKS -------------------------------------------------
  // ⚑ The only instrument that can see this at all. The geometry, the fold-out's
  // state machine and the drawn overlay are all unit-tested in engine/, but
  // whether the control is REACHABLE -- rendered, clickable, and routing canvas
  // clicks to edge placement instead of dropping a data point -- exists only
  // here. A user who cannot find it has no feature.

  it('⚑⚑ the category axis is part of the WALK - the step asks for it by name', async () => {
    await resetWorkspace('bar');
    // Two value-axis clicks, and the walk is NOT over: a bar chart has two axes.
    await markDataArea(100, 100, 500, 400); // the card asks for the data area first (v2.7)
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    expect(await page.getByTestId('calib-chip-c1').count()).toBe(1);
    // ⚑ v2.7: the walk asks for the first category's tick mark by name; nothing is offered in its place.
    expect(await textOf('tips-bar')).toContain('3/4 - Cat 1');
    expect(await textOf('tips-bar')).toContain("Click where the FIRST category's tick mark meets the axis line");
  });

  /**
   * ⚑⚑⚑ GATE 4: THIS WALK CLICKS ONLY WHAT A PROMPT ON SCREEN TELLS IT TO.
   *
   * The previous version of this test reused P1 as the axis start, because the
   * card did - and that is precisely how a category axis came to run diagonally
   * across David's figure while every instrument reported green. Each click
   * below is the click its own step asks for, and nothing else.
   */
  it('⚑⚑⚑ THE WALK: two value clicks, two category clicks, and a count', async () => {
    await resetWorkspace('bar');
    await markDataArea(100, 100, 500, 400); // the card asks for the data area first (v2.7)
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');

    // "Click where the FIRST category's tick mark meets the axis line" (four categories between x 100 and 500: tick marks at 150..450)
    await clickAt(150, 400);
    expect(await textOf('tips-bar')).toContain("Click where the LAST category's tick mark meets the axis line");

    // "…then enter how many CATEGORIES the figure has"
    await clickAt(450, 400);
    await confirmValue('4');
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);

    // The stage is named, and it reports the count the CALIBRATION declared.
    expect(await textOf('category-ticks-summary')).toBe('4 categories');
    // ...and says the count only there (the walk notes, "The Categories stage laid out in rows").
    expect(await page.getByTestId('category-declared').count()).toBe(0);
  });

  it('⚑⚑ E2: the ending marks the categories, and the finished card is ONE row', async () => {
    await resetWorkspace('bar');
    await calibrateBarStandard();
    // Disabled is never the same as absent: a greyed control says "this is what
    // comes next", a missing one says nothing at all. Here it is ready.
    const ending = page.getByTestId('category-read');
    expect(await ending.textContent()).toBe('Mark categories');
    await ending.click();
    await page.waitForTimeout(150);
    // David's own line: "> Calibration *Calibrated check* *categories marked
    // check* [reset calibration]".
    expect(await textOf('calibrated-status')).toBe('Calibrated ✓');
    expect(await textOf('second-stage-status')).toBe('Categories marked ✓');
  });

  it('⚑ unfolding a FINISHED card shows BOTH stages at once - the review view', async () => {
    await resetWorkspace('bar');
    await calibrateBarStandard();
    await page.getByTestId('category-read').click();
    await page.waitForTimeout(150);
    await page.getByTestId('calib-fold').click();
    await page.waitForTimeout(150);
    // Stage 1's walk AND stage 2's controls, together - exactly the heatmap's
    // rule: while you are working the card is a workspace and shows the step you
    // are on; once done it is a RECORD and shows everything it recorded.
    expect(await page.getByTestId('calib-chip-p1').count()).toBe(1);
    expect(await page.getByTestId('categories-card').count()).toBe(1);
  });

  // ⚑⚑ The walk notes, "The calibration card in one layout, three states" (David, 2026-11-07: "I approve, I like
  // this"). Gate 4: every click is the one a prompt on screen asks for, as in THE WALK above.
  it('⚑⚑ the calibration card in three states: calibrating, the Categories step on the heading, done', async () => {
    await resetWorkspace('bar');
    await markDataArea(100, 100, 500, 400);
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    await clickAt(150, 400);
    await clickAt(450, 400);
    await confirmValue('4');

    // Calibrating, open: the next step named last, in grey, after the calibration's own settings.
    expect(await textOf('next-stage-line')).toBe('Categories: next, after Calibrate');
    const options = await page.getByTestId('axes-options').boundingBox();
    const next = await page.getByTestId('next-stage-line').boundingBox();
    expect(next!.y).toBeGreaterThan(options!.y);
    expect(await page.getByTestId('category-read').count()).toBe(0);

    // Calibrate opens the card straight into the Categories step.
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    expect(await page.getByTestId('calib-fold').getAttribute('title')).toBe('Fold calibration');
    expect(await textOf('calibrated-status')).toBe('Calibrated ✓');
    expect(await textOf('category-ticks-summary')).toBe('4 categories');
    expect(await textOf('category-read')).toBe('Mark categories');
    const middle = (b: { y: number; height: number } | null) => b!.y + b!.height / 2;
    const status = await page.getByTestId('calibrated-status').boundingBox();
    const ending = await page.getByTestId('category-read').boundingBox();
    const reset = await page.getByTestId('reset-calibration').boundingBox();
    expect(Math.abs(middle(ending) - middle(status))).toBeLessThanOrEqual(4);
    expect(ending!.x).toBeLessThan(reset!.x);
    expect(await page.getByTestId('categories-card').count()).toBe(1);
    for (const gone of ['calib-chip-p1', 'axes-options', 'next-stage-line', 'category-series-count']) {
      expect(await page.getByTestId(gone).count(), gone).toBe(0);
    }

    // Folded: the rows go, the heading stays as it is.
    await page.getByTestId('calib-fold').click();
    await page.waitForTimeout(150);
    expect(await page.getByTestId('categories-card').count()).toBe(0);
    expect(await textOf('category-ticks-summary')).toBe('4 categories');
    expect(await page.getByTestId('category-read').isVisible()).toBe(true);

    // Mark categories: the card folds to one line, and no tool is picked.
    await page.getByTestId('category-read').click();
    await page.waitForTimeout(150);
    expect(await textOf('second-stage-status')).toBe('Categories marked ✓');
    expect(await page.getByTestId('category-ticks-summary').count()).toBe(0);
    expect(await page.getByTestId('category-read').count()).toBe(0);
    expect(await page.getByTestId('categories-card').count()).toBe(0);
    expect(await page.getByTestId('mode-calibrate').getAttribute('aria-pressed')).toBe('false');
  });

  it('⚑⚑ the tick convention is the HEATMAP\'s words, and switching it moves the marks', async () => {
    await resetWorkspace('bar');
    await calibrateBarStandard();
    // ⚑ The helper picks Place points, which folds the card; the Categories rows show on an open card (2026-11-07).
    await page.getByTestId('calib-fold').click();
    await page.waitForTimeout(150);
    // `Boundaries` / `Centres` - not a second vocabulary for one fact.
    expect(await page.getByTestId('category-convention-edge').count()).toBe(1);
    expect(await page.getByTestId('category-convention-centred').count()).toBe(1);
    await page.getByTestId('category-convention-centred').check();
    await page.waitForTimeout(150);
    expect(await page.getByTestId('category-convention-centred').isChecked()).toBe(true);
  });

  it('⚑ E6: the drag fact survives as the convention control\'s tooltip, not as prose', async () => {
    await resetWorkspace('bar');
    await calibrateBarStandard();
    // ⚑ The helper picks Place points, which folds the card; the Categories rows show on an open card (2026-11-07).
    await page.getByTestId('calib-fold').click();
    await page.waitForTimeout(150);
    expect(await page.getByTestId('category-convention-edge').getAttribute('title')).toContain('Drag');
  });

  /**
   * ⚑⚑ THE DEFAULT WALK IS THREE CLICKS, because the value origin is OFFERED as
   * the category axis's first end. David: *"I think that we can offer to reuse
   * the lowest point on the Y axis as the first point for the Category axis as
   * well... It is the same mechanism as for XY-graphs."*
   *
   * ⚑ It IS that mechanism - `commonOrigin`, with its own checkbox - and not the
   * seed that was deleted this morning. The difference is what is on screen: a
   * checkbox you can untick, a named step with its own chip and handle, and a
   * far end that is still a step of the walk with its own prompt.
   */
  it('⚑⚑ offers no common origin (v2.7): Cat 1 is a category tick mark, clicked on its own', async () => {
    await resetWorkspace('bar');
    expect(await page.getByTestId('common-origin').count()).toBe(0);
    await markDataArea(100, 100, 500, 400); // the card asks for the data area first (v2.7)
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    expect(await textOf('tips-bar')).toContain('3/4 - Cat 1');
    expect(await textOf('calib-chip-c1')).toContain('click image');
  });

  /**
   * ⚑⚑ THE ANSWER BELONGS TO THE FIGURE YOU ANSWERED IT ABOUT.
   *
   * David, 2026-08-29, driving Box Plot for the website shot: *"I think we need
   * to review this common origin checkbox for all graphs. Because it is
   * inconsistent ... Sometimes it is offered checked, and sometimes unchecked."*
   *
   * MEASURED: it was one session-wide boolean, `useState(true)`, whose only
   * writer was the checkbox's own onChange. No per-type default, no reset on a
   * graph-type change or a new figure - so the box opened showing whatever you
   * last left it at on a DIFFERENT chart, which is exactly what "sometimes
   * checked, sometimes unchecked" describes. Whether two axes meet is a fact
   * about the figure in front of you, and an answer about another one is not a
   * default, it is a leftover.
   */
  it('⚑⚑ a declined common origin does not follow you to the next graph type', async () => {
    // (on XY and Histogram since v2.7: the bar family has no common origin)
    await resetWorkspace('xy');
    await declineCommonOrigin();
    expect(await page.getByTestId('common-origin').isChecked()).toBe(false);
    // Switch graph type on the same image, which is the door David came through.
    await page.getByTestId('axes-type-trigger').click();
    await page.getByTestId('axes-option-histogram').click();
    expect(
      await page.getByTestId('common-origin').isChecked(),
      'the new type offers its own default, not the last one you declined'
    ).toBe(true);
  });

  it('ticking common origin while standing on the reusing step adopts the pixel', async () => {
    // ⚑⚑ THE DEFECT THIS FIXES: the reuse used to run only inside
    // `confirmDataValue`, so the checkbox was read once, at the instant the walk
    // stepped FORWARD onto Cat 1. Tick it while already standing there -- which
    // is where the card leaves you -- and nothing was listening, while the label
    // went on saying P1 and Cat 1 are the same point. David, driving Box Plot:
    // *"I ticked the box common origin, and it still wants the point."*
    // (Driven on XY since v2.7, where Y1 shares X1's corner: the bar family has no common origin.)
    await resetWorkspace('xy');
    await declineCommonOrigin();
    await markDataArea(100, 100, 500, 400); // the card asks for the data area first (v2.7)
    await clickAt(200, 400);
    await confirmValue('0');
    await clickAt(400, 400);
    await confirmValue('10');
    // Standing on Y1 with the offer declined: the walk wants a third click.
    expect(await textOf('tips-bar')).toContain('3/4 - Y1');
    expect(await textOf('calib-chip-y1')).toContain('click image');
    // Now accept it, here, without stepping anywhere.
    await page.getByTestId('common-origin').check();
    expect(await textOf('calib-chip-y1')).not.toContain('click image');
  });

  it("selecting a cell in another series' column and pressing Del deletes THAT series' point", async () => {
    // ⚑⚑ THE DEFECT, from the 2026-08-29 pre-tag audit. `selectCell`'s
    // Select-mode branch passed the clicked cell's pixel index into the marquee
    // set WITHOUT its series, and everything that reads that set - the canvas
    // ring, arrow-nudge, Del - interprets it against the ACTIVE series. So
    // clicking a non-active column and pressing Del deleted the active series'
    // point at the same index, and the ring landed on a real point, so nothing
    // looked wrong. The block comment two lines above claimed this was fixed; it
    // was fixed on the other branch only.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    // Series 1: two points.
    await clickAt(150, 150);
    await clickAt(180, 180);
    // Series 2: two points.
    await addSeries();
    await clickAt(220, 220);
    await clickAt(250, 250);
    // Work on Series 1 again, so the ACTIVE series is not the one we click.
    await page.getByTestId('series-select').selectOption('0');
    expect(await page.getByTestId('series-select').inputValue()).toBe('0');

    await page.getByTestId('mode-select').click();
    // Click Series 2's first cell, then delete.
    await page.getByTestId('data-cell-1-0-0').click();
    await page.keyboard.press('Delete');
    await page.waitForTimeout(120);

    // Series 2 lost the point; Series 1 kept both.
    await page.getByTestId('series-select').selectOption('1');
    expect(await textOf('series-select')).toContain('Series 2 (1)');
    await page.getByTestId('series-select').selectOption('0');
    expect(await textOf('series-select')).toContain('Series 1 (2)');
  });

  it('unticking common origin puts back a step that takes a value', async () => {
    // ⚑⚑ THE HALF 0d92407 MISSED. `reuseStepPixel` recorded the reuse only on
    // the VALUELESS branch, so on XY - where the shared step Y1 takes a typed
    // value - `withdrawReusedPixels` found nothing, returned false, and the
    // untick left Y1 sitting on X1's pixel with a prefilled value nobody placed
    // while the checkbox read unticked. `Reset calibration` was the only exit.
    await resetWorkspace('xy');
    await markDataArea(100, 100, 400, 250); // the card asks for the data area first (v2.7)
    await clickAt(200, 400);
    await confirmValue('0');
    await clickAt(400, 400);
    await confirmValue('10');
    // The offer has taken X1's pixel for Y1 and prefilled it.
    expect(await textOf('tips-bar')).toContain('3/4 - Y1');
    expect(await textOf('calib-chip-y1')).not.toContain('click image');
    // Take it back.
    await page.getByTestId('common-origin').uncheck();
    expect(await textOf('tips-bar')).toContain('3/4 - Y1');
    expect(await textOf('calib-chip-y1')).toContain('click image');
  });

  it('ticking common origin does not discard a pixel you placed by hand', async () => {
    // ⚑⚑ The offer's own guard tests `placed[to]`, and a hand-clicked pixel that
    // has not been confirmed yet is NOT in `placed` - it is pending. The forward
    // entrance was safe by construction; the checkbox entrance was not, and it
    // threw the click and the typed value away with no way back: undo cannot
    // restore a pending pixel, because a pending pixel is never committed.
    await resetWorkspace('xy');
    await declineCommonOrigin();
    await markDataArea(200, 200, 400, 400); // the card asks for the data area first (v2.7)
    await clickAt(200, 400);
    await confirmValue('0');
    await clickAt(400, 400);
    await confirmValue('10');
    // Place Y1 BY HAND, somewhere the offer would never have put it, and start
    // typing its value.
    await clickAt(200, 200);
    await page.locator('[data-testid="data-value-input"]').click({ timeout: 5000 });
    await page.keyboard.type('5');
    await page.getByTestId('common-origin').check();
    // ⚑ The prefill is the tell: adopting X1's pixel would overwrite the box
    // with X1's own value. The user's typed 5 must survive, and so must the
    // pixel under it.
    expect(await page.locator('[data-testid="data-value-input"]').inputValue()).toBe('5');
    expect(await textOf('tips-bar')).toContain('3/4 - Y1');
  });

  it('ticking common origin where nothing is shared leaves your typed value alone', async () => {
    // ⚑⚑ The tick branch used to write unconditionally. On a step where no pair
    // applies it blanked the value box, and Confirm then went silently inert
    // because confirmCalibrationValues refuses a values array shorter than the
    // step's fields. It also pushed a history entry for a document that had not
    // changed, clearing the redo branch and marking the project dirty.
    // (on XY since v2.7: the bar family has no common origin)
    await resetWorkspace('xy');
    await declineCommonOrigin();
    await markDataArea(100, 100, 500, 400); // the card asks for the data area first (v2.7)
    await clickAt(200, 400);
    await page.locator('[data-testid="data-value-input"]').click({ timeout: 5000 });
    await page.keyboard.type('7');
    // X1 shares nothing - the pair is x1 -> y1 - so this tick must be a no-op.
    await page.getByTestId('common-origin').check();
    expect(await page.locator('[data-testid="data-value-input"]').inputValue()).toBe('7');
    await page.locator('[data-testid="confirm-data-value"]').click({ timeout: 5000 });
    await page.waitForTimeout(100);
    expect(await textOf('tips-bar')).toContain('2/4 - X2');
  });

  it('is absent on a graph type with no categories', async () => {
    await resetWorkspace('xy');
    expect(await page.getByTestId('category-ticks-panel').count()).toBe(0);
  });

  /**
   * ⚑⚑ THE ENTRY BUTTON, THE COUNT BOX, `Re-place axis` AND `Remove ticks` ARE
   * GONE, and this asserts their absence rather than trusting the diff. Each was
   * a control on a fold-out that no longer exists: the stage is not optional, so
   * there is nothing to enter; the count is declared on the second category
   * click, so it is never re-collected; and an axis end is a calibration handle,
   * dragged where it stands like every other one.
   */
  it('⚑⚑ the fold-out\'s controls are absent, not merely restyled', async () => {
    await resetWorkspace('bar');
    await calibrateBarStandard();
    for (const id of ['category-mark-start', 'category-count', 'category-replace-axis', 'category-remove-ticks', 'category-ticks-toggle', 'category-why']) {
      expect(await page.getByTestId(id).count(), `${id} must be gone`).toBe(0);
    }
  });
});

describe('Workspace: Bar auto-extract by colour (v2.0 Phase 7)', () => {
  /** Open the bundled bar example's REAL calibration as a project -- same
   * technique as the spider suite's openSpiderTruthProject (see its own
   * comment for why this is built in-process rather than driven through
   * canvas clicks): the fixture is the app's own sample figure, calibrated
   * on the anchors its truth file publishes, so what is under test here is
   * the trace, not the clicking path (covered thoroughly elsewhere). */
  async function openBarTruthProject() {
    const fixture = (() => {
      const session = new CalibrationSession(BAR_AXES_CONFIG);
      const { p1, p2, c1, c2 } = barTruth.calibration.anchors;
      session.handleCalibrationClick(p1.px, p1.py);
      session.confirmCalibrationValues([String(p1.value)]);
      session.handleCalibrationClick(p2.px, p2.py);
      session.confirmCalibrationValues([String(p2.value)]);
      // ⚑ THE CATEGORY AXIS, from the truth file's own MEASURED anchors - the
      // first and last category's tick marks (v2.7), with the count on the second.
      // A bar chart has two axes and its truth has to describe both (v2.3).
      session.handleCalibrationClick(c1.px, c1.py);
      session.handleCalibrationClick(c2.px, c2.py);
      session.confirmCalibrationValues([String(c2.value)]);
      if (!session.runCalibration()) throw new Error('fixture calibration failed');
      const png = path.join(REPO_ROOT, 'samples/bar-tensile-strength.png');
      const result = serializeProject(
        session,
        `data:image/png;base64,${fs.readFileSync(png).toString('base64')}`,
        'bar-tensile-strength.png'
      );
      if ('error' in result) throw new Error(`fixture build failed: ${result.error}`);
      const filePath = path.join(os.tmpdir(), `plottracer-bar-truth-${process.pid}.json`);
      fs.writeFileSync(filePath, JSON.stringify(result), 'utf8');
      return filePath;
    })();

    try {
      await app.evaluate(({ dialog }, p) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
      }, fixture);
      await page.getByTestId('open-project').click();
    } finally {
      // Restore immediately, so a failure here cannot silently re-point every
      // later test's Open dialog at this fixture.
      await app.evaluate(({ dialog }, p) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
      }, SAMPLE_IMAGE);
    }
    await waitForImageFitted();
  }

  it('finds every bar by its OWN colour and recovers the published values -- not a midpoint', async () => {
    // ⚑ The whole pipeline against ground truth: the app's OWN sample figure,
    // opened for real, calibrated on the anchors its truth file publishes,
    // traced by the navy the figure's own bars are drawn in (#1f4e79, sampled
    // directly off the PNG), compared with the values the figure states. Six
    // bars from 165 to 400 MPa, so a reading that was secretly a midpoint
    // (the exact defect `59f94a6` refused rather than ship) would miss by
    // roughly HALF its bar's height -- tens of MPa, not a rounding error.
    //
    // Blobs come back in scan order (top-to-bottom, i.e. roughly tallest-first),
    // not left-to-right category order, so the comparison sorts both sides
    // rather than zipping index-for-index against barTruth's series.
    await openBarTruthProject();
    expect(await textOf('calibrated-status')).toBe('Calibrated ✓');

    await selectAutoExtract('colour');
    await page.getByTestId('color-trace-color').fill('#1f4e79');
    await page.getByTestId('color-trace-tolerance').fill('60');
    // Filters out the small same-colour noise (axis ticks, a stray swatch)
    // the real PNG carries alongside its six actual bars -- verified against
    // the image directly: every real bar's equivalent diameter is >100px,
    // every noise speck's is under 6px.
    await page.getByTestId('color-trace-min-blob').fill('30');
    await page.getByTestId('color-trace-run').click();
    await page.waitForTimeout(300);

    expect(await textOf('color-trace-info')).toMatch(/Placed 6 bars/);

    const read: number[] = [];
    for (let i = 0; i < 6; i++) {
      read.push(Number((await textOf(`tuple-derived-${i}`)).replace(/[^0-9.eE+-]/g, '')));
    }
    read.sort((a, b) => a - b);
    const published = barTruth.series[0]!.points.map((p) => p.value).sort((a, b) => a - b);
    const range = barTruth.axes.y.max - barTruth.axes.y.min;
    for (let i = 0; i < published.length; i++) {
      // Within 3% of the axis's own range -- generous for anti-aliased bar
      // edges, far tighter than the ~50% a midpoint-reading defect would miss by.
      expect(
        Math.abs(read[i]! - published[i]!),
        `sorted index ${i}: read ${read[i]}, published ${published[i]}`
      ).toBeLessThan(range * 0.03);
    }
  }, 60000);

  it('gives the series the colour it was traced from, same as every other By-colour trace', async () => {
    await openBarTruthProject();
    await selectAutoExtract('colour');
    await page.getByTestId('color-trace-color').fill('#1f4e79');
    await page.getByTestId('color-trace-tolerance').fill('60');
    await page.getByTestId('color-trace-min-blob').fill('30');
    await page.getByTestId('color-trace-run').click();
    await page.waitForTimeout(300);
    expect(await textOf('color-trace-info')).toMatch(/Placed [1-9]/);

    await page.getByTestId('series-color-button').click();
    expect(await page.getByTestId('series-color').inputValue()).toBe('#1f4e79');
  }, 60000);

  /**
   * ⚑⚑ THE SWATCH ANSWERS "WHICH SERIES AM I FILLING" AT THE GESTURE THAT
   * DECIDES IT. David, 2026-09-12, after hand-recolouring four series on a
   * stacked figure: *"When we read a color for a series, we should change the
   * series color to that color."* The trace already adopted its ink, but only
   * AFTER the trace - so between pipette and Trace the swatch beside the series
   * name disagreed with the mask painted over the figure.
   */
  it('picking a colour puts it on an empty series straight away, before any trace', async () => {
    await openBarTruthProject();
    await selectAutoExtract('colour');
    await page.getByTestId('data-extraction-card').waitFor({ state: 'visible' });
    await page.getByTestId('color-trace-eyedropper').click();
    await page.getByTestId('eyedropper-hint').waitFor({ state: 'visible' });

    await refreshCanvasBox();
    await clickAt(600, 320);
    await page.waitForTimeout(150);

    const picked = (await page.getByTestId('color-trace-color').inputValue()).toLowerCase();
    await page.getByTestId('series-color-button').click();
    expect(
      (await page.getByTestId('series-color').inputValue()).toLowerCase(),
      'the swatch should already wear the colour the pipette read'
    ).toBe(picked);
  }, 60000);

  /**
   * ⚑⚑ AND IT STOPS AT A SERIES THAT ALREADY HOLDS READINGS, which is not a
   * hedge: `tracingADifferentColour` measures "is this a different curve" FROM
   * the series' own swatch. Adopting a picked colour over readings taken from
   * another one would answer the question by overwriting the evidence, and the
   * offer that saves a grouped bar chart from being ruined would never fire
   * again.
   */
  it('leaves the swatch alone once the series holds readings, so the new-colour offer still fires', async () => {
    await openBarTruthProject();
    await selectAutoExtract('colour');
    await page.getByTestId('color-trace-color').fill('#1f4e79');
    await page.getByTestId('color-trace-tolerance').fill('60');
    await page.getByTestId('color-trace-min-blob').fill('30');
    await page.getByTestId('color-trace-run').click();
    await page.waitForTimeout(300);
    expect(await textOf('color-trace-info')).toMatch(/Placed [1-9]/);

    await page.getByTestId('color-trace-eyedropper').click();
    await page.getByTestId('eyedropper-hint').waitFor({ state: 'visible' });
    await refreshCanvasBox();
    await clickAt(600, 320);
    await page.waitForTimeout(150);

    await page.getByTestId('series-color-button').click();
    expect(
      (await page.getByTestId('series-color').inputValue()).toLowerCase(),
      'the swatch must still name the colour these readings came from'
    ).toBe('#1f4e79');
  }, 60000);
});

describe('Workspace: Candlestick', () => {
  /**
   * ⚑⚑ A WALKTHROUGH TEST MAY ONLY CLICK WHAT A PROMPT ON SCREEN TELLS IT TO
   * CLICK (CLAUDE.md, gate 4). So this reads the tips bar at every step and
   * clicks the slot it NAMES, rather than a pixel list the author already knew
   * the meaning of. If the prompt ever stops naming the next slot, this fails at
   * the click rather than eight steps later.
   */
  async function calibrateCandlestick(categories = 4) {
    await markDataArea(100, 100, 500, 400);
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    await clickCategoryTicks([100, 400], [500, 400], categories);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    // ⚑ Calibrate picks no tool since v2.7 (David, 2026-11-01); the callers place points next, so the helper
    // does what that user does next.
    await pickTool('place-point');
  }

  it('asks for four marks by name, and draws the candle only when all four are placed', async () => {
    await resetWorkspace('candlestick');
    await calibrateCandlestick();

    // The card names the first slot before any mark is placed - the walk is
    // discoverable without knowing that a candle has four points.
    expect(await textOf('tips-bar')).toMatch(/the low.*new candle/);
    expect(await textOf('candlestick-glyph-count')).toBe('0');

    // Open at 2, High at 4, Low at 1, Close at 3 - a RISING candle.
    // ⚑⚑ BOTTOM-UP, which is what the prompt now asks for and what the box
    // plot's own walk teaches. Screen y runs DOWN, so ascending value is
    // descending y: 370, 340, 310, 280.
    const pys = [370, 340, 310, 280];
    const labels = ['the low', 'the lower body edge', 'the upper body edge', 'the high'];
    for (let i = 0; i < pys.length; i++) {
      // ⚑ Gate 4: the test clicks what the prompt names, and nothing else. The
      // old walk asked for "Open" - a slot whose position depends on a
      // direction nobody has established yet - and passed only because it was
      // written by someone who already knew the answer.
      expect(await textOf('tips-bar')).toContain(labels[i]!);
      await clickAt(300, pys[i]!);
      // ⚑ Three of four draws nothing: a body between two marks and a wick to
      // nowhere would be a picture of a reading nobody took.
      expect(await textOf('candlestick-glyph-count')).toBe(i < pys.length - 1 ? '0' : '1');
    }
  });

  it('⚑⚑ takes its direction from the figure, not from the click order', async () => {
    // ⚠️ THIS TEST USED TO PROVE THE OPPOSITE, and the change is the point.
    // It clicked the same four marks in two orders and asserted that the
    // overlay told them apart - which made the USER the colour-reader, and
    // cost the bottom-up consistency the box plot teaches one type along.
    // David: "Is it not dependant on the color?" It is: the two body edges are
    // geometrically indistinguishable, so no click order can carry the fact.
    await resetWorkspace('candlestick');
    await calibrateCandlestick();

    // The bottom-up walk. On a figure with no candle ink under it there is ONE
    // body appearance, so every candle reads the same way - which is exactly
    // what a chart whose periods all rose looks like.
    await clickAt(300, 370);
    await clickAt(300, 340);
    await clickAt(300, 310);
    await clickAt(300, 280);
    expect(await textOf('candlestick-directions')).toBe('rising');

    // ⚑ And the one control a candlestick figure can need: the reader saying
    // our reading of its colour convention is backwards. It is on screen, so
    // a wrong default is correctable rather than silent.
    await page.click('[data-testid="candle-flip"]');
    // ⚑ POLLED, because the flip is applied by re-READING THE FIGURE, not by
    // toggling a label. The declaration goes to the axes, an effect re-reads
    // every candle's colour against it, and the overlay follows - so the answer
    // arrives a render after the click rather than during it.
    // ⚠️ This read once and passed for as long as the machine was quick enough.
    // It failed on a loaded full-board run and passed in isolation, which is the
    // signature of a race in the TEST: the app was always going to take a tick,
    // and the assertion was betting it would not.
    await expect
      .poll(() => textOf('candlestick-directions'), { timeout: 10000 })
      .toBe('falling');
    // it swaps Open and Close in every candle, so it is one step: undone alone, and the candle stays whole
    await page.getByTestId('undo').click();
    await expect.poll(() => textOf('candlestick-directions'), { timeout: 10000 }).toBe('rising');
    expect(await page.getByTestId('candle-flip').isChecked()).toBe(false);
    expect(await textOf('candlestick-glyph-count')).toBe('1');
  });

  it('files its four values under a category, in the table the rest of the family uses', async () => {
    await resetWorkspace('candlestick');
    await calibrateCandlestick();
    // ⚠️ THESE CLICKS WERE THE PRE-`c8cebe1` ORDER (340, 280, 370, 310 - Open,
    // High, Low, Close) for two commits after the walk was rebuilt bottom-up,
    // and the test could not see it: the assertions below were `toContain` over
    // the WHOLE table text, so no heading was ever tied to its value and every
    // number under the wrong word passed. Under the shipped walk those clicks
    // record a body that escapes its own high and low - the incoherent candle
    // `candlestickGlyph.test.ts` exists to name.
    // ⚑ Gate 4: bottom-up, what the prompt asks for. 370, 340, 310, 280.
    for (const py of [370, 340, 310, 280]) await clickAt(300, py);

    // ⚑ The SHARED category table, not a panel of its own - the same one Bar,
    // Span and Box Plot fill. Its headings are the type's four named values.
    //
    // ⚑ THE VALUE COLUMNS ARE THE LAST FOUR, in both rows. The head is two rows
    // deep once a type names more than one value per datum - the series spans
    // the top, its value names sit beneath - so a flat index into `th` does not
    // line up with a body row's cells. The tail does, and it is the part this
    // test is about.
    const table = page.getByTestId('points-table');
    const headings = (await table.locator('thead th').allInnerTexts()).map((h) => h.trim()).slice(-4);
    expect(headings, 'the table names the type’s four values').toEqual(['Low', 'Open', 'Close', 'High']);

    // ⚑ The row the candle actually landed in - x=300 is the middle band of a
    // three-category axis, and the empty rows either side are the categories
    // nobody has marked yet, which is a real state and not this test's subject.
    const rows = await table.locator('tbody tr').all();
    const filled: string[][] = [];
    for (const row of rows) {
      // ⚑ `#` and `Category` lead, so the values are the four after them.
      // ⚑ And the row's delete control lives INSIDE the last value's cell -
      // deliberately, so the gesture sits on the row it deletes - which means
      // that cell's text reads `4✕`. Stripped here rather than matched loosely:
      // this test is about which value sits under which name, and a substring
      // match is exactly the blindness it was written to remove.
      const cells = (await row.locator('td').allInnerTexts())
        .map((c) => c.replace('✕', '').trim())
        .slice(2, 6);
      if (cells.some((c) => c !== '' && c !== '-')) filled.push(cells);
    }
    expect(filled.length, 'exactly one category was marked').toBe(1);

    // ⚑⚑ EACH VALUE UNDER ITS OWN HEADING. (400 - py) / 30 * 10, so the low
    // reads 1, the lower body edge 2, the upper 3 and the high 4 - and with one
    // body appearance under the marks the candle reads as rising, which is what
    // puts the LOWER edge under `Open`.
    expect(Object.fromEntries(headings.map((h, i) => [h, filled[0]![i]]))).toEqual({
      Low: '1',
      Open: '2',
      Close: '3',
      High: '4',
    });
  });

  it('refuses error bars at the tool, naming what it already reports', async () => {
    await resetWorkspace('candlestick');
    await calibrateCandlestick();
    // ⚑ The shipped walk, bottom-up - the same four marks the test above makes.
    for (const py of [370, 340, 310, 280]) await clickAt(300, py);
    // ⚑ Greyed WITH ITS REASON on hover, rather than silently ignoring a drag -
    // the refusal fires at the gesture, not eight steps later.
    const tool = page.getByTestId('mode-error-bars');
    expect(await tool.isDisabled()).toBe(true);
    // ⚑ A disabled <button> suppresses its own tooltip in Chromium, so the
    // reason rides on `aria-label` - which is what a screen reader gets too.
    expect(await tool.getAttribute('aria-label')).toMatch(/four measured values/);
  });
});

describe('Workspace: Box Plot / Point Groups', () => {
  // Same P1=0 @ (300,400), P2=10 @ (300,100) vertical scale as the plain Bar
  // block above. Data-point clicks deliberately avoid py=400/py=100 exactly --
  // landing on an already-placed calibration handle's own pixel is consumed
  // by that Konva shape instead of reaching the canvas background (the same
  // trap checkpoint 18's Polar tests hit, see this file's other describe
  // blocks). Five clicks at py = 385,355,325,295,265 read back exactly
  // 0.5,1.5,2.5,3.5,4.5 -- (400-py)/30*10 -- one per Whisker Lo/Q1/Median/Q3/Whisker Hi group.
  async function calibrateBarStandard(categories = 4) {
    await markDataArea(100, 100, 500, 400);
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    // ⚑⚑ …AND THE CATEGORY AXIS, which is the other half of the same walk since
    // v2.3: a bar chart has two axes, and only one of them used to be
    // calibrated. `Cat 1` takes no typed value; `Cat n` carries the count.
    // ⚑ The axis runs x 100..500 - which is what the band arithmetic in these tests
    // is measured against - and the clicks are its first and last tick marks (v2.7).
    await clickCategoryTicks([100, 400], [500, 400], categories);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    // ⚑ Calibrate picks no tool since v2.7 (David, 2026-11-01); the callers place points next, so the helper
    // does what that user does next.
    await pickTool('place-point');
  }

  it('is a first-class dropdown type (checkpoint 107): selecting it auto-carries the groups, no hidden toggle', async () => {
    // The discoverable path David asked for -- pick "Box Plot" in the graph-type
    // selector and the Whisker Lo/Q1/Median/Q3/Whisker Hi capture is already the active shape,
    // so the legacy "Box Plot Groups" toggle is neither shown nor needed.
    await resetWorkspace('boxplot');
    // The legacy toggle is a top-bar button, gated on config.id==='bar' -- absent
    // for the 'boxplot' config, which already has its groups.
    expect(await page.getByTestId('apply-box-plot-groups').count()).toBe(0);

    await calibrateBarStandard();
    // The tips bar names the slot once calibrated. That the groups were
    // active from the start is what makes it read "new box" immediately,
    // with no toggle click in between.
    expect(await textOf('tips-bar')).toMatch(/Whisker Lo.*new box/);
    // No refreshCanvasBox: unlike the toggle path, nothing appears/disappears
    // above the canvas here -- the groups were present from the start.
    const pys = [385, 355, 325, 295, 265];
    for (let i = 0; i < pys.length; i++) {
      await clickAt(300, pys[i]!);
      expect(await textOf('box-plot-glyph-count')).toBe(i < pys.length - 1 ? '0' : '1');
    }
  });

  it('files 5 clicks into one tuple, the tips bar and table tracking the cursor, then rolls over to a new box', async () => {
    await resetWorkspace('boxplot');
    await calibrateBarStandard();

    expect(await textOf('tips-bar')).toMatch(/Whisker Lo.*new box/);
    expect(await textOf('box-plot-glyph-count')).toBe('0'); // no complete tuple yet

    const pys = [385, 355, 325, 295, 265];
    const nextLabels = ['Q1', 'Median', 'Q3', 'Whisker Hi', 'Whisker Lo'];
    for (let i = 0; i < pys.length; i++) {
      await clickAt(300, pys[i]!);
      const status = await textOf('tips-bar');
      expect(status).toContain(nextLabels[i]);
      expect(status).toMatch(i < pys.length - 1 ? /box 1/ : /new box/);
      // The box-and-whisker glyph (checkpoint 22) only appears once all 5
      // groups of a tuple are filled -- not partway through.
      expect(await textOf('box-plot-glyph-count')).toBe(i < pys.length - 1 ? '0' : '1');
    }

    const tableText = await textOf('points-table');
    // The grouped table formats values with fmtValue (up to 6 sig figs, no
    // trailing zeros) to match the histogram table and the main spreadsheet.
    expect(tableText).toContain('0.5');
    expect(tableText).toContain('1.5');
    expect(tableText).toContain('2.5');
    expect(tableText).toContain('3.5');
    expect(tableText).toContain('4.5');
  });

  it('removeLastPoint clears the tuple slot and walks the cursor back', async () => {
    await resetWorkspace('boxplot');
    await calibrateBarStandard();

    await clickAt(300, 385); // Min
    await clickAt(300, 355); // Q1
    expect(await textOf('tips-bar')).toContain('Median');

    // Del in Place Point mode deletes the active (newest) point; for the last
    // point it routes through removeLastPoint, preserving the group cursor walk-back.
    await page.keyboard.press('Delete');
    await page.waitForTimeout(100);

    expect(await textOf('tips-bar')).toMatch(/Q1.*box 1/);
    const tableText = await textOf('points-table');
    expect(tableText).toContain('0.5'); // Min still filled (fmtValue formatting)
    expect(tableText).not.toContain('1.5'); // Q1 slot cleared back to '-'
  });

  it('removing a point from a complete tuple makes its box-and-whisker glyph disappear again', async () => {
    await resetWorkspace('boxplot');
    await calibrateBarStandard();

    for (const py of [385, 355, 325, 295, 265]) {
      await clickAt(300, py);
    }
    expect(await textOf('box-plot-glyph-count')).toBe('1');

    await page.keyboard.press('Delete');
    await page.waitForTimeout(100);
    expect(await textOf('box-plot-glyph-count')).toBe('0');
  });

  /** Which category row actually carries a reading - found from the table
   *  rather than assumed, since the figure's geometry decides it. */
  async function bandWithAReading(): Promise<number> {
    const rows = page.getByTestId('points-table').locator('tbody tr');
    const count = await rows.count();
    for (let i = 0; i < count; i++) {
      const text = await rows.nth(i).textContent();
      if (text && /\d/.test(text.replace(/^\s*\d+/, ''))) return i;
    }
    throw new Error('no category row carries a reading');
  }

  it('leaves a new box unnamed (dash at rest), and lets its category be named inline (v2.0)', async () => {
    // ⚑ v2.0, 2026-07-30: no more invented "Bar0" default -- David caught the
    // same fake-name defect live on Pie ("Slice0"/"Slice1") and settled it for
    // every tuple type at once (tenet 9: a name is the user's to type, never
    // invented). The cell is click-to-edit (dash-at-rest span, input only while
    // focused), matching Spider's own axis-name cell exactly.
    //
    // ⚑⚑ v2.5 MOVED THE BOX PLOT ONTO THE FAMILY'S SHARED CATEGORY TABLE, so
    // the name is edited in `bar-category-name-N` rather than `tuple-label-N`.
    // The MECHANISM did not change: a box plot has marked a category axis in
    // this same walk since v2.3, and `setTupleLabel` has routed through the
    // CategoryAxis for it ever since - the old panel simply displayed that name
    // per tuple, in click order, while its neighbours displayed it per band.
    await resetWorkspace('boxplot');
    await calibrateBarStandard();

    await clickAt(300, 385); // starts a box - the position this block's other
                             // tests prove lands in its own band
    // ⚑ WHICH band it landed in is FOUND, not assumed: the figure's own
    // geometry decides that, and a test that hard-codes it is asserting the
    // fixture rather than the behaviour.
    const band = await bandWithAReading();
    expect(await textOf(`bar-category-name-${band}`)).toBe('-');

    await page.getByTestId(`bar-category-name-${band}`).dblclick();
    await page.getByTestId(`bar-category-name-${band}`).fill('Sample A');
    await page.getByTestId(`bar-category-name-${band}`).blur();
    await page.waitForTimeout(120);
    expect(await textOf(`bar-category-name-${band}`)).toBe('Sample A');

    // The name survives filling the rest of the box, and the SECOND band stays
    // unnamed -- its own independent dash, not "Box 2".
    for (const py of [355, 325, 295, 265]) await clickAt(300, py);
    expect(await textOf(`bar-category-name-${band}`)).toBe('Sample A');
    // Every OTHER band stays unnamed - its own independent dash, not "Box 2".
    for (let i = 0; i < 4; i++) {
      if (i !== band) expect(await textOf(`bar-category-name-${i}`)).toBe('-');
    }
  });

  it('⚑ files its five values under the categories, in the family\'s own table (v2.5)', async () => {
    // ⚠️ THE STRUCTURAL INCONSISTENCY THIS CLOSED: a box plot marked a category
    // axis in the same walk Bar and Span do, then listed its boxes in CLICK
    // ORDER in a panel of its own, so the user had to learn a second table for
    // no reason. The gate asked "is this captured as opposite corners" when the
    // question it meant was "does this type file its readings under categories".
    await resetWorkspace('boxplot');
    await calibrateBarStandard();
    for (const py of [385, 355, 325, 295, 265]) await clickAt(300, py);

    // The shared table, and its headings are the type's five named values.
    const table = await textOf('points-table');
    for (const heading of ['Whisker Lo', 'Q1', 'Median', 'Q3', 'Whisker Hi']) {
      expect(table, `the table does not name ${heading}`).toContain(heading);
    }
    // (400 - py) / 30 * 10 for the five clicks above.
    for (const reading of ['0.5', '1.5', '2.5', '3.5', '4.5']) expect(table).toContain(reading);
    // One row per CATEGORY, not one per box - which is the whole change.
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(4);
  });

  it('deletes a whole box with the row ✕, and undo restores it (checkpoint 129)', async () => {
    await resetWorkspace('boxplot');
    await calibrateBarStandard();

    // ⚑ The two x positions this block's own tests prove land in DIFFERENT
    // bands. Two boxes sharing one band is a crowded reading, not a delete test.
    for (const py of [385, 355, 325, 295, 265]) await clickAt(300, py);
    for (const py of [385, 355, 325, 295, 265]) await clickAt(500, py);
    await page.waitForTimeout(50);
    expect(await textOf('box-plot-glyph-count')).toBe('2'); // both tuples complete

    // Delete the first box outright -- not one point at a time (the trash
    // button's job). ⚑ The SAME `tuple-remove-N` control the rest of the family
    // uses; it came with the shared table rather than being rebuilt.
    // ⚑ Scoped to the table: the crowded panel below it offers the SAME control
    // for a held-back reading, which is the mechanism being shared rather than
    // duplicated - so the locator has to say which one it means.
    await page.getByTestId('points-table').getByTestId('tuple-remove-0').click();
    await page.waitForTimeout(50);
    expect(await textOf('box-plot-glyph-count')).toBe('1');
    // ⚑⚑ THE ROW STAYS AND EMPTIES, which is the difference the move makes: a
    // row is a CATEGORY the figure has, not a box we happen to have captured.
    // Its neighbour does not shift up to fill the gap and quietly take its name.
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(4);

    // One undo brings the whole box back.
    await page.getByTestId('undo').click();
    await page.waitForTimeout(50);
    expect(await textOf('box-plot-glyph-count')).toBe('2');
  });
});

describe('Workspace: Polar axes', () => {
  // Origin at local (100,300); P1 r=10,θ=0° at (400,300); P2 r=20 (θ unused)
  // at (700,300) -- all three share one horizontal line through the origin,
  // so θ=0 everywhere along it and r grows linearly with pixel distance from
  // the origin (same fixture as engine/__tests__/calibrationSession.test.ts's
  // Polar describe block).
  async function calibratePolarStandard() {
    await markDataArea(90, 120, 720, 480); // the data area first, as the card asks (v2.7, every graph type)
    await clickAt(100, 300); // origin -- no value prompt, placed immediately
    await clickAt(400, 300); // P1
    await confirmValues(['10', '0']);
    await clickAt(700, 300); // P2
    await confirmValues(['20']); // r only: a circular figure is asked for no angle here
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    // ⚑ Calibrate picks no tool since v2.7 (David, 2026-11-01); the callers place points next, so the helper
    // does what that user does next.
    await pickTool('place-point');
  }

  it('walks a 3-step calibration where the origin needs no typed value, then reads back r and θ', async () => {
    await resetWorkspace('polar');
    await markDataArea(90, 120, 720, 480); // the data area first, as the card asks (v2.7, every graph type)
    expect(await textOf('tips-bar')).toMatch(/1\/3 - Origin/);

    await clickAt(100, 300); // origin: click alone advances the step
    expect(await textOf('tips-bar')).toMatch(/2\/3 - P1/);

    await clickAt(400, 300);
    await confirmValues(['10', '0']);
    expect(await textOf('tips-bar')).toMatch(/3\/3 - P2/);

    await clickAt(700, 300);
    await confirmValues(['20']);
    await page.getByTestId('run-calibration').click();
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);

    // Query at (250,300) -- deliberately not any handle's own pixel (a
    // click landing exactly on an already-placed, now-draggable marker
    // hits the Konva shape instead of the Stage background and never
    // reaches onImageClick, same as the XY/Bar tests' query points above).
    // dist=150, r = ((20-10)/300)*(150-300)+10 = 5.
    await pickTool('place-point'); // Calibrate picks no tool (David, 2026-11-01)
    await clickAt(250, 300);
    await expectRow([5, 0]);
  });

  /**
   * ⚑⚑ THE TILTED WALK, DRIVEN THE WAY A USER MEETS IT (gate 4: this test may
   * only click what a prompt on screen tells it to click).
   *
   * The figure: centre (300,300), and a 2.5:1 squash - r=6 at θ=0 is 100px east,
   * r=12 at θ=90 is 150px north. Every step below is taken because the card asks
   * for it: the origin gains a value box the moment Shape says the plot is not
   * circular, and P2 gains an angle.
   */
  it('⚑⚑ a TILTED polar figure is read from its own shape, once the card is told', async () => {
    await resetWorkspace('polar');
    await page.getByTestId('calib-choice-isCircular-false').check();
    await markDataArea(90, 120, 720, 480); // the data area first, as the card asks (v2.7, every graph type)

    // The origin now asks for the radial value AT THE CENTRE - a click alone no
    // longer completes it, which is the walk changing with the declaration.
    await clickAt(300, 300);
    await confirmValues(['0']);
    await clickAt(400, 300); // r=6 at θ=0, 100px east
    await confirmValues(['6', '0']);
    await clickAt(300, 150); // r=12 at θ=90, 150px north
    await confirmValues(['12', '90']);
    await page.getByTestId('run-calibration').click();
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);

    // (350,300) is half of P1's own offset, so it is r=3 at θ=0 in the figure's
    // own frame. Read as a CIRCLE it would be 0: dist12 is 150-100=50, giving
    // ((12-6)/50)*(50-100)+6 = 0. The whole point of the toggle, in one row.
    await pickTool('place-point'); // Calibrate picks no tool (David, 2026-11-01)
    await clickAt(350, 300);
    await expectRow([3, 0]);
  });

  it('⚑ Direction is not offered for a tilted figure - the frame measures it', async () => {
    await resetWorkspace('polar');
    expect(await page.getByTestId('calib-option-isClockwise').count()).toBe(1);
    await page.getByTestId('calib-choice-isCircular-false').check();
    expect(await page.getByTestId('calib-option-isClockwise').count()).toBe(0);
  });

  it('dragging the P2 handle loses the calibration, and Calibrate reads the data with it', async () => {
    await resetWorkspace('polar');
    await calibratePolarStandard();

    // Query at (600,300), not P2's own pixel -- see the note above.
    // dist=500, r = ((20-10)/300)*(500-300)+10 = 16.667.
    await clickAt(600, 300);
    await expectRow([16.667, 0]);

    // Drag P2 from local (700,300) to (1300,300): dist10=300 (unchanged),
    // dist20 grows from 600 to 1200, so dist12 grows from 300 to 900. The
    // same query pixel (600,300 -- unmoved, only the handle moved) now
    // reads a smaller r: ((20-10)/900)*(500-300)+10 = 12.222.
    await page.getByTestId('mode-calibrate').click(); // handles adjust in Calibrate mode (checkpoint 37)
    // ⚑ the canvas's hit test is rebuilt only when Konva next draws: a person always sees the drawn frame first
    await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
    await dragMarker(700, 300, 1300, 300);
    // ⚑ Any change to the calibration loses it (David, 2026-11-01): Not calibrated until Calibrate is pressed.
    expect(await textOf('calib-status')).toContain('Not calibrated');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calib-status')).toMatch(/^Calibrated/);

    await expectRow([12.222, 0]);
  });
});

describe('Workspace: Ternary axes', () => {
  // Corner A at local (100,300), corner B at (100,100) directly above A,
  // corner C at (300,300) -- same fixture as
  // engine/__tests__/calibrationSession.test.ts's Ternary describe block.
  async function calibrateTernaryStandard() {
    // ⚑ Each corner takes the figure's own NAME after the click (optional, left
    // blank here), the way a spider spoke does - so a corner awaits a value
    // rather than completing on the click alone.
    await markDataArea(90, 90, 320, 320); // the data area first, as the card asks (v2.7, every graph type)
    await clickAt(100, 300);
    await confirmValue('');
    await clickAt(100, 100);
    await confirmValue('');
    await clickAt(300, 300);
    await confirmValue('');
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    // ⚑ Calibrate picks no tool since v2.7 (David, 2026-11-01); the callers place points next, so the helper
    // does what that user does next.
    await pickTool('place-point');
  }

  it('walks a 3-step calibration naming each corner as the figure does, then reads back a, b, c', async () => {
    // ⚑ This case used to be "every corner needs no typed value". Since
    // 2026-09-12 each corner carries the figure's own word for it - Sand, Silt,
    // Clay - because "A" identifies nothing on a real diagram. The name is
    // optional; the step still awaits a confirm.
    await resetWorkspace('ternary');
    await markDataArea(90, 90, 320, 320); // the data area first, as the card asks (v2.7, every graph type)
    expect(await textOf('tips-bar')).toMatch(/1\/3 - 1/);

    await clickAt(100, 300);
    await confirmValue('Sand');
    expect(await textOf('tips-bar')).toMatch(/2\/3 - 2/);
    await clickAt(100, 100);
    await confirmValue('Silt');
    expect(await textOf('tips-bar')).toMatch(/3\/3 - 3/);
    await clickAt(300, 300);
    await confirmValue('Clay');
    await page.getByTestId('run-calibration').click();
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);

    // Midpoint of A-B (neither corner's own pixel) -> a 50/50 split, c=0.
    await pickTool('place-point'); // Calibrate picks no tool (David, 2026-11-01)
    await clickAt(100, 200);
    await expectRow([50, 50, 0]);
  });

  it('dragging the second corner loses the calibration, and Calibrate reads the data with it', async () => {
    await resetWorkspace('ternary');
    await calibrateTernaryStandard();

    await clickAt(100, 200); // midpoint of A-B, reads (50,50,0)
    await expectRow([50, 50, 0]);

    // Drag B from local (100,100) to (100,0): L grows from 200 to 300, so
    // the same query pixel (100,200 -- unmoved) is now only 1/3 of the way
    // from A to B instead of half: a=66.667, b=33.333, c=0.
    await page.getByTestId('mode-calibrate').click(); // handles adjust in Calibrate mode (checkpoint 37)
    // ⚑ the canvas's hit test is rebuilt only when Konva next draws: a person always sees the drawn frame first
    await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
    await dragMarker(100, 100, 100, 0);
    // ⚑ Any change to the calibration loses it (David, 2026-11-01): Not calibrated until Calibrate is pressed.
    expect(await textOf('calib-status')).toContain('Not calibrated');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calib-status')).toMatch(/^Calibrated/);

    // ⚑ 66.7, not 66.667: the TABLE reports at the figure's own resolution (v2.3),
    // and this axis resolves to about 0.17 per half-pixel, so one decimal is
    // everything the figure carries. The recalibration is what this asserts and it
    // is unaffected - the reading still moves from (50, 50, 0) to (66.7, 33.3, 0).
    // ⚠️ Do NOT "restore" the extra digits: they would be precision the pixels
    // never had, and the file does not print them either.
    await expectRow([66.7, 33.3, 0], 0, 1);
  });
});

describe('Workspace: Map axes', () => {
  // P1 at local (100,300), P2 at (400,300) -- a 300px reference line
  // representing 30 real-world units, same fixture as
  // engine/__tests__/calibrationSession.test.ts's Map describe block.
  async function calibrateMapStandard() {
    await markDataArea(90, 150, 420, 450); // the data area first, as the card asks (v2.7, every graph type)
    await clickAt(100, 300); // P1 -- no value prompt
    await clickAt(400, 300); // P2
    await confirmValue('30');
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    // ⚑ Calibrate picks no tool since v2.7 (David, 2026-11-01); the callers place points next, so the helper
    // does what that user does next.
    await pickTool('place-point');
  }

  it('walks a 2-step calibration where only P2 needs a typed value, then reads back X and Y', async () => {
    await resetWorkspace('map');
    // Pinned to top-left: these Map tests are about the pixel->data mapping,
    // not about which origin is default. Checkpoint 68 corrected the default to
    // bottom-left to match WPD (its own <select> lists Bottom Left first) --
    // that default has its own coverage in the checkpoint-68 block below.
    await page.getByTestId('calib-choice-origin-top-left').check();
    await markDataArea(90, 150, 420, 450); // the data area first, as the card asks (v2.7, every graph type)
    expect(await textOf('tips-bar')).toMatch(/1\/2 - P1/);

    await clickAt(100, 300); // P1: click alone advances the step
    expect(await textOf('tips-bar')).toMatch(/2\/2 - P2/);
    await clickAt(400, 300);
    await confirmValue('30');
    await page.getByTestId('run-calibration').click();
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);

    // Map reads the raw image-pixel coordinate directly (see the note on
    // getViewState/screenToImage above), so the expected value has to be
    // computed through the real screen->image transform, not guessed at
    // from local coordinates the way every other axes type's tests do --
    // and only to a loose tolerance, since view-state is rounded for
    // display (toBeCloseTo(_, 0) below is well inside the ~0.1 error that
    // rounding introduces, but would still catch a wrong-axis or
    // forgot-the-scale-factor class of bug).
    const view = await getViewState();
    const p1 = screenToImage(view, 100, 300);
    const p2 = screenToImage(view, 400, 300);
    const dist = Math.hypot(p2.x - p1.x, p2.y - p1.y);
    const query = screenToImage(view, 200, 150); // not any handle's own pixel

    await pickTool('place-point'); // Calibrate picks no tool (David, 2026-11-01)
    await clickAt(200, 150);
    const data = await rowValues();
    expect(data[0]).toBeCloseTo((query.x * 30) / dist, 0);
    expect(data[1]).toBeCloseTo((query.y * 30) / dist, 0);
  });

  it('dragging the P2 handle loses the calibration, and Calibrate reads the data with it', async () => {
    await resetWorkspace('map');
    await page.getByTestId('calib-choice-origin-top-left').check(); // see the note above
    await calibrateMapStandard();

    const view = await getViewState();
    const p1 = screenToImage(view, 100, 300);
    const p2Before = screenToImage(view, 400, 300);
    const distBefore = Math.hypot(p2Before.x - p1.x, p2Before.y - p1.y);
    const query = screenToImage(view, 200, 150);

    await clickAt(200, 150);
    let data = await rowValues();
    expect(data[0]).toBeCloseTo((query.x * 30) / distBefore, 0);
    expect(data[1]).toBeCloseTo((query.y * 30) / distBefore, 0);

    // Drag P2 from local (400,300) to (700,300): the reference distance
    // changes, so the same query pixel (unmoved) now reads a different value.
    await page.getByTestId('mode-calibrate').click(); // handles adjust in Calibrate mode (checkpoint 37)
    // ⚑ the canvas's hit test is rebuilt only when Konva next draws: a person always sees the drawn frame first
    await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
    await dragMarker(400, 300, 700, 300);
    // ⚑ Any change to the calibration loses it (David, 2026-11-01): Not calibrated until Calibrate is pressed.
    expect(await textOf('calib-status')).toContain('Not calibrated');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calib-status')).toMatch(/^Calibrated/);
    const p2After = screenToImage(view, 700, 300);
    const distAfter = Math.hypot(p2After.x - p1.x, p2After.y - p1.y);

    data = await rowValues();
    expect(data[0]).toBeCloseTo((query.x * 30) / distAfter, 0);
    expect(data[1]).toBeCloseTo((query.y * 30) / distAfter, 0);
  });
});

describe('Workspace: Circular Chart Recorder axes', () => {
  // Same fixture as engine/__tests__/calibrationSession.test.ts's CCR
  // describe block: (T0,R0)=(200,200) t0/r0=1; (T0,R1)=(400,200) click-only;
  // (T0,R2)=(300,100) r2=10; (T1,R2)=(200,400) click-only; (T2,R2)=(400,400)
  // click-only. Not hand-verified for exact math here -- that is
  // core/__tests__/circularChartRecorderAxes.test.ts's job -- these tests
  // exercise the click-walk/global-field/live-recalibration plumbing only.
  // ⚑ The calibration card covers the top of this fixture's walk, and the user pans the figure out from under it
  // (David, 2026-11-01: "a user can always pan or move the graph"). The middle button pans in any tool; every click
  // below is shifted by what the pan moved.
  let dy = 0;
  async function panClearOfCard() {
    await refreshCanvasBox();
    const before = await viewOffset();
    await page.mouse.move(canvasBox.x + 300, canvasBox.y + 450);
    await page.mouse.down({ button: 'middle' });
    await page.mouse.move(canvasBox.x + 300, canvasBox.y + 650, { steps: 6 });
    await page.mouse.up({ button: 'middle' });
    await page.waitForTimeout(150);
    dy = (await viewOffset())[1] - before[1];
  }

  async function calibrateCCRStandard() {
    await markDataArea(150, 80 + dy, 450, 450 + dy); // the data area first, as the card asks (v2.7, every graph type)
    await clickAt(200, 200 + dy); // (T0,R0)
    await confirmValues(['2024/01/01 00:00', '1']);
    await clickAt(400, 200 + dy); // (T0,R1) -- click-only
    await clickAt(300, 100 + dy); // (T0,R2)
    await confirmValue('10');
    await clickAt(200, 400 + dy); // (T1,R2) -- click-only
    await clickAt(400, 400 + dy); // (T2,R2) -- click-only
    await page.locator('[data-testid="global-field-startTime"]').click({ timeout: 5000 });
    await page.keyboard.type('2024/01/01 00:00');
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    // ⚑ Calibrate picks no tool since v2.7 (David, 2026-11-01); the callers place points next, so the helper
    // does what that user does next.
    await pickTool('place-point');
  }

  it('walks a 5-step calibration mixing value-less and 1-2 value steps, gating Calibrate on the global field', async () => {
    await resetWorkspace('ccr');
    await panClearOfCard();
    await markDataArea(150, 80 + dy, 450, 450 + dy); // the data area first, as the card asks (v2.7, every graph type)
    expect(await textOf('tips-bar')).toMatch(/1\/5 - \(T0,R0\)/);

    await clickAt(200, 200 + dy); // (T0,R0): 2 values
    await confirmValues(['2024/01/01 00:00', '1']);
    expect(await textOf('tips-bar')).toMatch(/2\/5 - \(T0,R1\)/);

    await clickAt(400, 200 + dy); // (T0,R1): click-only, advances immediately
    expect(await textOf('tips-bar')).toMatch(/3\/5 - \(T0,R2\)/);

    await clickAt(300, 100 + dy); // (T0,R2): 1 value
    await confirmValue('10');
    expect(await textOf('tips-bar')).toMatch(/4\/5 - \(T1,R2\)/);

    await clickAt(200, 400 + dy); // (T1,R2): click-only
    expect(await textOf('tips-bar')).toMatch(/5\/5 - \(T2,R2\)/);

    await clickAt(400, 400 + dy); // (T2,R2): click-only, walk complete
    expect(await page.locator('[data-testid="global-field-startTime"]').isVisible()).toBe(true);

    // Calibrate is clickable but must fail cleanly while the global field
    // is still blank -- not silently succeed or throw.
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    // The card status is always present now; while the field is blank it must
    // still read "not calibrated" (e.g. "5/5 set"), not "Calibrated".
    expect(await textOf('calibrated-status')).not.toMatch(/Calibrated/);
    expect(await textOf('calibration-error')).toMatch(/Chart Start Time/);

    await page.locator('[data-testid="global-field-startTime"]').click();
    await page.keyboard.type('2024/01/01 00:00');
    await page.getByTestId('run-calibration').click();
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);

    // Query point deliberately not any handle's own pixel (see the note on
    // shared-handle clicks in the XY describe block above) and chosen to
    // keep the pen/chart law-of-cosines term inside acos's valid domain.
    await pickTool('place-point'); // Calibrate picks no tool (David, 2026-11-01)
    await clickAt(300, 320 + dy);
    const cells = await rowCells();
    expect(cells).toHaveLength(2);
    // Time is date-calibrated (T0 was typed as a real date), so the table
    // shows a formatted date STRING (Workspace.tsx's dateFmt branch), not a
    // raw number -- a valid Date can be reconstructed from it.
    expect(cells[0]).not.toBe('');
    expect(Number.isNaN(new Date(cells[0]!).getTime())).toBe(false); // time
    expect(Number.isFinite(Number(cells[1]))).toBe(true); // magnitude
  });

  it('dragging the (T0,R1) handle changes the time reading but not the radius (r never depends on it)', async () => {
    await resetWorkspace('ccr');
    await panClearOfCard();
    await calibrateCCRStandard();

    await clickAt(300, 320 + dy);
    const before = await rowCells();

    // (T0,R1) only feeds the pen circle (time/angle), never the chart
    // circle's radial interpolation -- core/axes/circularChartRecorder.ts's
    // r computation reads only (T0,R0)/(T0,R2)/(T1,R2)/(T2,R2). A small
    // nudge, deliberately -- a bigger drag pushes the pen circle far enough
    // that the acos law-of-cosines term for this fixture's query point
    // falls outside its valid domain and time comes back NaN (confirmed by
    // hand while debugging this test, not a product bug: the pen circle
    // genuinely can't see arbitrarily far from the chart circle's own
    // radius here).
    await page.getByTestId('mode-calibrate').click(); // handles adjust in Calibrate mode (checkpoint 37)
    // ⚑ The open card covers this handle, and the user pans the figure out from under it (David, 2026-11-01:
    // "a user can always pan or move the graph to see all the points"). The middle button pans in any tool.
    await refreshCanvasBox();
    const [ox0, oy0] = await viewOffset();
    await page.mouse.move(canvasBox.x + 300, canvasBox.y + 450);
    await page.mouse.down({ button: 'middle' });
    await page.mouse.move(canvasBox.x + 300, canvasBox.y + 700, { steps: 6 });
    await page.mouse.up({ button: 'middle' });
    await page.waitForTimeout(150);
    const [ox1, oy1] = await viewOffset();
    const hx = 400 + (ox1 - ox0);
    const hy = 200 + dy + (oy1 - oy0);
    // ⚑ the canvas's hit test is rebuilt only when Konva next draws: a person always sees the drawn frame first
    await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
    await dragMarker(hx, hy, hx + 20, hy + 20);
    // ⚑ Any change to the calibration loses it (David, 2026-11-01): Not calibrated until Calibrate is pressed.
    expect(await textOf('calib-status')).toContain('Not calibrated');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calib-status')).toMatch(/^Calibrated/);

    const after = await rowCells();
    expect(Number(after[1])).toBeCloseTo(Number(before[1]), 6); // r unchanged
    // Time is date-calibrated (see the test above), so it's a formatted date
    // STRING here too -- compare the strings, not a NaN Number() of them.
    expect(after[0]).not.toBe(before[0]);
  });
});

describe('Workspace: project save/load and CSV export (checkpoint 25)', () => {
  // Builds a real, fully calibrated XY project fixture using the actual
  // engine code the app itself runs (not hand-typed JSON), writes it to a
  // fresh temp file, and returns the path -- used by the "Open Project"
  // test below to exercise a real save→reopen round trip without chaining
  // off another test's output (each test gets its own fresh Electron
  // instance and must be independently runnable, per this file's own
  // discipline -- see the beforeEach comment above).
  function writeXYProjectFixture(): string {
    const session = new CalibrationSession(XY_AXES_CONFIG);
    const steps: Array<[number, number, string]> = [
      [100, 250, '0'],
      [400, 250, '10'],
      [100, 250, '0'],
      [100, 100, '10'],
    ];
    for (const [px, py, value] of steps) {
      session.handleCalibrationClick(px, py);
      session.confirmCalibrationValues([value]);
    }
    session.runCalibration();
    session.addDataPoint(250, 175); // reads exactly (5, 5), same fixture as the XY describe block above

    const imageDataURL = `data:image/png;base64,${fs.readFileSync(SAMPLE_IMAGE).toString('base64')}`;
    const result = serializeProject(session, imageDataURL, 'xy-stress-strain.png');
    if ('error' in result) throw new Error(`fixture build failed: ${result.error}`);

    const filePath = path.join(os.tmpdir(), `plottracer-e2e-fixture-${Date.now()}-${Math.random().toString(36).slice(2)}.json`);
    fs.writeFileSync(filePath, JSON.stringify(result), 'utf8');
    return filePath;
  }

  function tempFilePath(extension: string): string {
    return path.join(os.tmpdir(), `plottracer-e2e-${Date.now()}-${Math.random().toString(36).slice(2)}.${extension}`);
  }

  async function stubSaveDialog(targetPath: string) {
    await app.evaluate(({ dialog }, p) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: p });
    }, targetPath);
  }

  // ⚑ v1.5: the import NOTICE had no coverage that it ever reaches the eye, and it
  // was cleared only at the top of openProject -- so a note about what an import
  // left behind outlived the figure it described, and read as though the CURRENT
  // figure had lost content. Both halves asserted here: it appears, and it goes
  // when the figure it describes does.
  //
  // ⚑⚑ v2.5: this used to drive a TWO-system `.dig` and assert "the rest were not
  // imported". That note is gone, deliberately - every figure in a foreign
  // project is now listed at the door, so a sentence claiming "the first was
  // opened" could contradict the figure the user just picked. The notice
  // SURFACE still matters and still has the ordering bug in its history, so the
  // test now drives a note the app can still honestly make: a document whose
  // image it could not read.
  it('shows what an import could not bring, and drops the notice with that figure (v1.5)', async () => {
    // One coordinate system, so it opens straight through with no picker, and
    // no <Image> element, which is the note under test.
    const dig =
      '<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE engauge>\n' +
      '<Document VersionNumber="11.0"><CoordSystem>' +
      '<Coords Type="0" TypeString="Cartesian" ScaleXThetaString="Linear" ScaleYRadiusString="Linear" UnitsThetaString="Degrees (DDD.DDDDD)"/>' +
      '<Curve CurveName="Axes"><CurvePoints>' +
      '<Point IsAxisPoint="True" IsXOnly="False"><PositionScreen X="100" Y="500"/><PositionGraph X="0" Y="0"/></Point>' +
      '<Point IsAxisPoint="True" IsXOnly="False"><PositionScreen X="600" Y="500"/><PositionGraph X="10" Y="0"/></Point>' +
      '<Point IsAxisPoint="True" IsXOnly="False"><PositionScreen X="100" Y="100"/><PositionGraph X="0" Y="1"/></Point>' +
      '</CurvePoints></Curve>' +
      '<CurvesGraphs><Curve CurveName="Curve1"><CurvePoints>' +
      '<Point><PositionScreen X="350" Y="300"/></Point>' +
      '</CurvePoints></Curve></CurvesGraphs>' +
      '</CoordSystem></Document>';
    const digPath = path.join(os.tmpdir(), `plottracer-e2e-${Date.now()}.dig`);
    fs.writeFileSync(digPath, dig, 'utf8');

    try {
      await stubOpenProjectDialog(digPath);
      await page.getByTestId('open-project').click();
      await expect
        .poll(async () => (await page.getByTestId('project-notice').textContent().catch(() => null)) ?? '')
        .toMatch(/image could not be read/);
      expect(await textOf('project-notice')).toMatch(/opens without it/);
    } finally {
      await app.evaluate(({ dialog }, p) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
      }, SAMPLE_IMAGE);
      fs.unlinkSync(digPath);
    }

    // A fresh image is a different figure, so the note about the old one must go.
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
    expect(await page.getByTestId('project-notice').count()).toBe(0);
  });

  // ⚑⚑ AND THE OTHER HALF OF THE SAME DOOR: a foreign project holding SEVERAL
  // figures no longer apologises, it ASKS. This is the behaviour that replaced
  // the note above, so it is asserted in the same place rather than somewhere a
  // later reader would not think to look.
  it('a .dig holding several coordinate systems offers them all rather than opening one (v2.5)', async () => {
    // A 1x1 PNG, framed the way Engauge writes its embedded image (a four-byte
    // length prefix inside the CDATA), so the figure arrives with something to
    // calibrate against.
    const imagePayload = () => {
      const png = [
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89,
      ];
      return Buffer.from([0x00, 0x00, 0x00, 0x01, ...png]).toString('base64');
    };
    // ⚑ The two systems carry DIFFERENTLY NAMED curves. Two identical systems
    // could not tell "opened the one asked for" from "opened the first, as
    // before" - which is the whole behaviour under test.
    const system = (curveName: string) =>
      '<Coords Type="0" TypeString="Cartesian" ScaleXThetaString="Linear" ScaleYRadiusString="Linear" UnitsThetaString="Degrees (DDD.DDDDD)"/>' +
      '<Curve CurveName="Axes"><CurvePoints>' +
      '<Point IsAxisPoint="True" IsXOnly="False"><PositionScreen X="100" Y="500"/><PositionGraph X="0" Y="0"/></Point>' +
      '<Point IsAxisPoint="True" IsXOnly="False"><PositionScreen X="600" Y="500"/><PositionGraph X="10" Y="0"/></Point>' +
      '<Point IsAxisPoint="True" IsXOnly="False"><PositionScreen X="100" Y="100"/><PositionGraph X="0" Y="1"/></Point>' +
      '</CurvePoints></Curve>' +
      `<CurvesGraphs><Curve CurveName="${curveName}"><CurvePoints>` +
      '<Point><PositionScreen X="350" Y="300"/></Point>' +
      '</CurvePoints></Curve></CurvesGraphs>';
    const dig =
      '<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE engauge>\n' +
      '<Document VersionNumber="11.0">' +
      `<Image Width="640" Height="480"><![CDATA[${imagePayload()}]]></Image>` +
      `<CoordSystem>${system('Upper panel')}</CoordSystem>` +
      `<CoordSystem>${system('Lower panel')}</CoordSystem>` +
      '</Document>';
    const digPath = path.join(os.tmpdir(), `plottracer-e2e-${Date.now()}-multi.dig`);
    fs.writeFileSync(digPath, dig, 'utf8');

    try {
      await stubOpenProjectDialog(digPath);
      await page.getByTestId('open-project').click();
      await page.getByTestId('figure-picker').waitFor({ state: 'visible', timeout: 15000 });
      // Both systems offered. The old behaviour opened the first and said sorry.
      expect(await page.locator('[data-testid^="foreign-figure-"]').count()).toBe(2);
      // ⚑ And the picker is the SAME one every other format raises - the test ids
      // carry no vendor's name, which is the assertion that keeps it that way.
      await page.getByTestId('foreign-figure-1').click();
      await page.getByTestId('figure-picker').waitFor({ state: 'detached', timeout: 10000 });
      await expect
        .poll(async () => (await page.locator('[data-testid^="series-option-"]').allTextContents()).join('|'), {
          timeout: 10000,
        })
        .toMatch(/Lower panel/);
    } finally {
      await app.evaluate(({ dialog }, p) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
      }, SAMPLE_IMAGE);
      fs.unlinkSync(digPath);
    }

    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
  }, 60000);

  async function stubOpenProjectDialog(targetPath: string) {
    await app.evaluate(({ dialog }, p) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
    }, targetPath);
  }

  /**
   * ⚑⚑ THE RELABEL HAS TO REACH THE EYE (v2.5).
   *
   * A Bar project whose bars all float opens as a Span chart - the app reading
   * the type off the pixels' arrangement rather than off what the file declares,
   * which is a judgement made on the user's behalf. The engine half is unit
   * tested (`floatingBarProjectOpensAsSpan.test.ts`); what only an e2e can show
   * is that the SENTENCE appears, and it is the half with the precedent for
   * being lost: `crowded` was computed and handed over for three releases while
   * the panel never rendered it, and this same notice surface has twice been set
   * in the wrong order and wiped before anyone saw it.
   */
  it('a saved Bar chart whose bars all float reopens as a Span chart, and says so', async () => {
    // A local bar calibration: the original lives inside another describe's
    // scope, the same reason the histogram block keeps its own copies.
    await resetWorkspace('bar');
    await markDataArea(100, 100, 500, 400); // the card asks for the data area first (v2.7)
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    await clickCategoryTicks([100, 400], [500, 400], 4);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    // Two bars clear of the baseline (y=400 is value 0, 30 px to the unit):
    // 1.67 to 5.00 and 2.33 to 5.67.
    await pickTool('place-point'); // Calibrate picks no tool (David, 2026-11-01)
    // drawn from the top down: the bottom of the first bar is under the Data extraction card's Auto-extract button,
    // which a drag may end over but not start on
    await dragMarker(150, 250, 150, 350);
    await dragMarker(350, 230, 350, 330);

    const savePath = tempFilePath('zip');
    await stubSaveDialog(savePath);
    await page.getByTestId('save-project').click();
    await page.waitForTimeout(300);

    try {
      await stubOpenProjectDialog(savePath);
      await page.getByTestId('open-project').click();
      await expect
        .poll(async () => (await page.getByTestId('project-notice').textContent().catch(() => null)) ?? '', { timeout: 8000 })
        .toMatch(/opened as a Span chart/);
      // ⚑ And the app AGREES WITH ITSELF about it: the graph type on the toolbar
      // is the Span chart, not a Bar chart wearing a notice.
      expect(await textOf('axes-type-trigger')).toMatch(/Span/);
      // The reading the relabel exists for: both ends, as Min and Max.
      expect(await textOf('bar-cell-0-0')).toMatch(/1\.6|1\.7/);
    } finally {
      await app.evaluate(({ dialog }, p) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
      }, SAMPLE_IMAGE);
      fs.unlinkSync(savePath);
    }
  }, 60000);



  it('saves a calibrated project to disk with the expected shape', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // adds a data point reading (5, 5)

    const savePath = tempFilePath('json');
    await stubSaveDialog(savePath);
    await page.getByTestId('save-project').click();
    await page.waitForTimeout(300);

    // Checkpoint 94: the file is a `.zip` container now -- read its project.json.
    const entries = unzipSync(fs.readFileSync(savePath));
    const written = JSON.parse(strFromU8(entries['project.json']!));
    expect(written.plotTracerProject).toBe(1);
    expect(written.plotData.axesColl).toHaveLength(1);
    expect(written.plotData.axesColl[0].type).toBe('XYAxes');
    expect(written.plotData.datasetColl[0].data).toHaveLength(1);
    // The image is a real entry referenced by project.json, not inlined base64.
    expect(written.image.dataURL).toBeUndefined();
    expect(written.image.path).toBe('image.png');
    expect(written.image.mime).toMatch(/^image\//);
    expect(written.image.fileName).toMatch(/\.png$/);
    expect(entries['image.png']).toBeDefined();
    expect([...entries['image.png']!.subarray(0, 4)]).toEqual([0x89, 0x50, 0x4e, 0x47]);

    // The project stamp (v1.4): which build wrote this file, and when. Asserted
    // HERE rather than only in the engine unit tests because the version comes
    // from `__APP_VERSION__`, a Vite define that exists only in a real build --
    // a unit test cannot prove the value ever reaches the file on disk.
    const pkgVersion = (JSON.parse(fs.readFileSync(new URL('../../package.json', import.meta.url), 'utf8')) as { version: string }).version;
    expect(written.appVersion).toMatch(/^\d+\.\d+\.\d+/);
    expect(written.appVersion).toBe(pkgVersion);
    expect(Number.isNaN(Date.parse(written.savedAt))).toBe(false);

    fs.unlinkSync(savePath);
  });

  it('saves the project as a real .zip container and reopens it (checkpoint 94)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // (5, 5)

    const savePath = tempFilePath('zip');
    await stubSaveDialog(savePath);
    await page.getByTestId('save-project').click();
    await page.waitForTimeout(300);

    // On disk it is a genuine zip -- the local-file-header magic "PK\x03\x04",
    // not JSON text. Proves the binary write + container, end to end.
    const magic = [...fs.readFileSync(savePath).subarray(0, 4)];
    expect(magic).toEqual([0x50, 0x4b, 0x03, 0x04]);

    // Reopen it into a fresh workspace and confirm the point comes back.
    await resetWorkspace('xy');
    await stubOpenProjectDialog(savePath);
    await page.getByTestId('open-project').click();
    await page.waitForTimeout(400);
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);
    await expectRow([5, 5]);

    fs.unlinkSync(savePath);
  });

  it('persists an interpolation-assist curve (anchors + derived fill) through save/reopen (checkpoint 120)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();

    // Trace a curve with two guide points -> anchors + a derived fill between them.
    await selectAutoExtract('guide');
    await clickAt(420, 450);
    await clickAt(620, 130);
    await page.waitForTimeout(150);
    const beforeCount = await page.getByTestId('points-table').locator('tbody tr').count();
    expect(beforeCount).toBeGreaterThan(3); // 2 anchors + spline fill

    const savePath = tempFilePath('zip');
    await stubSaveDialog(savePath);
    await page.getByTestId('save-project').click();
    await page.waitForTimeout(300);

    // Reopen into a fresh workspace: the whole interpolated point set comes back.
    // (That the anchor/interpolated ROLES themselves round-trip exactly through
    // serialize/deserialize is pinned by engine/__tests__/projectFile.test.ts's
    // "round-trips interpolation-assist anchor/interpolated roles" -- roles live
    // in per-pixel metadata, not the DOM, so they can't be read off the canvas here.)
    await resetWorkspace('xy');
    await stubOpenProjectDialog(savePath);
    await page.getByTestId('open-project').click();
    await page.waitForTimeout(400);
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);
    const afterCount = await page.getByTestId('points-table').locator('tbody tr').count();
    expect(afterCount).toBe(beforeCount);

    fs.unlinkSync(savePath);
  });

  it('records, shows, and persists crop provenance (checkpoint 95)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();

    // Crop: open the Image Edit card, arm crop, drag a rectangle, apply.
    await page.getByTestId('mode-image-edit').click();
    await page.getByTestId('image-edit-crop').click();
    // Drag WELL RIGHT of the folded-out Image Edit card (it overlays the left of
    // the canvas; a drag started under it never reaches the Konva stage). Any valid
    // crop records provenance -- it need not enclose the calibration.
    await refreshCanvasBox();
    await page.mouse.move(canvasBox.x + 470, canvasBox.y + 60);
    await page.mouse.down();
    await page.mouse.move(canvasBox.x + 640, canvasBox.y + 300, { steps: 5 });
    await page.mouse.up();
    await page.waitForTimeout(150);
    await page.getByTestId('crop-apply').click();
    await page.waitForTimeout(200);

    // Provenance is now visible on screen (design §5: visible, not silent).
    expect(await textOf('provenance')).toMatch(/cropped from \d+×\d+/);

    const savePath = tempFilePath('zip');
    await stubSaveDialog(savePath);
    await page.getByTestId('save-project').click();
    await page.waitForTimeout(300);
    // The saved project.json carries the crop record.
    const written = readSavedProjectJson(savePath);
    expect((written.provenance as { edits: { kind: string }[] }).edits.map((e) => e.kind)).toEqual(['crop']);

    // A fresh workspace clears provenance; reopening the project restores it.
    await resetWorkspace('xy');
    expect(await page.getByTestId('provenance').count()).toBe(0);
    await stubOpenProjectDialog(savePath);
    await page.getByTestId('open-project').click();
    await page.waitForTimeout(400);
    expect(await textOf('provenance')).toMatch(/cropped from \d+×\d+/);

    fs.unlinkSync(savePath);
  });

  it('opens a document whose first page is broken at the next one, and says so; one that cannot be read says why', async () => {
    await resetWorkspace('xy');
    const tiffPath = tempFilePath('tiff');
    fs.writeFileSync(tiffPath, tiffOfPages([[0, 40], [60, 40]])); // a page of no width, then a good one
    await stubOpenProjectDialog(tiffPath);
    await page.getByTestId('open-image-button').click();
    await expect.poll(() => page.getByTestId('pdf-page-label').count(), { timeout: 15000 }).toBe(1);
    expect(await textOf('pdf-page-label')).toMatch(/Page 2 \/ 2/);
    expect(await textOf('project-notice')).toContain('page 1 could not be drawn');
    fs.unlinkSync(tiffPath);
    const pdfPath = tempFilePath('pdf');
    fs.writeFileSync(pdfPath, '%PDF-1.4\nnothing of a document');
    await stubOpenProjectDialog(pdfPath);
    await page.getByTestId('open-image-button').click();
    await expect.poll(() => textOf('project-error'), { timeout: 15000 }).toMatch(/Could not open that PDF\. \S+/);
    fs.unlinkSync(pdfPath);
  });

  it('opens a multi-page PDF, renders a page, and navigates pages (checkpoint 96)', async () => {
    await resetWorkspace('xy'); // establishes canvasBox/electronAPI wiring
    const pdfPath = tempFilePath('pdf');
    fs.writeFileSync(pdfPath, makePdf(2));

    // openImage shares showOpenDialog with openProject, so this stub feeds the
    // PDF through the real Open Image path -> IPC -> data:application/pdf -> the
    // renderer detects it and renders via pdf.js.
    await stubOpenProjectDialog(pdfPath);
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted(); // the rendered page loads as the working image

    // A multi-page PDF shows the pager, starting on page 1.
    expect(await textOf('pdf-page-label')).toMatch(/Page 1 \/ 2/);

    // Flip forward -> page 2 re-renders and loads.
    await page.getByTestId('pdf-next').click();
    await waitForImageFitted();
    expect(await textOf('pdf-page-label')).toMatch(/Page 2 \/ 2/);
    // At the last page, Next is disabled.
    expect(await page.getByTestId('pdf-next').isDisabled()).toBe(true);

    // Opening a normal image afterward closes the PDF -> the pager disappears.
    await app.evaluate(({ dialog }, p) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
    }, SAMPLE_IMAGE);
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
    expect(await page.getByTestId('pdf-pager').count()).toBe(0);

    fs.unlinkSync(pdfPath);
  });

  it('opens a multipage TIFF through the same paged-source pager, and navigates pages (B7)', async () => {
    await resetWorkspace('xy');
    // A 2-page TIFF opens via the Open Image dialog: content-detected as TIFF,
    // decoded by UTIF, and driven by the same pager as a PDF -- one figure per
    // page. Historic scans are commonly (multipage) TIFF, which is why this lands.
    await stubOpenProjectDialog(MULTIPAGE_TIFF);
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted(); // the rendered page loads as the working image
    expect(await textOf('pdf-page-label')).toMatch(/Page 1 \/ 2/);

    // Flip forward -> page 2 re-renders and loads; Next disables at the last page.
    await page.getByTestId('pdf-next').click();
    await waitForImageFitted();
    expect(await textOf('pdf-page-label')).toMatch(/Page 2 \/ 2/);
    expect(await page.getByTestId('pdf-next').isDisabled()).toBe(true);

    // Opening a normal image afterward closes the document -> the pager disappears.
    await app.evaluate(({ dialog }, p) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
    }, SAMPLE_IMAGE);
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
    expect(await page.getByTestId('pdf-pager').count()).toBe(0);
  });

  it('cites the PDF source + page in provenance, and it persists through save/reopen (checkpoint 97)', async () => {
    await resetWorkspace('xy');
    const pdfPath = tempFilePath('pdf');
    fs.writeFileSync(pdfPath, makePdf(2));
    await stubOpenProjectDialog(pdfPath);
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();

    // Provenance cites the PDF file and the page it came from.
    const prov1 = await textOf('provenance');
    expect(prov1).toMatch(/\.pdf/);
    expect(prov1).toMatch(/p\.1/);

    // Flip to page 2 -> the citation follows the page.
    await page.getByTestId('pdf-next').click();
    await waitForImageFitted();
    expect(await textOf('provenance')).toMatch(/p\.2/);

    // Capture the figure first (checkpoint 103 -- a PDF page is un-captured until
    // you frame a figure on it), then calibrate the (baked) page 2 and save.
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(100);
    await calibrateXYStandard();
    const savePath = tempFilePath('zip');
    await stubSaveDialog(savePath);
    await page.getByTestId('save-project').click();
    await page.waitForTimeout(300);
    const written = readSavedProjectJson(savePath);
    expect((written.provenance as { source: { page: number } }).source.page).toBe(2);

    // Reopen -> provenance restored, and it's a baked image now (no live pager).
    await resetWorkspace('xy');
    await stubOpenProjectDialog(savePath);
    await page.getByTestId('open-project').click();
    await page.waitForTimeout(400);
    expect(await textOf('provenance')).toMatch(/p\.2/);
    expect(await page.getByTestId('pdf-pager').count()).toBe(0);

    fs.unlinkSync(pdfPath);
    fs.unlinkSync(savePath);
  });

  it('V19: a PDF page records how it was drawn, and every image edit after it, in order; Undo takes the last one away', async () => {
    await resetWorkspace('xy');
    const pdfPath = tempFilePath('pdf');
    fs.writeFileSync(pdfPath, makePdf(1));
    await stubOpenProjectDialog(pdfPath);
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(100);
    await calibrateXYStandard();

    // The Image card's own buttons, as its hint says: rotate, flip, straighten.
    await page.getByTestId('mode-image-edit').click();
    await page.getByTestId('image-edit-rotate-cw').click();
    await page.waitForTimeout(200);
    await page.getByTestId('image-edit-flip-h').click();
    await page.waitForTimeout(200);
    await page.getByTestId('deskew-slider').focus();
    for (let i = 0; i < 20; i++) await page.keyboard.press('ArrowRight'); // +2.0°
    await page.getByTestId('deskew-apply').click();
    await page.waitForTimeout(400);

    const save = async () => {
      const savePath = tempFilePath('zip');
      await stubSaveDialog(savePath);
      await page.getByTestId('save-project').click();
      await page.waitForTimeout(300);
      const json = readSavedProjectJson(savePath);
      fs.unlinkSync(savePath);
      return json.provenance as { source: { page: number; pageTransform?: number[] }; edits?: { kind: string; deg?: number }[] };
    };
    const prov = await save();
    // How pdf.js drew the page: a matrix, so the drawing can be placed on the picture.
    expect(prov.source.pageTransform).toHaveLength(6);
    expect(prov.source.pageTransform!.every((v) => Number.isFinite(v))).toBe(true);
    // Every edit, in the order made (the capture is the first crop, when it cropped).
    const kinds = (prov.edits ?? []).map((e) => e.kind).filter((k) => k !== 'crop');
    expect(kinds).toEqual(['rotate-cw', 'flip-h', 'rotate']);
    expect(prov.edits![prov.edits!.length - 1]!.deg).toBeCloseTo(2, 5);

    // Undo the straighten: its entry leaves the record with it.
    await page.getByTestId('undo').click();
    await page.waitForTimeout(400);
    const afterUndo = await save();
    expect((afterUndo.edits ?? []).map((e) => e.kind).filter((k) => k !== 'crop')).toEqual(['rotate-cw', 'flip-h']);

    fs.unlinkSync(pdfPath);
  });

  it('V1-V4a: the calibration card says whether the captured figure is drawn, a picture, or partly each', async () => {
    const fixture = (n: string) => path.join(__dirname, '../../engine/__tests__/fixtures/vector', n + '.pdf');
    const openAndCapture = async (file: string) => {
      await resetWorkspace('xy');
      await stubOpenProjectDialog(file);
      await page.getByTestId('open-image-button').click();
      await waitForImageFitted();
      // Before capture the card is the capture step: it says nothing about the figure yet.
      expect(await page.getByTestId('figure-kind').count()).toBe(0);
      await page.getByTestId('capture-figure').click();
      await page.waitForTimeout(100);
    };
    const kindText = async () => {
      await page.getByTestId('figure-kind').waitFor({ timeout: 5000 });
      return textOf('figure-kind');
    };

    await openAndCapture(fixture('drawn'));
    expect(await kindText()).toBe('Drawn as vectors in the PDF: Find lines reads its lines from the drawing.');

    await openAndCapture(fixture('picture'));
    expect(await kindText()).toBe('A picture inside the PDF: read from its pixels, as any image.');

    await openAndCapture(fixture('partly-inset'));
    expect(await kindText()).toMatch(/^Partly a picture: a picture covers about \d0% of the figure; the rest is drawn\.$/);

    // V4: a PNG says nothing.
    await stubOpenProjectDialog(SAMPLE_IMAGE);
    await resetWorkspace('xy');
    expect(await page.getByTestId('figure-kind').count()).toBe(0);

    // V4a: saved and reopened, the line is still there (the PDF is kept in the project).
    await openAndCapture(fixture('drawn'));
    await calibrateXYStandard();
    // The card folds once calibrated; its fold arrow unfolds it again.
    if ((await page.getByTestId('figure-kind').count()) === 0) await page.getByTestId('calib-fold').click();
    expect(await kindText()).toBe('Drawn as vectors in the PDF: Find lines reads its lines from the drawing.');
    const savePath = tempFilePath('zip');
    await stubSaveDialog(savePath);
    await page.getByTestId('save-project').click();
    await page.waitForTimeout(300);
    await resetWorkspace('xy');
    await stubOpenProjectDialog(savePath);
    await page.getByTestId('open-project').click();
    await page.waitForTimeout(400);
    if ((await page.getByTestId('figure-kind').count()) === 0) await page.getByTestId('calib-fold').click();
    expect(await kindText()).toBe('Drawn as vectors in the PDF: Find lines reads its lines from the drawing.');
    fs.unlinkSync(savePath);
  }, 60000);

  // ⚑⚑ [Automatic axis detection] (David, 2026-10-31 and 2026-11-01; docs/v2.7-workflow-walk.md step 3). One button
  // under the calibration card's header, on every kind of figure. It PLACES every point it can read, each with the
  // number printed at its tick, and leaves them to be checked before Calibrate; the origin is shared only where both
  // axes label the corner (option C). It replaced the drawn-PDF-only "Read the axes from the figure's labels" and its
  // offer (V5-V9), so these are those cases on the same figures, as the button now answers them.
  it('Automatic axis detection places the calibration points with their printed numbers, and leaves them for Calibrate', async () => {
    const fixture = (n: string) => path.join(__dirname, '../../engine/__tests__/fixtures/vector', n + '.pdf');
    const openAndCapture = async (file: string) => {
      await resetWorkspace('xy');
      await stubOpenProjectDialog(file);
      await page.getByTestId('open-image-button').click();
      await waitForImageFitted();
      await page.getByTestId('capture-figure').click();
      const line = page.getByTestId('figure-kind');
      await line.waitFor({ timeout: 3000 }).catch(async () => {
        await page.getByTestId('calib-fold').click();
        await line.waitFor({ timeout: 5000 });
      });
    };
    const chip = async (k: string) => (await textOf(`calib-chip-${k}`)).replace(/\s/g, '');

    // the four points, each with the number printed at its tick; nothing calibrated until Calibrate
    await openAndCapture(fixture('labels-linear'));
    await page.getByTestId('auto-axis-detect').click();
    await expect.poll(() => chip('x2')).toBe('X2100');
    expect(await chip('x1')).toBe('X10');
    expect(await chip('y1')).toBe('Y10');
    expect(await chip('y2')).toBe('Y23500');
    expect(await textOf('calib-status')).toContain('Not calibrated');
    // the axes meet at 0 and 0, labelled on both: one shared corner (option C)
    expect(await page.getByTestId('common-origin').isChecked()).toBe(true);
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calib-status')).toMatch(/^Calibrated/);

    // exponent labels: the axis is read as log, and Log Y is ticked
    await openAndCapture(fixture('labels-log'));
    await page.getByTestId('auto-axis-detect').click();
    await expect.poll(() => page.getByTestId('calib-option-isLogY').isChecked()).toBe(true);
    expect(await page.getByTestId('calib-option-isLogX').isChecked()).toBe(false);

    // a second Y axis along the right is not read: the left one is
    await openAndCapture(fixture('labels-twin'));
    await page.getByTestId('auto-axis-detect').click();
    await expect.poll(() => chip('y2')).toBe('Y230');

    // an axis that cannot be read is left for the user, and the other is placed: its misprinted 9 corrected
    // from its neighbours (David, 2026-10-17), so X2 is 10
    await openAndCapture(fixture('labels-refused'));
    await page.getByTestId('auto-axis-detect').click();
    await expect.poll(() => chip('x2')).toBe('X210');
    expect(await chip('x1')).toBe('X10');
    expect(await textOf('calib-chip-y2')).toMatch(/click image|-/);
  }, 90000);

  it('Automatic axis detection reads a picture too: the same button, ChartDete and PaddleOCR underneath', async () => {
    await resetWorkspace('xy');
    await stubOpenProjectDialog(path.join(__dirname, '../../samples/xy-multiseries-modulus.png'));
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
    await page.getByTestId('capture-figure').click();
    await page.getByTestId('auto-axis-detect').click();
    const chip = async (k: string) => (await textOf(`calib-chip-${k}`)).replace(/\s/g, '');
    await expect.poll(async () => `${await chip('x1')} | ${await textOf('tips-bar')}`, { timeout: 60000 }).toMatch(/^X10 /);
    // the outermost labelled ticks: X 0 to 100, Y 0 to 3500, and the corner is labelled 0 on both axes
    expect([await chip('x1'), await chip('x2'), await chip('y1'), await chip('y2')]).toEqual(['X10', 'X2100', 'Y10', 'Y23500']);
    expect(await page.getByTestId('common-origin').isChecked()).toBe(true);
    // ⚑ and the data area is the frame, X 0 to 110, past the last label (100) the points sit on (v2.7): the figure's
    // own frame corners, from its truth file
    const area = (await dataAreaRecorded())!;
    expect(area, 'a data area').not.toBeNull();
    const want = [87.28, 39.33, 885.0, 636.72];
    [area.x, area.y, area.x + area.width, area.y + area.height].forEach((v, i) => expect(Math.abs(v - want[i]!), `edge ${i}: ${v}`).toBeLessThanOrEqual(3));
    expect(await textOf('calib-chip-data-area')).toMatch(/Data area\s*marked/);
  }, 90000);

  // David, 2026-11-08, on the histogram's greyed button: "why no auto callibration here?" Its walk is XY's.
  it('Automatic axis detection on a histogram places X1, X2, Y1 and Y2, and Calibrate takes them', async () => {
    await resetWorkspace('histogram');
    const asked = Number(await page.getByTestId('axes-type-row').getAttribute('data-suggestion-answered'));
    await stubOpenProjectDialog(path.join(__dirname, '../../samples/histogram-pore-size.png'));
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
    // ⚑ v2.9: the type is suggested on open and switched to; the classifier calls this histogram a bar chart
    // (figtypeResize.test.ts pins it), so the user picks Histogram again, as the picker lets them.
    await page.waitForFunction(
      (n) => Number(document.querySelector('[data-testid="axes-type-row"]')?.getAttribute('data-suggestion-answered')) > n,
      asked,
      { timeout: 30000 }
    );
    await page.getByTestId('axes-type-trigger').click();
    await page.getByTestId('axes-option-histogram').click();
    await page.getByTestId('capture-figure').click();
    expect(await page.getByTestId('auto-axis-detect').isEnabled()).toBe(true);
    await page.getByTestId('auto-axis-detect').click();
    const chip = async (k: string) => (await textOf(`calib-chip-${k}`)).replace(/\s/g, '');
    await expect.poll(() => chip('y2'), { timeout: 60000 }).toMatch(/^Y2\d/);
    // the outermost labels on each axis (the figure: x 0 to 100, y 0 to 60)
    expect([await chip('x1'), await chip('x2'), await chip('y2')]).toEqual(['X10', 'X2100', 'Y260']);
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toBe('Calibrated ✓');
  }, 90000);

  // ⚑⚑ The bar family (v2.7; the walk notes, "The category axis on two tick marks"): the value axis's two points with
  // their numbers, and Cat 1 and Cat n where the first and last category labels are centred, with the count.
  it('Automatic axis detection on a bar chart places P1, P2, Cat 1 and Cat n with the count of categories', async () => {
    await resetWorkspace('bar');
    await stubOpenProjectDialog(path.join(__dirname, '../../samples/bar-grouped-viability.png'));
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
    await page.getByTestId('capture-figure').click();
    expect(await page.getByTestId('auto-axis-detect').isEnabled()).toBe(true);
    await page.getByTestId('auto-axis-detect').click();
    const chip = async (k: string) => (await textOf(`calib-chip-${k}`)).replace(/\s/g, '');
    await expect.poll(async () => `${await chip('c2')} | ${await textOf('tips-bar')}`, { timeout: 60000 }).toMatch(/^Catn4 /);
    // the value axis's outermost labels, 0 and 70 (samples/bar-grouped-viability.truth.json)
    expect([await chip('p1'), await chip('p2')]).toEqual(['P10', 'P270']);
    expect(await textOf('calib-chip-c1')).not.toContain('click image');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('category-ticks-summary')).toBe('4 categories');
  }, 90000);

  // ⚑ The category names (v2.7; the walk notes, "Automatic axis detection reads the category names too"): read from the
  // row of labels detection found, once Calibrate has built the category axis, and OFFERED - greyed on the figure and
  // one line under the card's header - never popped up (David, 2026-11-04).
  async function detectAndCalibrateBars() {
    await resetWorkspace('bar');
    await stubOpenProjectDialog(path.join(__dirname, '../../samples/bar-grouped-viability.png'));
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
    await page.getByTestId('capture-figure').click();
    await page.getByTestId('auto-axis-detect').click();
    await expect.poll(async () => (await textOf('calib-chip-c2')).replace(/\s/g, ''), { timeout: 60000 }).toMatch(/^Catn4/);
    // nothing is offered before Calibrate: there are no categories yet to name
    expect(await page.getByTestId('name-offer').count()).toBe(0);
    await page.getByTestId('run-calibration').click();
    await page.getByTestId('name-offer').waitFor({ timeout: 60000 });
  }

  it('the category names detection read: Calibrate offers them on the Names row, with no card popping up; Use them writes them, the row goes back to Read labels, and a bar on the first category is named Day 3', async () => {
    await detectAndCalibrateBars();
    expect(await page.getByTestId('ocr-review-card').count()).toBe(0);
    expect(await textOf('category-names-row')).toMatch(/^Names\s*4 read from the labels\s*Use them\s*Check them$/);
    expect(await page.getByTestId('ocr-read-labels').count()).toBe(0);
    await page.getByTestId('name-offer-use').click();
    expect(await page.getByTestId('name-offer').count()).toBe(0);
    expect(await textOf('category-names-row')).toMatch(/^Names\s*Read labels from the figure$/);
    // a bar dragged up from the axis inside the first category (its tick mark at x 175, samples' truth file)
    await pickTool('place-point');
    const from = await imagePoint(150, 660), to = await imagePoint(150, 420);
    await refreshCanvasBox();
    await dragMarker(from.lx, from.ly, to.lx, to.ly);
    await expect.poll(() => textOf('bar-category-name-0')).toBe('Day 3');
  }, 120000);

  it('names on offer are withdrawn when an undo takes their categories away', async () => {
    await detectAndCalibrateBars();
    await page.getByTestId('undo').click();
    await expect.poll(() => page.getByTestId('name-offer').count()).toBe(0);
    await page.getByTestId('redo').click();
    await expect.poll(() => textOf('category-ticks-summary')).toBe('4 categories');
    expect(await page.getByTestId('name-offer').count()).toBe(0);
  }, 120000);

  it('the category names detection read: Check them opens the review card with them, Day 3 to Day 21, and its Cancel withdraws the offer', async () => {
    await detectAndCalibrateBars();
    await page.getByTestId('name-offer-check').click();
    await page.getByTestId('ocr-review-card').waitFor();
    const names = await page.locator('[data-testid^="ocr-text-"]').evaluateAll((els) => els.map((e) => (e as HTMLInputElement).value));
    expect(names).toEqual(['Day 3', 'Day 7', 'Day 14', 'Day 21']);
    await page.getByTestId('ocr-cancel').click();
    expect(await page.getByTestId('ocr-review-card').count()).toBe(0);
    expect(await page.getByTestId('name-offer').count()).toBe(0);
  }, 120000);

  it('given Cat 1 and Cat n clicked by hand, Calibrate offers no names and opens no review card', async () => {
    await resetWorkspace('bar');
    await markDataArea(100, 100, 500, 400);
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    await clickCategoryTicks([100, 400], [500, 400], 4);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(500);
    expect(await page.getByTestId('ocr-review-card').count()).toBe(0);
    expect(await page.getByTestId('name-offer').count()).toBe(0);
    expect(await textOf('category-names-row')).toMatch(/^Names\s*Read labels from the figure$/);
  });

  // ⚑ The walk notes, "The Categories stage laid out in rows" (David, 2026-11-04: "Try that"), and "The calibration
  // card in one layout, three states" (David, 2026-11-07): the count and Mark categories moved to the heading.
  it('the Categories stage in rows: the count said once on the heading, then Ticks at and Names, and no # Series box', async () => {
    await detectAndCalibrateBars();
    expect(await textOf('category-ticks-summary')).toBe('4 categories');
    expect(await page.getByTestId('category-declared').count()).toBe(0);
    expect(await page.getByTestId('category-series-count').count()).toBe(0);
    expect(await textOf('category-ticks-row')).toMatch(/^Ticks at\s*Boundaries\s*Centres\s*Find the figure's own ticks$/);
    expect(await textOf('category-names-row')).toMatch(/^Names\s*4 read from the labels\s*Use them\s*Check them$/);
    const order = await Promise.all(
      ['category-ticks-row', 'category-names-row'].map(async (id) => (await page.getByTestId(id).boundingBox())!.y)
    );
    expect(order).toEqual([...order].sort((a, b) => a - b));
  }, 120000);

  // ⚑⚑ The data area (v2.7; David 2026-11-01, docs/v2.7-workflow-walk.md, "The data area, apart from the
  // calibration"): a rectangle of its own, where the automatic tools search. The calibration card asks for it first.
  it('the calibration card asks for the data area first: a drag round the plot marks it, and the walk moves on to X1', async () => {
    await resetWorkspace('xy');
    expect(await textOf('calib-chip-data-area')).toMatch(/Data area\s*drag on image/);
    expect(await textOf('tips-bar')).toMatch(/Mark the data area: drag a box from one corner of the plot to the opposite corner/);
    // a click is not the drag it asks for: nothing is placed
    await clickAt(150, 150);
    expect(await page.getByTestId('data-value-input').count()).toBe(0);
    expect(await dataAreaRecorded()).toBeNull();
    await markDataArea(90, 90, 410, 260);
    const a = (await dataAreaRecorded())!;
    const tl = await imagePoint(a.x, a.y), br = await imagePoint(a.x + a.width, a.y + a.height);
    expect([Math.round(tl.lx), Math.round(tl.ly), Math.round(br.lx), Math.round(br.ly)]).toEqual([90, 90, 410, 260]);
    expect(await textOf('calib-chip-data-area')).toMatch(/Data area\s*marked/);
    // the walk moves on to the first point, and a click places it
    expect(await textOf('tips-bar')).toMatch(/Calibration step 1\/4 - X1/);
    await clickAt(100, 250);
    expect(await page.getByTestId('data-value-input').count()).toBe(1);
  });

  it('the data area\'s corners move while the calibration card is open, and not once it is folded', async () => {
    await resetWorkspace('xy');
    await markDataArea(90, 90, 410, 260);
    const before = (await dataAreaRecorded())!;
    // the bottom-right grip, dragged out by 20 and 10
    await dragMarker(410, 260, 430, 270);
    const moved = (await dataAreaRecorded())!;
    expect(moved.x).toBeCloseTo(before.x, 1);
    expect(moved.y).toBeCloseTo(before.y, 1);
    expect(moved.width).toBeGreaterThan(before.width + 5);
    expect(moved.height).toBeGreaterThan(before.height + 3);
    // the card folded: the grips are gone, so the same drag does not move the corner
    await page.getByTestId('calib-fold').click();
    const br = await imagePoint(moved.x + moved.width, moved.y + moved.height);
    await dragMarker(br.lx, br.ly, br.lx + 30, br.ly + 20);
    expect(await dataAreaRecorded()).toEqual(moved);
  });

  it('picking the Data area chip again asks for the drag again, and the new rectangle replaces the old', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.getByTestId('mode-calibrate').click();
    await page.getByTestId('calib-chip-pick-data-area').click();
    expect(await textOf('tips-bar')).toMatch(/Mark the data area: drag a box/);
    await dragMarker(80, 80, 420, 270);
    const a = (await dataAreaRecorded())!;
    const tl = await imagePoint(a.x, a.y);
    expect([Math.round(tl.lx), Math.round(tl.ly)]).toEqual([80, 80]);
    // the data area is where the tools search, not the scale: the figure stays calibrated
    expect(await textOf('calib-status')).toMatch(/^Calibrated/);
  });

  it('Automatic axis detection marks a drawn figure\'s frame as the data area, also where it runs past the last label', async () => {
    // labels-log: X runs -0.5 to 10.5 and is labelled 0 to 10, so the frame is wider than the labelled ticks. Its
    // shape tells the two apart: the frame is 223.2 x 166.3 pt (0.745), the box round the ticks 202.9 x 166.3 (0.820).
    await resetWorkspace('xy');
    await stubOpenProjectDialog(path.join(__dirname, '../../engine/__tests__/fixtures/vector/labels-log.pdf'));
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
    await page.getByTestId('capture-figure').click();
    await page.getByTestId('figure-kind').waitFor({ timeout: 5000 }).catch(async () => {
      await page.getByTestId('calib-fold').click();
      await page.getByTestId('figure-kind').waitFor({ timeout: 5000 });
    });
    await page.getByTestId('auto-axis-detect').click();
    await expect.poll(() => dataAreaRecorded()).not.toBeNull();
    await expect.poll(async () => (await textOf('calib-chip-x2')).replace(/\s/g, '')).toBe('X210');
    const a = (await dataAreaRecorded())!;
    expect(a.height / a.width).toBeCloseTo(166.32 / 223.2, 2);
    // one press is one undo step: the data area and the points go together (code review, 2026-11-02)
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur?.());
    await page.keyboard.press('Control+z');
    await expect.poll(() => dataAreaRecorded()).toBeNull();
    expect((await textOf('calib-chip-x2')).replace(/\s/g, '')).not.toBe('X210');
  });

  it('every graph type gets the data area first: on a polar, ternary, map, circular chart recorder, spider and pie figure the card asks for it before the first point (David, 2026-11-02)', async () => {
    for (const id of ['polar', 'ternary', 'map', 'ccr', 'spider', 'pie'] as const) {
      await resetWorkspace(id);
      expect(await textOf('calib-chip-data-area'), id).toMatch(/Data area\s*drag on image/);
      expect(await textOf('tips-bar'), id).toMatch(/Mark the data area: drag a box from one corner of the plot to the opposite corner/);
    }
  }, 90000);

  it('a graph type change to a polar figure keeps the data area too: the same picture, the same rectangle', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    const before = (await dataAreaRecorded())!;
    await page.getByTestId('axes-type-trigger').click();
    await page.getByTestId('axes-option-polar').click();
    await expect.poll(() => textOf('axes-type-trigger')).toContain('Polar');
    expect(await dataAreaRecorded()).toEqual(before);
  });

  it('a graph type change keeps the data area: the same picture, the same rectangle', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    const before = (await dataAreaRecorded())!;
    await page.getByTestId('axes-type-trigger').click();
    await page.getByTestId('axes-option-contour').click();
    await expect.poll(() => textOf('axes-type-trigger')).toContain('Contour');
    expect(await dataAreaRecorded()).toEqual(before);
  });

  it('a picked Data area chip is put down when the user leaves the card, so a later visit does not swallow clicks', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.getByTestId('mode-calibrate').click();
    await page.getByTestId('calib-chip-pick-data-area').click();
    expect(await textOf('tips-bar')).toMatch(/Mark the data area/);
    await page.getByTestId('mode-pan').click();
    await page.getByTestId('mode-calibrate').click();
    expect(await textOf('tips-bar')).not.toMatch(/Mark the data area/);
    expect(await textOf('calib-chip-data-area')).toMatch(/marked/);
  });

  it('Automatic axis detection that fixes no point says so in the bottom bar, with the warning triangle', async () => {
    await resetWorkspace('xy');
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur?.());
    await app.evaluate(({ ipcMain }) => {
      ipcMain.removeHandler('figdet:detect');
      ipcMain.handle('figdet:detect', async () => ({ detections: [] }));
    });
    await page.getByTestId('auto-axis-detect').click();
    await expect.poll(() => textOf('tips-bar'), { timeout: 15000 }).toMatch(/No calibration points could be fixed on this figure/);
    expect(await page.getByTestId('tips-bar-warning').count()).toBe(1);
    // nothing found, nothing placed: the walk still asks for its first step, the data area (v2.7)
    expect(await textOf('calib-chip-data-area')).toMatch(/drag on image/);
  }, 60000);

  // David's screenshots, 2026-11-08: "Mark the legend first" was still in the bottom bar after Find lines had read the
  // curve, and again on the next figure. A refusal belongs to the gesture that raised it.
  it('a refusal in the bottom bar goes when another tool is picked, and does not follow the user to the next figure', async () => {
    await resetWorkspace('xy');
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur?.());
    await app.evaluate(({ ipcMain }) => {
      ipcMain.removeHandler('figdet:detect');
      ipcMain.handle('figdet:detect', async () => ({ detections: [] }));
    });
    await page.getByTestId('auto-axis-detect').click();
    await expect.poll(() => page.getByTestId('tips-bar-warning').count(), { timeout: 15000 }).toBe(1);
    await page.getByTestId('mode-pan').click();
    await expect.poll(() => page.getByTestId('tips-bar-warning').count(), { timeout: 5000 }).toBe(0);
    expect(await textOf('tips-bar')).not.toMatch(/No calibration points could be fixed/);
    // raised again, then a new figure
    await page.getByTestId('mode-calibrate').click();
    await page.getByTestId('auto-axis-detect').click();
    await expect.poll(() => page.getByTestId('tips-bar-warning').count(), { timeout: 15000 }).toBe(1);
    await resetWorkspace('xy');
    await expect.poll(() => page.getByTestId('tips-bar-warning').count(), { timeout: 5000 }).toBe(0);
  }, 60000);

  it('bundles the source PDF into the saved project, and restores it (checkpoint 104)', async () => {
    await resetWorkspace('xy'); // establishes wiring
    const pdfPath = tempFilePath('pdf');
    fs.writeFileSync(pdfPath, makePdf(1));
    await stubOpenProjectDialog(pdfPath);
    await page.getByTestId('open-image-button').click();
    // Wait for the PDF to actually open (the disclosure chip appears), not just
    // for the stale sample image to be fitted -- §5 disclosure, and it's the
    // deterministic signal the source PDF is now held.
    await page.getByTestId('source-pdf-bundled').waitFor({ state: 'visible' });

    // Capture the page as the figure, calibrate, and save the project.
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(100);
    await calibrateXYStandard();
    const savePath = tempFilePath('zip');
    await stubSaveDialog(savePath);
    await page.getByTestId('save-project').click();
    await page.waitForTimeout(400);

    // The source PDF is a real entry in the archive -- the evidence travels.
    const entries = unzipSync(fs.readFileSync(savePath));
    expect(Object.keys(entries)).toContain('source.pdf');
    expect([...entries['source.pdf']!.subarray(0, 4)]).toEqual([0x25, 0x50, 0x44, 0x46]); // %PDF

    // Reopen -> the disclosure chip returns (the source still travels with it).
    // Re-point the open dialog at the sample first (this test re-stubbed it to
    // the PDF), so resetWorkspace opens a plain image and clears the source.
    await app.evaluate(({ dialog }, p) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
    }, SAMPLE_IMAGE);
    await resetWorkspace('xy');
    expect(await page.getByTestId('source-pdf-bundled').count()).toBe(0);
    await stubOpenProjectDialog(savePath);
    await page.getByTestId('open-project').click();
    await page.waitForTimeout(400);
    expect(await page.getByTestId('source-pdf-bundled').count()).toBe(1);

    fs.unlinkSync(pdfPath);
    fs.unlinkSync(savePath);
  });

  it('opening an example while a PDF is open drops the stale source PDF (post-v0.4 audit - D1)', async () => {
    await resetWorkspace('xy');
    const pdfPath = tempFilePath('pdf');
    fs.writeFileSync(pdfPath, makePdf(1));
    await stubOpenProjectDialog(pdfPath);
    await page.getByTestId('open-image-button').click();
    await page.getByTestId('source-pdf-bundled').waitFor({ state: 'visible' }); // PDF held

    // Help -> Open example loads via loadImageFromSrc directly (no onImageOpened),
    // so before the fix closePdf never ran: the example inherited the PDF as its
    // source and Save would have bundled the unrelated PDF as source.pdf.
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('example-polar').waitFor({ state: 'visible' });
    await page.getByTestId('example-polar').click();

    // Re-point the dialog back at the sample NOW (before any assertion that could
    // throw) so a later-test resetWorkspace never re-opens this PDF.
    await app.evaluate(({ dialog }, p) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
    }, SAMPLE_IMAGE);

    // The example loaded => its resetDocument ran, so the PDF pager is gone. This
    // is a deterministic wait, unlike waitForImageFitted, which can return on the
    // stale already-fitted PDF frame before openExample's async chain runs.
    await page.getByTestId('pdf-pager').waitFor({ state: 'detached' });
    // The D1 fix: closePdf ran (it precedes resetDocument in openExample), so the
    // source-PDF chip is gone -- the example did NOT inherit the paper's PDF.
    await page.getByTestId('source-pdf-bundled').waitFor({ state: 'detached' });
    fs.unlinkSync(pdfPath);
  });

  // Build a browser DataTransfer holding one File from base64 bytes, for
  // dispatching a synthetic drop (checkpoint 98's T1/T2 tests).
  async function dropFile(base64: string, fileName: string, type: string) {
    const dt = await page.evaluateHandle(
      ({ b64, name, mime }) => {
        const bin = atob(b64);
        const bytes = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
        const file = new File([bytes], name, { type: mime });
        const data = new DataTransfer();
        data.items.add(file);
        return data;
      },
      { b64: base64, name: fileName, mime: type }
    );
    await page.dispatchEvent('[data-testid="canvas-container"]', 'drop', { dataTransfer: dt });
  }

  it('opens a PDF dropped onto the canvas, not just via the dialog (checkpoint 98 - T1)', async () => {
    await resetWorkspace('xy');
    // The drop/paste handlers used to pre-filter to image/* before the PDF
    // branch could run, so a dropped PDF was reported as an unsupported image.
    await dropFile(makePdf(2).toString('base64'), 'dropped.pdf', 'application/pdf');
    // Wait for the PDF itself to open (the pager), not just for *an* image to
    // fit -- resetWorkspace already left the sample image fitted, so
    // waitForImageFitted can return on that stale state before the async PDF
    // render lands.
    await page.getByTestId('pdf-page-label').waitFor({ state: 'visible' });
    expect(await textOf('pdf-page-label')).toMatch(/Page 1 \/ 2/);
    expect(await textOf('provenance')).toMatch(/dropped\.pdf/);
  });

  it('dropping an image while a PDF is open clears the stale PDF + provenance (checkpoint 98 - T2)', async () => {
    await resetWorkspace('xy');
    const pdfPath = tempFilePath('pdf');
    fs.writeFileSync(pdfPath, makePdf(2));
    await stubOpenProjectDialog(pdfPath);
    await page.getByTestId('open-image-button').click();
    await page.getByTestId('pdf-pager').waitFor({ state: 'visible' }); // PDF open (not the stale sample image)

    // Drop a plain PNG on top. Before checkpoint 98 the drop bypassed the
    // document reset, leaving the pager showing and provenance still citing the
    // PDF -- so a save recorded the image as coming from a PDF it never did.
    await dropFile(fs.readFileSync(SAMPLE_IMAGE).toString('base64'), 'plain.png', 'image/png');
    await page.getByTestId('pdf-pager').waitFor({ state: 'detached' }); // PDF closed
    expect(await page.getByTestId('provenance').count()).toBe(0); // no stale citation

    fs.unlinkSync(pdfPath);
  });

  it('re-opens a PDF after closing one via an image, without breaking (checkpoint 100 - T4)', async () => {
    await resetWorkspace('xy');
    const pdfPath = tempFilePath('pdf');
    fs.writeFileSync(pdfPath, makePdf(2));

    // Open PDF (parses doc A) -> open a plain image (closePdf destroys doc A) ->
    // open the PDF again (parses doc B; openPdf's own destroy of the now-null
    // ref must be safe). Guards the T4 fix's destroy path against breaking reuse.
    await stubOpenProjectDialog(pdfPath);
    await page.getByTestId('open-image-button').click();
    await page.getByTestId('pdf-pager').waitFor({ state: 'visible' });

    await dropFile(fs.readFileSync(SAMPLE_IMAGE).toString('base64'), 'plain.png', 'image/png');
    await page.getByTestId('pdf-pager').waitFor({ state: 'detached' });

    await stubOpenProjectDialog(pdfPath);
    await page.getByTestId('open-image-button').click();
    await page.getByTestId('pdf-pager').waitFor({ state: 'visible' });
    expect(await textOf('pdf-page-label')).toMatch(/Page 1 \/ 2/);

    fs.unlinkSync(pdfPath);
  });

  it('shows an error instead of saving when the axes aren\'t calibrated yet', async () => {
    await resetWorkspace('xy');
    // An image is loaded (resetWorkspace's own setup) but calibration was
    // reset -- Save Project should refuse with a clear message rather than
    // writing a project with no axes/dataset to reopen later.
    await page.getByTestId('save-project').click();
    await page.waitForTimeout(150);
    expect(await textOf('project-error')).toMatch(/Calibrate the axes/);
  });

  it('opens a previously saved project, restoring calibration, the data point, and the image', async () => {
    await resetWorkspace('xy'); // establishes canvasBox/electronAPI wiring; its own placeholder image gets replaced below
    const projectPath = writeXYProjectFixture();
    await stubOpenProjectDialog(projectPath);

    await page.getByTestId('open-project').click();
    await page.waitForTimeout(400);

    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);
    // v2.0: the trigger displays the active type's own label text ('XY',
    // not the config id 'xy'), same as the MUI Select it replaced did.
    expect(await textOf('axes-type-trigger')).toContain('XY');
    // The selector carries a visible "Graph type" caption so a first-time user
    // knows the bare "XY" chip is the type to change before calibrating a
    // non-XY figure (only what's on screen).
    expect(await textOf('axes-type-label')).toBe('Graph type');
    await expectRow([5, 5]);

    fs.unlinkSync(projectPath);
  });

  it('saves and reopens a recorded measurement (checkpoint 56)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await enterMeasureMode();
    await clickAt(350, 250); // slope points → records one measurement
    await clickAt(450, 200);
    expect(await page.locator('[data-testid^="measure-row-"]').count()).toBe(1);

    const savePath = tempFilePath('json');
    await stubSaveDialog(savePath);
    await page.getByTestId('save-project').click();
    await page.waitForTimeout(300);
    const written = readSavedProjectJson(savePath); // checkpoint 94: zip container
    expect(written.measurements).toHaveLength(1);
    expect((written.measurements as { tool: string }[])[0]!.tool).toBe('slope');

    // Reopen (opens in Place Point mode) → the measurement is restored and
    // shows again once the Measure card is reopened.
    await stubOpenProjectDialog(savePath);
    await page.getByTestId('open-project').click();
    await page.waitForTimeout(400);
    await page.getByTestId('mode-measure').click();
    expect(await page.locator('[data-testid^="measure-row-"]').count()).toBe(1);

    fs.unlinkSync(savePath);
  });

  it('nudges a recorded measurement vertex with the arrow keys, re-deriving its value (checkpoint 128)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await enterMeasureMode();
    // Click well right of the folded-out Measure card (it overlays the left of the
    // canvas) and let the mode settle, so the slope reliably records here rather
    // than tripping the documented measure-recording flake.
    await page.waitForTimeout(200);
    await clickAt(460, 300); // slope endpoint A
    await clickAt(660, 180); // slope endpoint B → records one slope measurement
    const row = page.locator('[data-testid^="measure-row-"]').first();
    await row.waitFor({ state: 'visible' });
    expect(await page.locator('[data-testid^="measure-row-"]').count()).toBe(1);
    const before = await row.textContent();

    // Click endpoint A to select it, then nudge it up: the slope re-derives from
    // the moved pixel, so the displayed value changes (proof it's live, not frozen
    // - the "unfrozen measurements" defect this closes).
    await clickAt(460, 300);
    expect(await textOf('tips-bar')).toMatch(/Measurement point selected/i);
    for (let i = 0; i < 12; i++) await page.keyboard.press('ArrowUp');
    const after = await row.textContent();
    expect(after).not.toBe(before);
  });

  it('appends a Measurements block to the exported CSV (checkpoint 56)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await enterMeasureMode();
    await clickAt(350, 250);
    await clickAt(450, 200);

    const csvPath = tempFilePath('csv');
    await stubSaveDialog(csvPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-csv').click(); // pick CSV from the format menu
    // Poll the exported file instead of a fixed 300ms sleep: the export writes via
    // async IPC, and under full-suite load that write can outlast the sleep -- a
    // pre-existing flake the D1 test's ~16s made reproducible. Deterministic, and
    // faster on success. (Uses the expect.poll idiom already in this file.)
    await expect
      .poll(() => (fs.existsSync(csvPath) ? fs.readFileSync(csvPath, 'utf8') : ''))
      .toContain('Measurements');
    const csv = fs.readFileSync(csvPath, 'utf8');
    expect(csv).toMatch(/slope/);

    fs.unlinkSync(csvPath);
  });

  it('exports a small-magnitude value at its true resolution, not a zero (v1.0 export blocker)', async () => {
    // A Y axis over 0..0.01 (150px): the case the old fixed 2-decimal round zeroed.
    await resetWorkspace('xy');
    await markDataArea(100, 100, 400, 250); // the card asks for the data area first (v2.7)
    await clickAt(100, 250);
    await confirmValue('0');
    await clickAt(400, 250);
    await confirmValue('10');
    await clickAt(100, 250);
    await confirmValue('0');
    await clickAt(100, 100);
    await confirmValue('0.01');
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    // Point at local (250, 200): Y = (250-200)/(250-100)*0.01 = 0.00333...
    await pickTool('place-point');
    await clickAt(250, 200);

    const csvPath = tempFilePath('csv');
    await stubSaveDialog(csvPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-csv').click();
    await expect.poll(() => (fs.existsSync(csvPath) ? fs.readFileSync(csvPath, 'utf8') : '')).toContain('0.003');
    const csv = fs.readFileSync(csvPath, 'utf8');
    // The Y value survived (would have been rounded to 0 by the old 2-decimal gate).
    expect(csv).toMatch(/0\.0033/);
    fs.unlinkSync(csvPath);

    // Full-precision opt-in emits more digits than the auto (resolution) rounding.
    const fullPath = tempFilePath('csv');
    await stubSaveDialog(fullPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-full-precision').locator('input').check();
    await page.getByTestId('export-format-csv').click();
    await expect.poll(() => (fs.existsSync(fullPath) ? fs.readFileSync(fullPath, 'utf8') : '')).toContain('0.003');
    const full = fs.readFileSync(fullPath, 'utf8');
    // e.g. 0.0033333333... -- more decimals than the auto export's ~0.0033.
    expect(full).toMatch(/0\.00333\d/);
    fs.unlinkSync(fullPath);
  });

  it('⚑⚑ Ctrl+S reports a failed save too, not just the button (audit F6b)', async () => {
    // ⚠️ THE FIX LANDED ON THE MOUSE AND MISSED THE KEYBOARD. F6 wrapped the
    // Save Project BUTTON, and the shortcut printed as a KeyTip on that very
    // button still called `void saveProject()` - a rejected promise handed to
    // nothing. The lint rule that found F6 cannot see this shape: `() => void
    // fn()` is not "a promise-returning function passed where void is expected",
    // so the rule's blind spot became the sweep's blind spot.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175);

    await app.evaluate(({ dialog }) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: '/proc/definitely-not-writable/p.zip' });
    });
    await page.keyboard.press('Control+s');
    await page.waitForTimeout(800);

    const banner = await page.getByTestId('project-error').textContent().catch(() => null);
    expect(banner ?? '').not.toBe('');
  }, 60000);

  it('⚑⚑ a save that FAILS says so, instead of looking like it worked (audit F6)', async () => {
    // ⚠️⚠️ SILENT DATA LOSS. `dialog:saveFile` calls `fs.writeFileSync` with no
    // try/catch, so a write that throws - read-only path, no permission, full
    // disk - rejects the IPC. `saveProject` awaits it with no catch and is
    // wired straight to onClick, so the rejection is unhandled: no dialog, no
    // banner, nothing in the panel. The user believes the project is on disk.
    //
    // ⚑ The dialog is stubbed to SUCCEED and the write itself made to fail,
    // because that is the real shape of the failure: the user picked a path and
    // everything looked normal right up to the point where nothing happened.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175);

    await app.evaluate(({ dialog }) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: '/proc/definitely-not-writable/p.zip' });
    });
    await page.getByTestId('save-project').click();
    await page.waitForTimeout(600);

    // Something on screen has to say the save did not happen.
    const banner = await page.getByTestId('project-error').textContent().catch(() => null);
    expect(banner ?? '').not.toBe('');
  }, 60000);

  it('⚑⚑ the rule above the figure-snapshot heading is actually DRAWN (audit F2)', async () => {
    // The v1.5 audit separated the PNG button from the data formats because the
    // note above them says those formats "do not carry the figure image", and
    // with no boundary the two contradicted each other on one screen. Its own
    // words: *"The rule gets a visible edge."*
    //
    // ⚠️ THE EDGE HAS NEVER EXISTED. The style read `${theme.color.border}`, and
    // that token is an OBJECT (`{regular, hover}`), so the declaration resolved
    // to `1px solid [object Object]`, which the engine discards whole.
    //
    // ⚑ COMPUTED, not present. The element was always in the DOM and its inline
    // style always looked right in the source, so any assertion about the
    // heading's existence or text passed all release. Only the rendered border
    // width can tell the difference - the same lesson as the picked-cell test,
    // which measures the matrix box rather than asking whether it looks stable.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.getByTestId('export-csv').click();
    await page.waitForTimeout(200);

    const width = await page
      .getByTestId('export-figure-heading')
      .evaluate((el) => getComputedStyle(el).borderTopWidth);
    expect(width).not.toBe('0px');
  }, 60000);

  it('saves a PNG snapshot as real binary bytes (checkpoint 93)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // a placed point so the overlay has something to composite

    const pngPath = tempFilePath('png');
    await stubSaveDialog(pngPath);
    await page.getByTestId('export-csv').click(); // open the Export menu
    await page.getByTestId('export-format-png').click(); // pick PNG
    await page.waitForTimeout(300);

    // Read as raw bytes, not text: the whole point of the binary IPC write path
    // (checkpoint 93) is that the base64 payload is decoded to bytes before
    // writing. The 8-byte PNG signature only survives a genuine binary write --
    // the old utf8 path would have written the base64 STRING and mangled it.
    const bytes = fs.readFileSync(pngPath);
    expect(bytes.length).toBeGreaterThan(1000); // a real rendered canvas, not an empty stub
    expect([...bytes.subarray(0, 8)]).toEqual([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

    fs.unlinkSync(pngPath);
  });

  it('derives the snapshot filename from the source image (checkpoint 93)', async () => {
    await resetWorkspace('xy');
    // Capture the options the Save dialog is opened with, so we can assert the
    // default filename PlotTracer proposes -- an image-derived name, not a
    // hardcoded one that would collide when batching a folder.
    const pngPath = tempFilePath('png');
    await app.evaluate(({ dialog }, p) => {
      (globalThis as Record<string, unknown>).__lastSaveOpts = null;
      // Cast around Electron's overloaded showSaveDialog type (as the zero-arg
      // stubSaveDialog helper does implicitly) so we can capture the options.
      dialog.showSaveDialog = (async (_win: unknown, opts: unknown) => {
        (globalThis as Record<string, unknown>).__lastSaveOpts = opts;
        return { canceled: false, filePath: p };
      }) as unknown as typeof dialog.showSaveDialog;
    }, pngPath);
    await page.getByTestId('export-csv').click(); // open the Export menu
    await page.getByTestId('export-format-png').click(); // pick PNG
    await page.waitForTimeout(200);
    const opts = await app.evaluate(() => (globalThis as Record<string, unknown>).__lastSaveOpts as { defaultPath?: string });
    expect(opts?.defaultPath).toMatch(/-annotated\.png$/);
    fs.unlinkSync(pngPath);
  });

  it('exports every series side by side when the scope is "All series" (checkpoint 60)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.getByTestId('series-name').fill('Control');
    await page.getByTestId('series-name').blur();
    await clickAt(250, 175); // Control (5, 5)
    await addSeries();
    await page.waitForTimeout(100);
    await page.getByTestId('series-name').fill('Treated');
    await page.getByTestId('series-name').blur();
    await clickAt(400, 100); // Treated (10, 10)

    await page.getByTestId('export-scope-all').click();
    const csvPath = tempFilePath('csv');
    await stubSaveDialog(csvPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-csv').click(); // pick CSV from the format menu
    await page.waitForTimeout(300);
    const csv = fs.readFileSync(csvPath, 'utf8');
    // One named column per series/dim, both series in one row (no pixel columns).
    expect(csv.split('\n')[0]).toBe('#,Control X,Control Y,Treated X,Treated Y');
    expect(csv).not.toMatch(/x_px/);
    fs.unlinkSync(csvPath);
  });

  it('exporting one series of two does not count as saving the work; exporting both does', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175);
    await addSeries();
    await clickAt(400, 100);
    const exportCsv = async (scope: 'active' | 'all') => {
      const file = tempFilePath('csv');
      await page.getByTestId(`export-scope-${scope}`).click();
      await stubSaveDialog(file);
      await page.getByTestId('export-csv').click();
      await page.getByTestId('export-format-csv').click();
      await expect.poll(() => fs.existsSync(file) && fs.statSync(file).size > 0).toBe(true);
      await page.waitForTimeout(200);
      fs.unlinkSync(file);
    };
    await exportCsv('active');
    expect(await asksBeforeReplacing()).toBe(true);
    await exportCsv('all');
    expect(await asksBeforeReplacing()).toBe(false);
  });

  it('exports TSV (tab-delimited) via the format menu (checkpoint 61)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // (5, 5)
    const tsvPath = tempFilePath('tsv');
    await stubSaveDialog(tsvPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-tsv').click();
    await page.waitForTimeout(300);
    const tsv = fs.readFileSync(tsvPath, 'utf8');
    // Headers are the axes' own labels now (checkpoint 76), not value1/value2.
    expect(tsv.split('\n')[0]!.split('\t')).toEqual(['x_px', 'y_px', 'X', 'Y']);
    expect(tsv).not.toContain(','); // tab-delimited, no stray commas
    fs.unlinkSync(tsvPath);
  });

  it('exports structured JSON via the format menu (checkpoint 61)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.getByTestId('series-name').fill('Control');
    await page.getByTestId('series-name').blur();
    await clickAt(250, 175); // Control (5, 5)
    await page.getByTestId('export-scope-all').click();

    const jsonPath = tempFilePath('json');
    await stubSaveDialog(jsonPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-json').click();
    await page.waitForTimeout(300);
    const doc = JSON.parse(fs.readFileSync(jsonPath, 'utf8'));
    expect(doc.series[0].name).toBe('Control');
    expect(doc.series[0].points[0].X).toBeCloseTo(5, 5);
    expect(doc.series[0].points[0].Y).toBeCloseTo(5, 5);
    fs.unlinkSync(jsonPath);
  });

  it('exports an R data.frame via the format menu (v1.1 #3)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // (5, 5)
    const rPath = tempFilePath('R');
    await stubSaveDialog(rPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-r').click();
    await page.waitForTimeout(300);
    const r = fs.readFileSync(rPath, 'utf8');
    // A named data.frame with one vector per column; the flat XY header's names
    // (x_px, y_px, X, Y) are all valid R names, so no check.names override.
    expect(r).toContain('data <- data.frame(');
    expect(r).toContain('X = c(');
    expect(r).toContain('Y = c(');
    expect(r).toContain('stringsAsFactors = FALSE');
    expect(r).not.toContain('check.names');
    fs.unlinkSync(rPath);
  });

  it('says what an export will NOT carry, before a format is chosen', async () => {
    // The disclosure has to be SEEN to do anything, and a unit test cannot prove
    // the popover renders it -- the engine's claims are checked in
    // engine/__tests__/exportCapability.test.ts, this checks they reach the eye.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175);
    await page.getByTestId('export-csv').click(); // open the Export menu
    const note = await page.getByTestId('export-omission-note').textContent();
    expect(note).toMatch(/figure image/i);
    expect(note).toMatch(/axis calibration/i);
    // A warning with no door out is just noise, so it names what DOES keep them.
    expect(note).toMatch(/save a project/i);
    // And it must NOT claim to lose what it actually carries: point roles,
    // measurements and fits all ride into every export.
    expect(note).not.toMatch(/role/i);
  });

  it('copies the extracted data to the clipboard in the chosen format (v1.1 #4)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // (5, 5)
    await page.getByTestId('export-csv').click();
    // Copy (not save): no save dialog is armed, so a leak into the file path
    // would throw. The menu stays open and the row shows a "Copied" tick.
    await page.getByTestId('export-copy-csv').click();
    await page.waitForTimeout(200);
    expect(await page.getByTestId('export-menu').isVisible()).toBe(true);
    // The renderer wrote via navigator.clipboard; read it back through Electron's
    // own clipboard module in the main process (the same OS clipboard).
    const copied = await app.evaluate(({ clipboard }) => clipboard.readText());
    const lines = copied.split('\n');
    expect(lines[0]).toBe('x_px,y_px,X,Y');
    const cells = lines[1]!.split(',').map(Number);
    expect(cells.slice(2)).toEqual([expect.closeTo(5, 6), expect.closeTo(5, 6)]); // the (5,5) point
  });

  it('exports a flat (ungrouped) dataset to CSV with the expected header and rows', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // (5, 5)
    // Deliberately not (100,250) -- that's the shared X1/Y1 calibration
    // handle's own pixel, which would consume the click instead of adding a
    // data point (see this file's other describe blocks' notes on this
    // exact trap). (400,100) isn't any placed handle's pixel.
    await clickAt(400, 100); // (10, 10)

    const csvPath = tempFilePath('csv');
    await stubSaveDialog(csvPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-csv').click(); // pick CSV from the format menu
    await page.waitForTimeout(300);

    // x_px/y_px are image-space pixel coordinates (Dataset's stored pixel),
    // not the local screen coordinates clicked -- those differ whenever the
    // canvas's fit-to-container scale/offset isn't exactly 1/(0,0), so only
    // the ratio-invariant X/Y columns are checked exactly here (the CSV export
    // still carries pixel columns, unlike the on-screen spreadsheet which drops
    // them -- checkpoint 57). Headers are the axes' own labels (checkpoint 76).
    const lines = fs.readFileSync(csvPath, 'utf8').split('\n');
    expect(lines[0]).toBe('x_px,y_px,X,Y');
    const row1 = lines[1]!.split(',').map(Number);
    expect(row1.slice(2)).toEqual([expect.closeTo(5, 6), expect.closeTo(5, 6)]);
    const row2 = lines[2]!.split(',').map(Number);
    expect(row2.slice(2)).toEqual([expect.closeTo(10, 6), expect.closeTo(10, 6)]);

    fs.unlinkSync(csvPath);
  });

  it('exports a Box Plot (Point Groups) dataset to CSV as one row per category', async () => {
    await resetWorkspace('boxplot');
    await markDataArea(100, 100, 500, 400); // the card asks for the data area first (v2.7)
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    // ⚑ …and the CATEGORY axis, the other half of the same walk since v2.3.
    // The axis runs x 100..500; the clicks are its first and last tick marks (v2.7).
    await clickCategoryTicks([100, 400], [500, 400], 4);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    await pickTool('place-point'); // Calibrate picks no tool (David, 2026-11-01)
    for (const py of [385, 355, 325, 295, 265]) {
      await clickAt(300, py); // reads back exactly 0.5, 1.5, 2.5, 3.5, 4.5
    }

    const csvPath = tempFilePath('csv');
    await stubSaveDialog(csvPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-csv').click(); // pick CSV from the format menu
    await page.waitForTimeout(300);

    const lines = fs.readFileSync(csvPath, 'utf8').split('\n');
    // F21: the box's own category coordinate leads the row. ⚑ A2 renamed it to
    // `Position`: with no axis marked the frame is derived from the boxes' own
    // spacing, so the coordinate is measured rather than being the name-list
    // index in capture order. No extent columns, because a box's five clicks
    // are five values on ONE category and say nothing about a width.
    expect(lines[0]).toBe('Position,category,Whisker Lo,Q1,Median,Q3,Whisker Hi');
    const [, category, ...values] = lines[1]!.split(',');
    // v2.0, 2026-07-30: no more invented "Bar0" default (tenet 9) -- an
    // unnamed category exports as an empty cell, not a fake transcription.
    expect(category).toBe('');
    // closeTo(x, 2), not 6: the values come from pixel clicks mapped through
    // the canvas view, and checkpoint 39's canvas-dominant layout made the
    // canvas larger with a different fit scale, so the same clicks land
    // sub-pixel-differently (~1e-4). The old 6-digit tolerance was an artifact
    // of the fixed-500px canvas producing pixel-exact clicks; 2 decimals is
    // the same effective tolerance the XY tests already get from toFixed(3).
    expect(values.map(Number)).toEqual([
      expect.closeTo(0.5, 2),
      expect.closeTo(1.5, 2),
      expect.closeTo(2.5, 2),
      expect.closeTo(3.5, 2),
      expect.closeTo(4.5, 2),
    ]);

    fs.unlinkSync(csvPath);
  });

  it('a plain Bar chart exports a Category column and its DERIVED Value (v2.0)', async () => {
    // v2.0: Bar is now tuple-shaped (its own 2-slot interval record), so the
    // export is the tuple shape (category, its two raw ends, the derived
    // Value) -- not the old flat x_px,y_px,Category,Y shape a single click
    // used to produce. ⚑ Called `Category` since v1.3 -- it was WPD's
    // inherited `Label`, the one surface using a different word for what the
    // table, Box Plot and the categorical export all call a Category.
    await resetWorkspace('bar');
    await markDataArea(300, 100, 500, 400); // the card asks for the data area first (v2.7)
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    // ⚑ …and the CATEGORY axis, on the first and last of its four tick marks (v2.7: there is no common origin on a
    // bar chart, Cat 1 is a category's tick mark).
    await clickCategoryTicks([300, 400], [500, 400], 4);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);

    await pickTool('place-point'); // Calibrate picks no tool (David, 2026-11-01)
    await dragMarker(300, 400, 300, 250); // baseline (value 0) to value 5, one bar

    const csvPath = tempFilePath('csv');
    await stubSaveDialog(csvPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-csv').click();
    await page.waitForTimeout(300);

    const lines = fs.readFileSync(csvPath, 'utf8').split('\n');
    // F21: the bar's category coordinate leads the row, renamed by A2 - see the
    // Box Plot case above.
    // ⚑⚑ AND THE EXTENT COLUMNS ARE THERE NOW (v2.3). This used to say "one bar,
    // so there is no measurable pitch and no extent columns follow it" - true
    // while a bar chart could be captured with no category axis, because the
    // frame had to be DERIVED from the bars themselves and one bar cannot supply
    // a pitch. The axis is calibrated in the walk now, so the bands are declared
    // and the bar's own width is measured against them.
    // ⚑⚑ NO `Min`/`Max` SINCE v2.5. A bar is measured FROM the figure's common
    // origin, so the near corner's reading is not a value on this axis: the
    // origin is stated once in the `Figure` block below, the far corner is
    // `Value`, and both corners' category coordinates are the position span.
    expect(lines[0]).toBe('Position,category,Position min,Position max,Value');
    const cells = lines[1]!.split(',').slice(1);
    // v2.0, 2026-07-30: no more invented "Bar0" default (tenet 9) -- the
    // category column is still present and exported (proven by lines[0]'s
    // header above), just empty until the user actually types a name.
    expect(cells[0]).toBe('');
    expect(Number(cells[3])).toBeCloseTo(5, 1); // the derived Value

    fs.unlinkSync(csvPath);
  });

  it('the empty-table hint agrees with the tips bar about what a click does (v1.3)', async () => {
    // ⚑ Both lines are on screen at once. The panel used to say "click on the image
    // to add data points" in EVERY mode, while the tips bar said "a plain click does
    // nothing" in By-colour -- so following the panel meant clicking the curve and
    // concluding the app was broken. Caught on a screenshot, not by a test.
    await resetWorkspace('xy');
    await calibrateXYStandard(); // ends on Place points, no points yet

    expect(await page.getByTestId('no-points').textContent()).toContain('click on the image');

    await selectAutoExtract('colour');
    const hint = (await page.getByTestId('no-points').textContent()) ?? '';
    const tip = (await page.getByTestId('tips-bar').textContent()) ?? '';
    expect(tip).toContain('a plain click does nothing');
    expect(hint).toContain('press Trace');
    // The contradiction itself: the panel must not invite a click the tips bar
    // has just said is inert.
    expect(hint).not.toContain('click on the image to add');
  });

  it('offers auto-extract on a Bar chart, By colour only (v2.0 Phase 7)', async () => {
    // ⚑ A correctness FIX, not a new feature layered on top of a still-broken
    // one: every OTHER auto-extract mechanism is a curve tool
    // (pointsFromColumnRuns takes the MIDDLE of a column run), which is why
    // this was refused outright at 59f94a6. What changed is a bar blob's own
    // bounding box IS its two ends -- see engine/barDetectRun.ts -- so the
    // rail button now works instead of staying permanently grey.
    await resetWorkspace('bar');
    await markDataArea(300, 100, 500, 400); // the card asks for the data area first (v2.7)
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    // ⚑ …and the CATEGORY axis, on the first and last of its four tick marks (v2.7: there is no common origin on a
    // bar chart, Cat 1 is a category's tick mark).
    await clickCategoryTicks([300, 400], [500, 400], 4);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);

    await page.getByTestId('mode-data-extraction').click();
    await page.getByTestId('data-extraction-card').waitFor({ state: 'visible' });
    // Only Colour trace applies of the automatic tools -- Fill a region / Follow guide points are curve tools with
    // no slot to file their output into (a bar's two slots are its measured ends, not a curve to follow), same
    // reasoning as the spider's own single-mechanism restriction. Since v2.7 they keep their place in the card,
    // greyed (David, 2026-10-31).
    expect(await page.getByTestId('extract-tool-segment-fill').isDisabled()).toBe(true);
    expect(await page.getByTestId('extract-tool-interpolate').isDisabled()).toBe(true);
    expect(await page.getByTestId('extract-tool-color-trace').isDisabled()).toBe(false);
    await pickTool('color-trace');
    // No curve/scatter shape choice either -- a bar's shape is always its box.
    expect(await page.getByTestId('color-trace-shape').isVisible()).toBe(false);
  });

  it('...but still refuses Colour trace outright on a Box Plot, and says why', async () => {
    // Box Plot shares Bar's calibration but has no "opposite corners" a
    // bounding box could mean for its own five-value record, so it stays in
    // the refused bucket Bar itself has now left.
    await resetWorkspace('boxplot');
    await markDataArea(300, 100, 500, 400); // the card asks for the data area first (v2.7)
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    // ⚑ …and the CATEGORY axis, on the first and last of its four tick marks (v2.7: there is no common origin on a
    // bar chart, Cat 1 is a category's tick mark).
    await clickCategoryTicks([300, 400], [500, 400], 4);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);

    // ⚑ Since v2.7 the refusal lives INSIDE the Data extraction card (David, 2026-10-31): the card opens on every
    // graph, by its button or by 4, and Colour trace is greyed in its place.
    await page.keyboard.press('4');
    await page.getByTestId('data-extraction-card').waitFor({ state: 'visible' });
    const tool = page.getByTestId('extract-tool-color-trace');
    expect(await tool.isDisabled()).toBe(true);
    // The greyed tool explains itself (the v1.0.2 B3 pattern) rather than leaving a
    // dead button -- Parallel Universe David has to learn WHY on screen. A disabled
    // <button> suppresses its own tooltip in Chromium, so the card puts the title
    // on a wrapping span; assert that.
    expect(await tool.locator('xpath=..').getAttribute('title')).toContain('five values');

    // ...while an XY figure still has it, so the gate is graph-type-specific.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    expect(await page.getByTestId('extract-tool-color-trace').isDisabled()).toBe(false);
  });

  it('⚑⚑ A2 - clicking a cell selects THAT cell\'s series, not whichever was active', async () => {
    // 🔴 David, 2026-08-16, on a multi-series figure: *"When I select a point
    // here in this graph, only the 'active' series is highlighted... but I have
    // no way of knowing what is happening when I think that I am selecting the
    // original point value. We need for each cell to be directly linked with its
    // anchor."*
    //
    // ⚑ THE LINK WAS `ROW index -> active series` WHEN IT MUST BE
    // `CELL -> (series, row)`. A cell already knows which series it belongs to;
    // the selection threw that away and re-derived the series from the dropdown.
    //
    // ⚠️ AND IT IS THE "PICTURE LIES" PATTERN: the ring lands on a real point, so
    // nothing looks broken - you simply cannot tell that the thing highlighted is
    // not the thing you clicked.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(200, 200);
    await clickAt(300, 180);
    await addSeries();
    await page.waitForTimeout(150);
    await clickAt(220, 150);
    await clickAt(320, 130);
    await page.waitForTimeout(150);

    // Series 2 is active after adding it. Click a SERIES 1 cell.
    expect(await page.getByTestId('series-select').inputValue()).toBe('1');
    // ⚑ Series 0's own cell, by its own testid. `data-value-*` exists only on
    // the ACTIVE series (it is the click-to-edit span), which is exactly why
    // there was no way to name a cell in another column before this.
    await page.getByTestId('data-cell-0-0-1').click();
    await page.waitForTimeout(200);

    // ⚑ The cell's own series is now the one being worked on, so the canvas ring,
    // the nudge keys, Del and the value editor all address the point that was
    // clicked. Selecting a cell you cannot then act on is the half-fix.
    expect(await page.getByTestId('series-select').inputValue()).toBe('0');

    // ⚑ A1: and the CELL says so, not just its row. A row tint alone cannot
    // answer "which of these columns did I click?", which is the only question a
    // multi-series table raises.
    expect(await page.getByTestId('data-cell-0-0-1').getAttribute('aria-selected')).toBe('true');
    expect(await page.getByTestId('data-cell-1-0-1').getAttribute('aria-selected')).toBe('false');
  });

  it('⚑⚑ A5 - opening an editor moves nothing the user is not editing', async () => {
    // David, 2026-08-16, with two screenshots of one bar chart's DATA POINTS
    // panel, at rest and mid-edit: *"This is the output fields when I'm not
    // trying to edit a cell. This is the same field when I am trying to edit a
    // cell. Not so good consistency."* Every row grew taller, the delete button
    // dropped to its own line, a horizontal scrollbar appeared and the second
    // series' header shifted - none of it the cell he clicked.
    //
    // ⚑ THE CAUSE: an <input> defaults to about 20 characters wide whatever it
    // contains, and the editors took a fixed `width` besides. The resting span
    // is as wide as its text. So the table's natural width jumped the moment a
    // cell opened and the browser resolved it by wrapping and scrolling.
    //
    // ⚑⚑ THE RULE, and its testable form, both David's: *an edit control must
    // occupy the SAME BOX as the value it edits. If entering edit mode moves
    // anything the user was not editing, the control is the wrong size.* So this
    // measures POSITIONS, not styles - it is the only form that cannot be
    // satisfied by a plausible-looking stylesheet.
    await resetWorkspace('bar');
    await markDataArea(300, 100, 500, 400); // the card asks for the data area first (v2.7)
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    // ⚑ …and the CATEGORY axis, on the first and last of its four tick marks (v2.7: there is no common origin on a
    // bar chart, Cat 1 is a category's tick mark).
    await clickCategoryTicks([300, 400], [500, 400], 4);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    await dragMarker(250, 400, 250, 250);
    await dragMarker(400, 400, 400, 200);
    await page.waitForTimeout(150);

    // Everything that is NOT the cell about to be edited.
    const others = ['bar-category-name-1', 'points-table'];
    const before = await Promise.all(others.map((id) => page.getByTestId(id).boundingBox()));

    await page.getByTestId('bar-category-name-0').dblclick();
    await page.waitForTimeout(200);
    expect(await page.getByTestId('bar-category-name-0').evaluate((e) => e.tagName)).toBe('INPUT');

    const after = await Promise.all(others.map((id) => page.getByTestId(id).boundingBox()));
    others.forEach((id, i) => {
      expect(Math.round(after[i]!.x), `${id} x`).toBe(Math.round(before[i]!.x));
      expect(Math.round(after[i]!.y), `${id} y`).toBe(Math.round(before[i]!.y));
      expect(Math.round(after[i]!.width), `${id} width`).toBe(Math.round(before[i]!.width));
      expect(Math.round(after[i]!.height), `${id} height`).toBe(Math.round(before[i]!.height));
    });
  });

  it('types a category name and prefills it into the next series (v1.3 #9)', async () => {
    // A Bar figure's independent variable is a NAME the reader transcribes off
    // the tick labels. v2.0: naming is the shared bar table's own category
    // column (bar-category-name-N, one row per CATEGORY, click-to-edit --
    // see getBarCategoryTable), not a per-series tuple-label field -- so a
    // rename is visible to every series sharing that category at once. The
    // PREFILL algorithm itself (nearest-named-bar-along-the-category-axis)
    // is unchanged, just ported from points to tuples.
    await resetWorkspace('bar');
    await markDataArea(100, 100, 500, 400); // the card asks for the data area first (v2.7)
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    // ⚑ …and the CATEGORY axis, the other half of the same walk since v2.3.
    // ⚑ TWO categories: this figure has two named bars, and the table shows one
    // row per DECLARED category since v2.3.
    await clickCategoryTicks([100, 400], [500, 400], 2);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);

    await pickTool('place-point'); // Calibrate picks no tool (David, 2026-11-01)
    await dragMarker(250, 400, 250, 250); // bar 1 (category 0)
    await dragMarker(400, 400, 400, 200); // bar 2 (category 1)
    await page.getByTestId('bar-category-name-0').dblclick();
    await page.getByTestId('bar-category-name-0').fill('Flax');
    await page.getByTestId('bar-category-name-0').blur();
    await page.getByTestId('bar-category-name-1').dblclick();
    await page.getByTestId('bar-category-name-1').fill('Hemp');
    await page.getByTestId('bar-category-name-1').blur();
    await page.waitForTimeout(100);

    // A second series of the same grouped chart inherits the SAME categories,
    // matched to whichever named bar sits nearest along the category axis --
    // proven by the table staying at 2 rows (not growing to 4) with series
    // 2's own values landing in those same two rows.
    await addSeries();
    await page.waitForTimeout(100);
    await dragMarker(270, 400, 270, 300);
    await dragMarker(420, 400, 420, 260);
    await page.waitForTimeout(100);
    expect(await textOf('bar-category-name-0')).toBe('Flax');
    expect(await textOf('bar-category-name-1')).toBe('Hemp');
    expect(await page.getByTestId('bar-category-name-2').count()).toBe(0); // still 2 rows
    expect(await textOf('bar-cell-0-0')).not.toBe('-'); // series 1's Flax bar
    expect(await textOf('bar-cell-1-0')).not.toBe('-'); // series 2's, same row

    // ...and renaming the ROW is a rename of that one shared category, seen by
    // every series bound to it at once -- the whole point of one row per
    // category rather than each series keeping its own independent copy.
    // (v1.3 #9's original bug -- retyping a wrong per-series guess silently
    // renaming another series' genuinely-correct bar -- doesn't recur here:
    // there is no independent per-series copy left TO diverge. Detaching one
    // series' bar into a category of its own, if a prefill guess is wrong,
    // is a different action than renaming this shared row and not this
    // table's job.)
    await page.getByTestId('bar-category-name-1').dblclick();
    await page.getByTestId('bar-category-name-1').fill('Jute');
    await page.getByTestId('bar-category-name-1').blur();
    await page.waitForTimeout(100);
    expect(await textOf('bar-category-name-1')).toBe('Jute');
    expect(await textOf('bar-cell-0-1')).not.toBe('-'); // series 1's bar, same row
    expect(await textOf('bar-cell-1-1')).not.toBe('-'); // series 2's, still the same row

    // The typed name replaces an empty category cell in the file.
    const csvPath = tempFilePath('csv');
    await stubSaveDialog(csvPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-csv').click();
    await page.waitForTimeout(300);
    const lines = fs.readFileSync(csvPath, 'utf8').split('\n');
    // ⚑⚑ A2, AND v2.3 ANSWERS IT AT THE SOURCE. This asserted `Position (in
    // series)` - the heading Line uses to say "two series, no axis marked, so
    // this coordinate is NOT shared between them and a reader must not assume
    // they line up". That heading was the honest report of a real hazard.
    // ▶ The hazard is gone: a calibrated bar-family figure has its category axis
    // by construction, so both series are numbered by the BAND they sit in and
    // the coordinate IS shared. The column can say `Position` and mean it.
    // ⚑ The heading itself survives for the one door that can still produce an
    // unmarked axis - a project saved before v2.3 - which is where its unit test
    // now reaches it (`categoryOfferPromotes.test.ts`).
    // ⚑ No `Min`/`Max` since v2.5 - see the plain-Bar export case above: a bar
    // is measured from the figure's origin, which the `Figure` block states once.
    expect(lines[0]).toBe('Position,category,Position min,Position max,Value');
    expect(lines[1]!.split(',')[1]).toBe('Flax');
    fs.unlinkSync(csvPath);
  });

  it('extracts multiple figures from one PDF source and flips between them (checkpoint 110)', async () => {
    await resetWorkspace('xy'); // establishes canvasBox/electronAPI wiring
    const pdfPath = tempFilePath('pdf');
    fs.writeFileSync(pdfPath, makePdf(2));
    await stubOpenProjectDialog(pdfPath);
    await page.getByTestId('open-image-button').click();
    // Wait for the PDF to actually open (the source is retained -> the extract
    // button appears), not just for the stale prior image to be fitted -- the
    // same deterministic-signal lesson as checkpoint 104.
    await page.getByTestId('extract-another-figure').waitFor({ state: 'visible' });

    // One figure so far: the figure jumper is absent (design §0).
    expect(await page.getByTestId('figure-jumper-status').count()).toBe(0);

    // Capture figure 1 (page 1) and calibrate it.
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(100);
    await calibrateXYStandard();
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);

    // Go back to the source and start a second figure -> now two figures, so the
    // jumper appears (flanking the calibration card), showing the new one active.
    await page.getByTestId('extract-another-figure').click();
    // Two figures now -> the jumper appears (deterministic "second figure" signal).
    await page.getByTestId('figure-jumper-status').waitFor({ state: 'visible' });
    expect(await textOf('figure-jumper-status')).toMatch(/Figure 2 of 2/);

    // Figure 1 is put aside, not saved: leaving now asks (2.9.2 lost both figures without a question).
    expect(await asksBeforeReplacing()).toBe(true);

    // Name figure 2 deliberately (checkpoint 113, §5a). The input pre-fills with
    // the auto-name; a real name persists across figure switches.
    expect(await page.getByTestId('figure-name').inputValue()).toBe('Figure 2');
    await page.getByTestId('figure-name').fill('French Ridge');
    await page.getByTestId('figure-name').blur();
    await page.waitForTimeout(100);
    expect(await page.getByTestId('figure-name').inputValue()).toBe('French Ridge');

    // The second figure is a fresh, un-captured page: capture it too.
    await page.getByTestId('capture-figure').waitFor({ state: 'visible' });
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(100);

    // Flip back to figure 1: the jumper updates AND figure 1's own calibration is
    // restored (each figure keeps its own state; figure 2 is not calibrated). The
    // switch updates status + calibration synchronously (the image reload is async
    // but doesn't affect either).
    await page.getByTestId('figure-prev').click();
    await page.waitForTimeout(250);
    expect(await textOf('figure-jumper-status')).toMatch(/Figure 1 of 2/);
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);
    expect(await page.getByTestId('figure-name').inputValue()).toBe('Figure 1'); // its own auto-name

    // Forward again to figure 2: not calibrated -> the card shows the steps, not
    // the "Calibrated" status; and its deliberate name survived the round trip.
    await page.getByTestId('figure-next').click();
    await page.waitForTimeout(250);
    expect(await textOf('figure-jumper-status')).toMatch(/Figure 2 of 2/);
    expect(await textOf('calibrated-status')).not.toMatch(/Calibrated/);
    expect(await page.getByTestId('figure-name').inputValue()).toBe('French Ridge');

    // Remove figure 2 (checkpoint 112). It has no work to lose, so no confirm;
    // the session drops back to a single figure -> the jumper disappears, and the
    // survivor (figure 1, calibrated) goes live.
    await page.getByTestId('figure-remove').click();
    await page.waitForTimeout(250);
    expect(await page.getByTestId('figure-jumper-status').count()).toBe(0);
    expect(await page.getByTestId('figure-remove').count()).toBe(0);
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);

    fs.unlinkSync(pdfPath);
  });

  it('saves and reopens a MULTI-FIGURE project - every figure, its type, name and active index (checkpoint 115)', async () => {
    await resetWorkspace('xy');
    const pdfPath = tempFilePath('pdf');
    fs.writeFileSync(pdfPath, makePdf(2));
    await stubOpenProjectDialog(pdfPath);
    await page.getByTestId('open-image-button').click();
    await page.getByTestId('extract-another-figure').waitFor({ state: 'visible' });

    // Figure 1: capture, calibrate, one point at (5, 5).
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(100);
    await calibrateXYStandard();
    await clickAt(250, 175); // reads (5, 5)

    // Figure 2: extract from the source, name it, capture, calibrate.
    await page.getByTestId('extract-another-figure').click();
    await page.getByTestId('figure-jumper-status').waitFor({ state: 'visible' });
    await page.getByTestId('figure-name').fill('French Ridge');
    await page.getByTestId('figure-name').blur();
    await page.waitForTimeout(100);
    await page.getByTestId('capture-figure').waitFor({ state: 'visible' });
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(100);
    await calibrateXYStandard();

    // Save the two-figure project as a real .zip.
    const savePath = tempFilePath('zip');
    await stubSaveDialog(savePath);
    await page.getByTestId('save-project').click();
    await page.waitForTimeout(400);
    expect([...fs.readFileSync(savePath).subarray(0, 4)]).toEqual([0x50, 0x4b, 0x03, 0x04]); // PK\x03\x04

    // Open a plain image to drop back to a single-figure session (a genuine
    // reset, so the reopen is a real load). Re-stub the image dialog to the
    // sample -- it currently points at the PDF.
    await app.evaluate(({ dialog }, p) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
    }, SAMPLE_IMAGE);
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
    expect(await page.getByTestId('figure-jumper-status').count()).toBe(0); // single figure again

    // Reopen the multi-figure project.
    await stubOpenProjectDialog(savePath);
    await page.getByTestId('open-project').click();
    await page.getByTestId('figure-jumper-status').waitFor({ state: 'visible' });

    // Both figures came back, active = figure 2 (where we were at save), named.
    expect(await textOf('figure-jumper-status')).toMatch(/Figure 2 of 2/);
    expect(await page.getByTestId('figure-name').inputValue()).toBe('French Ridge');
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);

    // Flip to figure 1: its calibration AND its (5, 5) point are restored.
    await page.getByTestId('figure-prev').click();
    await page.waitForTimeout(250);
    expect(await textOf('figure-jumper-status')).toMatch(/Figure 1 of 2/);
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);
    await expectRow([5, 5]);

    // Audit H2: after reopen the source PDF was re-bundled but not parsed (closePdf
    // ran on load). "Extract another graph" must re-parse it on demand and spawn a
    // new figure -- not be a dead button.
    await page.getByTestId('extract-another-figure').click();
    await page.waitForTimeout(500); // the on-demand loadPdf re-parse is async
    expect(await textOf('figure-jumper-status')).toMatch(/Figure 3 of 3/);

    fs.unlinkSync(pdfPath);
    fs.unlinkSync(savePath);
  });

  it('saves a figure captured AFTER a page flip - no stale-session error (audit H1)', async () => {
    await resetWorkspace('xy');
    const pdfPath = tempFilePath('pdf');
    fs.writeFileSync(pdfPath, makePdf(3)); // 3 pages, so figure 2 can live on a later page
    await stubOpenProjectDialog(pdfPath);
    await page.getByTestId('open-image-button').click();
    await page.getByTestId('extract-another-figure').waitFor({ state: 'visible' });

    // Figure 1: capture + calibrate on page 1.
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(100);
    await calibrateXYStandard();

    // Extract another -> Figure 2 spawns on PAGE 1. Flip to page 3 BEFORE capturing
    // -- the flow that used to leave figs[1].session pointing at the empty page-1
    // session while the live work went to a new one.
    await page.getByTestId('extract-another-figure').click();
    await page.getByTestId('figure-jumper-status').waitFor({ state: 'visible' });
    await page.getByTestId('pdf-next').click();
    await waitForImageFitted();
    await page.getByTestId('pdf-next').click();
    await waitForImageFitted();
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(100);
    await calibrateXYStandard();

    // Save must SUCCEED. Before the fix this aborted with "Can't save 'Figure 2' -
    // Calibrate the axes", losing both figures.
    const savePath = tempFilePath('zip');
    await stubSaveDialog(savePath);
    await page.getByTestId('save-project').click();
    await page.waitForTimeout(400);
    expect(await page.getByTestId('project-error').count()).toBe(0); // no error surfaced
    expect(fs.existsSync(savePath)).toBe(true);
    expect([...fs.readFileSync(savePath).subarray(0, 4)]).toEqual([0x50, 0x4b, 0x03, 0x04]);

    fs.unlinkSync(pdfPath);
    fs.unlinkSync(savePath);
  });
});

describe('Workspace: Segment Fill auto-trace (checkpoint 26)', () => {
  it('the tool-rail button (Data extraction, since v2.7) is disabled until calibrated', async () => {
    await resetWorkspace('xy');
    expect(await page.getByTestId('mode-data-extraction').isDisabled()).toBe(true);
    await calibrateXYStandard();
    expect(await page.getByTestId('mode-data-extraction').isDisabled()).toBe(false);
    expect(await page.getByTestId('extract-tool-segment-fill').isDisabled()).toBe(false);
  });

  it('the automatic tools are greyed for Box Plot / categorical Line, unlike Place Point', async () => {
    // ⚑ REVERSED TWICE. First reversed 2026-07-25 to pin the defect: every
    // auto-extract mechanism was a curve tool, and on a filled bar
    // pointsFromColumnRuns recorded the bar's MIDPOINT, so a bar of true value
    // 10 came out as 5 -- the gate became the whole bar family, not just the
    // point-group types. Reversed again for Bar specifically (v2.0 Phase 7,
    // see the "offers auto-extract on a Bar chart" test above): a bar blob's
    // own bounding box IS its two ends, so Bar now has a CORRECT mechanism
    // and belongs back among the enabled types. Box Plot's datasets carry
    // point groups from the start (checkpoint 107), so Segment Fill/Guide
    // points, curve tools with no group slot to file into, stay disabled for
    // that reason; categorical Line stays disabled too (an ordinal click has
    // nothing a colour trace could read as its own record).
    await resetWorkspace('boxplot');
    await markDataArea(300, 100, 500, 400); // the card asks for the data area first (v2.7)
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    // ⚑ …and the CATEGORY axis, on the first and last of its four tick marks (v2.7: there is no common origin on a
    // bar chart, Cat 1 is a category's tick mark).
    await clickCategoryTicks([300, 400], [500, 400], 4);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    // ⚑ Since v2.7 the tools sit in the Data extraction card, greyed in place where they do not apply (David,
    // 2026-10-31).
    await page.getByTestId('mode-data-extraction').click();
    expect(await page.getByTestId('extract-tool-place-point').isDisabled()).toBe(false); // still allowed
    for (const t of ['segment-fill', 'color-trace', 'interpolate']) {
      expect(await page.getByTestId(`extract-tool-${t}`).isDisabled(), t).toBe(true); // no group slot for a curve trace
    }
  });

  // Local canvas (143,236) lands on the sample chart's real plotted curve
  // (samples/xy-stress-strain.png), not a gridline or axis border -- both
  // of those flood-fill across the whole plot width/height instead
  // (confirmed by hand while developing this test). The *exact* resulting
  // point count isn't asserted, deliberately: it depends on the container's
  // exact pixel width at click time (fitToContainer's scale/offset), which
  // varies slightly with window-chrome/devtools-attach timing between a
  // standalone script and the full vitest run -- confirmed by hand (121 in
  // isolation, 284 as part of the full suite, same seed coordinate and
  // fixture image both times). What's actually being verified -- a real
  // click on a real curve finds *some* bounded trace, not zero and not a
  // runaway fill -- doesn't need an exact number to be a meaningful check.
  // ⚑⚑ A READER SEES THE FIGURE THROUGH ITS MASKS (v2.7). A mask no longer paints the picture (David, 2026-11-01),
  // so each reader must ask for the figure with the masked areas blanked. Here Colour trace asks; the eyedropper
  // does not, because a series' colour is often picked from a legend swatch and the legend is masked.
  it('Colour trace finds nothing under a masked area, though the eyedropper still picks the ink there', async () => {
    await resetWorkspace('xy');
    // Calibrated corner to corner of the image, so the area Colour trace searches is the whole figure
    const bl = await imagePoint(2, 698);
    const br = await imagePoint(898, 698);
    const tl = await imagePoint(2, 2);
    // the data area over the whole image too, so Colour trace searches all of it (v2.7: it starts from the data area)
    await markDataArea(tl.lx, tl.ly, br.lx, br.ly);
    await clickAt(bl.lx, bl.ly);
    await confirmValue('0');
    await clickAt(br.lx, br.ly);
    await confirmValue('10');
    await confirmValue('0');
    await clickAt(tl.lx, tl.ly);
    await confirmValue('10');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calib-status')).toMatch(/^Calibrated/);
    await selectAutoExtract('colour');
    // a pixel of the blue curve, found on the canvas itself so the aim does not depend on the fit
    const curve = await page.getByTestId('base-canvas').evaluate((el) => {
      const c = el as HTMLCanvasElement;
      const d = c.getContext('2d')!.getImageData(0, 0, c.width, c.height).data;
      for (let y = Math.round(c.height * 0.3); y < c.height; y += 1) {
        for (let x = Math.round(c.width * 0.45); x < c.width; x += 1) {
          const i = (y * c.width + x) * 4;
          if (d[i + 2]! > 90 && d[i]! < 60 && d[i + 1]! < 110) return { x, y };
        }
      }
      return null;
    });
    expect(curve, 'the blue curve is on the canvas').not.toBeNull();
    const cbox = (await page.getByTestId('base-canvas').boundingBox())!;
    const canvasBoxNow = (await page.locator('canvas').first().boundingBox())!;
    const at = { lx: cbox.x - canvasBoxNow.x + curve!.x, ly: cbox.y - canvasBoxNow.y + curve!.y };
    await page.getByTestId('color-trace-eyedropper').click();
    await clickAt(at.lx, at.ly);
    const ink = await page.getByTestId('color-trace-color').inputValue();
    expect(ink).not.toMatch(/^#f{6}$/i);
    // without a mask the trace finds the curve, so what follows is the mask's doing (on XY Colour trace reads
    // markers, v2.7: an unbroken curve is one)
    await page.getByTestId('color-trace-run').click();
    await expect.poll(() => page.getByTestId('points-table').locator('tbody tr').count()).toBeGreaterThan(0);
    await page.keyboard.press('Control+z');
    await expect.poll(() => page.getByTestId('points-table').locator('tbody tr').count()).toBe(0);

    // mask the whole figure, 900 x 700 image pixels, corner to corner
    const a = await imagePoint(0, 0);
    const b = await imagePoint(900, 700);
    await page.getByTestId('mode-legend').click();
    await page.getByTestId('legend-mask').click();
    await dragMarker(a.lx + 1, a.ly + 1, b.lx - 1, b.ly - 1);
    await expect.poll(() => textOf('masked-areas')).toBe('1');

    await selectAutoExtract('colour');
    await page.getByTestId('color-trace-eyedropper').click();
    await clickAt(at.lx, at.ly);
    expect(await page.getByTestId('color-trace-color').inputValue(), 'the eyedropper reads the picture itself').toBe(ink);
    await page.getByTestId('color-trace-run').click();
    await expect.poll(() => textOf('color-trace-info')).toMatch(/No pixels matched that colour/);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(0);
  });

  it('traces a real curve from a single seed click without erroring, adding a plausible number of points', async () => {
    await resetWorkspace('xy');
    // the data area round the figure's own plot frame (xy-stress-strain.truth.json), as the card asks: Fill a region
    // reads only inside it since v2.7, and the seed below is on the curve inside the frame
    await markDataAreaImage(68, 39, 885, 637);
    await calibrateXYStandard();

    await selectAutoExtract('flood');
    await page.waitForTimeout(100);
    expect(await textOf('segment-fill-controls')).toMatch(/threshold/i);

    await clickAt(450, 250);
    await page.waitForTimeout(200);

    expect(await page.getByTestId('segment-fill-error').count()).toBe(0);
    const rowCount = await page.getByTestId('points-table').locator('tbody tr').count();
    expect(rowCount).toBeGreaterThan(5);
    // Was `toBeLessThan(500)` and passed at 465. Checkpoint 78 took it to 500,
    // the subsample cap, and that rise is the FIX rather than a regression:
    // this seed's fill has ~2 runs in most columns, and the old one-point-per-
    // column median silently dropped one of them. Measured old=465, new=500
    // (~930 raw) -- i.e. the old trace was reporting about half of what it
    // traced, and this assertion was quietly encoding that loss.
    //
    // ⚑ Worth its own look, logged not chased: ~2 runs per column means this
    // seed traces a CLOSED, frame-like shape -- so a test named "traces a real
    // curve" appears never to have traced the curve. Re-seeding it onto the
    // blue stress-strain curve is a separate piece of work (the seed is in
    // canvas coordinates, so it needs the fit-scale mapping).
    expect(rowCount).toBeLessThanOrEqual(500); // the cap, now legitimately reachable

    // A dense trace renders as a connecting line, not a furry band of dots
    // (checkpoint 131): its points are pixel-adjacent, so polylineRuns yields
    // at least one run. (A sparse/scatter series would give 0 -- asserted in the
    // NN-sort test, where 3 far-apart points stay dots.)
    expect(Number(await textOf('series-line-runs'))).toBeGreaterThan(0);

    const rows = page.getByTestId('points-table').locator('tbody tr');
    const firstPixel = await rows.first().textContent();
    const lastPixel = await rows.last().textContent();
    expect(firstPixel).not.toBe(lastPixel); // traced a real span, not a degenerate single point
  });

  // Not asserting a strict monotonic relationship between threshold and trace
  // size: on a real anti-aliased image a tighter threshold still isn't
  // guaranteed to yield fewer exported points, because the fill's boundary
  // shape (not just its area) decides how many columns and runs it touches.
  //
  // ⚑ This comment used to give a DIFFERENT reason, and that reason was a bug
  // we had already found and normalized. It read: "floodFill's `visited`
  // bitmask... includes rejected boundary pixels alongside accepted ones...
  // confirmed by hand while developing this test, not a bug introduced by this
  // checkpoint." That diagnosis was exactly right, and it was a REAL DEFECT -
  // the exported mask was the fill dilated by 1px, so a 1px line exported three
  // columns of points. It was seen, correctly explained, written down, and then
  // used to justify weakening this assertion, instead of being logged as a bug.
  // Fixed in checkpoint 78 (`seen` and `mask` are now two arrays).
  //
  // "A code comment is not a backlog" - CLAUDE.md's own root-cause lesson,
  // caught here in the act. The conclusion below still stands; the mechanism it
  // used to blame is gone.
  //
  // What this test actually checks, and what is reliably true: the threshold
  // input is live -- editing it changes which value the next click's trace
  // uses, and an extreme, very strict value still traces successfully rather
  // than erroring or crashing.
  it('the threshold input is live: an edited value is used by the next trace', async () => {
    await resetWorkspace('xy');
    // the data area round the figure's own plot frame (xy-stress-strain.truth.json), as the card asks: Fill a region
    // reads only inside it since v2.7, and the seed below is on the curve inside the frame
    await markDataAreaImage(68, 39, 885, 637);
    await calibrateXYStandard();
    await selectAutoExtract('flood');
    await page.waitForTimeout(100);

    await page.locator('[data-testid="segment-fill-threshold"]').fill('2');
    expect(await page.locator('[data-testid="segment-fill-threshold"]').inputValue()).toBe('2');

    await clickAt(450, 250);
    await page.waitForTimeout(200);

    expect(await page.getByTestId('segment-fill-error').count()).toBe(0);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBeGreaterThan(0);
  });
});

describe('Workspace: Interpolation-assist (checkpoint 120)', () => {
  it('is disabled until calibrated, then enabled', async () => {
    await resetWorkspace('xy');
    expect(await page.getByTestId('mode-data-extraction').isDisabled()).toBe(true);
    await calibrateXYStandard();
    expect(await page.getByTestId('extract-tool-interpolate').isDisabled()).toBe(false);
  });

  it('fills a derived curve from a few guide points (more points than were clicked)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();

    await selectAutoExtract('guide');
    expect(await page.getByTestId('extract-tool-interpolate').getAttribute('aria-pressed')).toBe('true');

    // Three well-separated guide points along a curve (canvas-local coords).
    await clickAt(420, 450);
    await clickAt(250, 160);
    await clickAt(620, 130);
    await page.waitForTimeout(150);

    // 3 anchors + the spline fill between them => strictly more table rows than
    // the 3 points actually clicked.
    const rowCount = await page.getByTestId('points-table').locator('tbody tr').count();
    expect(rowCount).toBeGreaterThan(3);
  });

  it('marks derived rows in the table and refuses to edit them (v1.3)', async () => {
    // A spline sample is regenerated from the anchors on every rebuild, so an
    // edit typed into its row "stuck" and was then silently wiped (v0.6 audit).
    // It now reads as derived and declines the edit; the ANCHOR rows stay
    // editable, because moving an anchor is exactly how you change the curve.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await selectAutoExtract('guide');
    await clickAt(420, 450);
    await clickAt(620, 130);
    await page.waitForTimeout(150);

    // Curve order: row 0 is an anchor (curve start), row 1 is derived fill.
    expect(await page.getByTestId('derived-cell-0-1-0').count()).toBe(1);
    expect(await page.getByTestId('derived-cell-0-0-0').count()).toBe(0);

    // What italic MEANS is on screen, not only in a tooltip.
    expect(await page.getByTestId('derived-legend').isVisible()).toBe(true);

    // ⚑ ...and reachable WITHOUT scrolling. isVisible() alone does not prove this:
    // an element scrolled out of an overflow container still reports visible, which
    // is why the first version of this test passed while the legend sat below ~180
    // rows inside the scrolling table (caught on a screenshot, not here). Pin the
    // structure: the legend must not live inside the table's scroll container.
    const insideScroller = await page.evaluate(() => {
      const legend = document.querySelector('[data-testid="derived-legend"]');
      const table = document.querySelector('[data-testid="points-table"]');
      const scroller = table?.parentElement;
      return !!(legend && scroller && scroller.contains(legend));
    });
    expect(insideScroller).toBe(false);
    // A real guide-points trace is long -- prove this table IS the scrolling case,
    // so the assertion above is testing what it claims to test.
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBeGreaterThan(30);
    const box = await page.getByTestId('derived-legend').boundingBox();
    const viewportHeight = await page.evaluate(() => window.innerHeight);
    expect(box!.y + box!.height).toBeLessThanOrEqual(viewportHeight);

    // The derived cell offers no click-to-edit affordance at all...
    expect(await page.getByTestId('data-value-x-1').count()).toBe(0);
    // ...while the anchor row still opens its inline editor on click.
    await page.getByTestId('data-value-x-0').dblclick();
    expect(await page.getByTestId('data-edit-x-0').count()).toBe(1);
    await page.keyboard.press('Escape');
  });

  it('a derived row cannot be SELECTED, so the arrow keys can never move it', async () => {
    // ⚑ The third door, found by the v1.3 release-gate audit. The read-only cells
    // only closed typing: clicking anywhere else on an italic row still set it as
    // the active point, and Place-Point's arrow-nudge then MOVED the derived
    // sample -- exported as `role=interpolated` at a hand-chosen position and
    // silently discarded by the next rebuild. Exactly the defect the read-only
    // rows were added to close. The guard is now in updateDataPointPixel (where
    // drag, nudge and value-edit converge) AND the row refuses selection.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await selectAutoExtract('guide');
    await clickAt(420, 450);
    await clickAt(620, 130);
    await page.waitForTimeout(150);

    const derivedRow = page.getByTestId('point-row-1'); // row 1 is derived fill
    const before = await rowValues(1);
    await derivedRow.click();
    // Not selected...
    expect(await derivedRow.getAttribute('aria-selected')).toBe('false');
    // ...and no OTHER row silently inherited the keyboard either. ⚑ This half is
    // why the assertion below is not enough on its own: the first version of this
    // fix merely ignored the click, which left the previous selection active, so
    // the nudge moved an ANCHOR -- and because moving an anchor rebuilds the fill,
    // the derived row shifted by 0.0002 anyway. The click must CLEAR.
    expect(await page.locator('[data-testid^="point-row-"][aria-selected="true"]').count()).toBe(0);
    // ...and nudging does nothing to it.
    await pickTool('place-point');
    for (let i = 0; i < 5; i++) await page.keyboard.press('ArrowUp');
    await page.waitForTimeout(150);
    const after = await rowValues(1);
    expect(after[0]).toBeCloseTo(before[0]!, 4);
    expect(after[1]).toBeCloseTo(before[1]!, 4);

    // The ANCHOR row above it still selects -- the guard is scoped to derived.
    await page.getByTestId('point-row-0').click();
    expect(await page.getByTestId('point-row-0').getAttribute('aria-selected')).toBe('true');
  });

  it('does not offer "Edit value…" on a derived point (the second door, v1.3)', async () => {
    // The table cell is not the only entrance: right-click carries its own edit
    // action, which left live would open an editor that no longer renders.
    // ⚑ HONEST LABEL: this PINS behaviour, it does not prove a fix -- it passes
    // against the unguarded build too, because a derived marker is already inert
    // (non-draggable => `listening={false}`) so it never opens a point menu at
    // all. The Workspace guard beside it is belt-and-braces for the day someone
    // makes those markers listening; this test is the net that would catch it.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await selectAutoExtract('guide');
    // Two anchors on a horizontal line, so the derived fill lies BETWEEN them at a
    // pixel we can right-click precisely (the spline through collinear anchors
    // stays on the line -- see algorithms/interpolate.ts, it cannot cusp).
    await clickAt(300, 300);
    await clickAt(600, 300);
    await page.waitForTimeout(150);
    await refreshCanvasBox();

    // Midpoint = derived fill. A derived marker is deliberately kept OUT of the
    // canvas hit graph (ImageCanvas: `listening={point.draggable}`), so the
    // right-click falls through to the empty-canvas menu -- there is no per-point
    // menu on it at all, and therefore no Edit value to mis-fire.
    await page.mouse.click(canvasBox.x + 450, canvasBox.y + 300, { button: 'right' });
    await page.getByTestId('ctx-fit-view').waitFor({ state: 'visible' });
    expect(await page.getByTestId('ctx-edit-value').count()).toBe(0);
    // Close it by clicking the backdrop, NOT Escape: the menu is deliberately
    // focus-passive (disableAutoFocus/disableEnforceFocus, so "Edit value…" can
    // hand focus to the sidebar input), so a keypress never reaches it -- and a
    // left-open menu's backdrop would swallow the next right-click.
    await page.mouse.click(canvasBox.x + 700, canvasBox.y + 500);
    await page.getByTestId('ctx-fit-view').waitFor({ state: 'detached' });
    // MUI unmounts the menu through a close TRANSITION; its backdrop is still up
    // for a few frames after the node detaches and would swallow the next
    // right-click, so let it finish before opening the second menu.
    await page.waitForTimeout(400);

    // The anchor at the curve's start is a real, grabbable point: its own menu,
    // with Edit value offered -- moving an anchor IS how you change the curve.
    await page.mouse.click(canvasBox.x + 300, canvasBox.y + 300, { button: 'right' });
    await page.getByTestId('ctx-delete-point').waitFor({ state: 'visible' });
    expect(await page.getByTestId('ctx-edit-value').count()).toBe(1);
    await page.mouse.click(canvasBox.x + 700, canvasBox.y + 500);
    await page.getByTestId('ctx-delete-point').waitFor({ state: 'detached' });
  });

  it('exports the anchor/interpolated role alongside the data (v1.3)', async () => {
    // The tenet-9 claim in file form: a reader who never saw the app can tell
    // which of these numbers a human put on the figure and which the spline
    // invented. Read back through the OS clipboard, like the v1.1 #4 test.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await selectAutoExtract('guide');
    await clickAt(420, 450);
    await clickAt(620, 130);
    await page.waitForTimeout(150);

    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-copy-csv').click();
    await page.waitForTimeout(200);
    const copied = await app.evaluate(({ clipboard }) => clipboard.readText());
    const lines = copied.split('\n');
    expect(lines[0]).toBe('x_px,y_px,X,Y,role');
    expect(lines[1]!.endsWith(',anchor')).toBe(true);
    expect(lines.filter((l) => l.endsWith(',interpolated')).length).toBeGreaterThan(0);
    // The curve ends on the other anchor -- exactly two, matching the two clicks.
    expect(lines.filter((l) => l.endsWith(',anchor')).length).toBe(2);
  });

  it('shortcut 4 opens the Data extraction card once calibrated, with nothing picked (v2.7)', async () => {
    // Interpolate has no hotkey of its own -- it is a tool inside the Data extraction card (4), which opens with
    // nothing picked (David, 2026-11-01: "Let the user pick, even if it is only one").
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.keyboard.press('0'); // leave the card the helper opened
    await page.keyboard.press('4');
    expect(await page.getByTestId('mode-data-extraction').getAttribute('aria-pressed')).toBe('true');
    expect(await page.getByTestId('extract-tool-interpolate').getAttribute('aria-pressed')).toBe('false');
  });

  it('the Eraser tool removes a clicked data point (2026-07-22)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard(); // ends on Place points
    await clickAt(250, 175);
    expect(await page.locator('[data-testid^="point-row-"]').count()).toBe(1);

    // Activate the Eraser, then click the point's marker to remove it. A bare
    // canvas click in eraser mode adds nothing; only a marker click deletes.
    await page.getByTestId('mode-eraser').click();
    expect(await page.getByTestId('mode-eraser').getAttribute('aria-pressed')).toBe('true');
    await clickAt(250, 175);
    await page.waitForTimeout(100);
    expect(await page.locator('[data-testid^="point-row-"]').count()).toBe(0);
  });

  it('walks anchors with Q/W and deletes the selected anchor, refitting the curve', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await selectAutoExtract('guide');
    await clickAt(420, 450);
    await clickAt(620, 130);
    await page.waitForTimeout(150);
    const withFill = await page.getByTestId('points-table').locator('tbody tr').count();
    expect(withFill).toBeGreaterThan(3); // 2 anchors + spline fill; newest anchor (2) active

    // The active row is aria-selected in the data panel -- an on-screen proof of
    // which anchor is selected. The series is stored in CURVE order now, so anchor 1
    // is at row 0 (curve start) and anchor 2 is at the LAST row (curve end), with the
    // derived fill between them. The newest anchor (2) is selected on placement, so
    // the last row is active. Q steps back to anchor 1 (row 0), W forward to anchor 2
    // (last row) -- the walk skips the derived fill in between.
    const lastRow = withFill - 1;
    expect(await page.getByTestId(`point-row-${lastRow}`).getAttribute('aria-selected')).toBe('true');
    await page.keyboard.press('q');
    await page.waitForTimeout(50);
    expect(await page.getByTestId('point-row-0').getAttribute('aria-selected')).toBe('true');
    await page.keyboard.press('w');
    await page.waitForTimeout(50);
    expect(await page.getByTestId(`point-row-${lastRow}`).getAttribute('aria-selected')).toBe('true');

    // Step back to anchor 1 and delete it: a single guide point can't form a
    // curve, so the derived fill clears and exactly one row remains.
    await page.keyboard.press('q');
    await page.keyboard.press('Delete');
    await page.waitForTimeout(150);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(1);
  });

  it('a guide click UNDER the auto-extract card still places a point (card is click-through)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await selectAutoExtract('guide');
    // Click inside the card's own footprint, low enough to be over its (text-only)
    // hint rather than the selector row. Before the fix the card swallowed this;
    // now the container is pointer-events:none so the click reaches the canvas.
    const card = await page.getByTestId('data-extraction-card').boundingBox();
    if (!card) throw new Error('auto-extract card has no bounding box');
    await refreshCanvasBox();
    const lx = card.x - canvasBox.x + card.width / 2;
    const ly = card.y - canvasBox.y + card.height - 10;
    await clickAt(lx, ly);
    await page.waitForTimeout(100);
    expect(await page.locator('[data-testid^="point-row-"]').count()).toBeGreaterThan(0);
  });
});

describe('Workspace: Curve Fit & Geometry panels (checkpoint 27)', () => {
  // Same LINE_PIXELS fixture as engine/__tests__/curveFitPanel.test.ts:
  // x_data = (px-100)/30, y_data = (250-py)/15 under calibrateXYStandard's
  // calibration, chosen to land exactly on data-space y = 1 + 2x at
  // x = 0, 1, 2, 3 -- an exact fit (R² = 1), not an approximation, so
  // results can be asserted as exact strings. Safe from the shared-handle
  // click-eating trap (none of these pixels are a placed calibration
  // handle's own pixel -- closest is (100,235), 15px from the X1/Y1
  // handle at (100,250), well outside a marker's small hit radius).
  async function addLinePoints() {
    for (const [lx, ly] of [
      [100, 235],
      [130, 205],
      [160, 175],
      [190, 145],
    ] as const) {
      await clickAt(lx, ly);
    }
  }

  it('the Curve Fit and Geometry panels only appear for XY axes', async () => {
    await resetWorkspace('bar');
    await markDataArea(300, 100, 500, 400); // the card asks for the data area first (v2.7)
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    // ⚑ …and the CATEGORY axis, on the first and last of its four tick marks (v2.7: there is no common origin on a
    // bar chart, Cat 1 is a category's tick mark).
    await clickCategoryTicks([300, 400], [500, 400], 4);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    // The floating-panel triggers (checkpoint 40) are XY-only: absent for Bar.
    expect(await page.getByTestId('curve-fit-trigger').count()).toBe(0);
    expect(await page.getByTestId('geometry-trigger').count()).toBe(0);

    await resetWorkspace('xy');
    await calibrateXYStandard();
    expect(await page.getByTestId('curve-fit-trigger').count()).toBe(1);
    expect(await page.getByTestId('geometry-trigger').count()).toBe(1);
  });

  it('fits an exact line, shows the result, and Clear Fit removes it', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await addLinePoints();

    await page.getByTestId('curve-fit-trigger').click();
    await page.getByTestId('curve-fit-run').click();
    await page.waitForTimeout(150);

    const results = await textOf('curve-fit-output');
    expect(results).toContain('y = 1.0000 + 2.0000·x');
    expect(results).toMatch(/R² = 1\.00000|R² = 0\.99999/); // exact fit, allow for float noise
    expect(results).toContain('n = 4');
    expect(await page.getByTestId('curve-fit-error').count()).toBe(0);

    await page.getByTestId('curve-fit-clear').click();
    await page.waitForTimeout(100);
    expect(await page.getByTestId('curve-fit-output').count()).toBe(0);
  });

  it('fits again when the points change: no card and no file tells of a series that is gone', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await addLinePoints();
    await page.getByTestId('curve-fit-trigger').click();
    await page.getByTestId('curve-fit-run').click();
    await expect.poll(() => textOf('curve-fit-output')).toContain('n = 4');
    await page.keyboard.press('Escape'); // the panel, not the fit
    await pickTool('place-point');
    await clickAt(220, 115);
    await expect.poll(() => textOf('curve-fit-output'), { timeout: 5000 }).toContain('n = 5');
  });

  it('offers nonlinear models, and Degree only where degree means something (v1.5)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await addLinePoints();
    await page.getByTestId('curve-fit-trigger').click();

    // Polynomial is the default and keeps its Degree control.
    expect(await page.getByTestId('curve-fit-model').inputValue()).toBe('polynomial');
    expect(await page.getByTestId('curve-fit-degree').count()).toBe(1);

    // Each model names its own form in the option, so the choice is readable
    // without prior knowledge -- not a bare word to recognise.
    const options = await page.getByTestId('curve-fit-model').locator('option').allTextContents();
    expect(options.join(' ')).toMatch(/Exponential.*y = a·e\^\(b·x\)/);
    expect(options.join(' ')).toMatch(/Gaussian|Logistic/);

    // Choosing a shape retires Degree, which belongs to the polynomial alone.
    await page.getByTestId('curve-fit-model').selectOption('exponential');
    await page.waitForTimeout(100);
    expect(await page.getByTestId('curve-fit-degree').count()).toBe(0);
    // The select is width-capped so the card cannot cover the figure, so the
    // chosen form must still be spelled out on the card itself.
    expect(await textOf('curve-fit-model-form')).toContain('y = a·e^(b·x)');

    await page.getByTestId('curve-fit-run').click();
    await page.waitForTimeout(200);
    const results = await textOf('curve-fit-output');
    // The straight line y = 2x+1 is not an exponential, so this is a real fit
    // with real residuals -- what matters is that it ran and reported itself.
    expect(results).toMatch(/y = .*e\^/);
    expect(results).toContain('n = 4');
    expect(await page.getByTestId('curve-fit-error').count()).toBe(0);
  });

  it('refuses a model the data cannot support, naming what it needs (v1.5)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await addLinePoints(); // x runs from 0, so ln(x) cannot be taken
    await page.getByTestId('curve-fit-trigger').click();
    await page.getByTestId('curve-fit-model').selectOption('logarithmic');
    await page.getByTestId('curve-fit-run').click();
    await page.waitForTimeout(200);
    // A refusal that names the requirement, not a generic failure.
    const err = await textOf('curve-fit-error');
    expect(err).toMatch(/greater than zero/i);
    expect(await page.getByTestId('curve-fit-output').count()).toBe(0);
  });

  // The save-dialog helpers live in the project/CSV describe block above, out of
  // scope here -- this file's convention is a local pair per block.
  function fitTempFilePath(extension: string): string {
    return path.join(os.tmpdir(), `plottracer-e2e-${Date.now()}-${Math.random().toString(36).slice(2)}.${extension}`);
  }

  async function stubFitSaveDialog(targetPath: string) {
    await app.evaluate(({ dialog }, p) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: p });
    }, targetPath);
  }

  // ⚑ v1.5 release-gate blocker: the screen refused to call an unsettled fit an
  // answer, but the EXPORT carried equation, coefficients, R², RMS and 101
  // sampled curve points with nothing saying the solver never settled -- so a
  // settled fit and an abandoned one were byte-identical to whoever received the
  // file. Only an e2e can catch this: the omission was in Workspace's fitFor,
  // which no unit test of the export builders can reach.
  // ⚑ R² = 1 - SSres/SStot. On a FLAT series SStot is exactly zero -- every point
  // is the mean -- so R² divides by zero and has no value. The code returned 1,
  // which read on screen as a PERFECT fit for a model that explained nothing, and
  // sat beside the red "did not settle". Only an e2e can prove what the card shows.
  it('shows no R² for a flat series, and says why (v1.5.1)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    // Four points at the SAME height: y is constant, so there is no variation.
    for (const px of [100, 130, 160, 190]) await clickAt(px, 175);

    await page.getByTestId('curve-fit-trigger').click();
    await page.getByTestId('curve-fit-run').click();
    await page.waitForTimeout(250);

    const results = await textOf('curve-fit-output');
    // The fabricated perfect score is gone...
    expect(results).not.toContain('R² = 1.00000');
    expect(results).toMatch(/R² = -/);
    // ...and the card says why, rather than leaving a dash to be puzzled over.
    expect(await textOf('curve-fit-no-r2')).toMatch(/every value in this series is the same/);
    // RMS is still reported: it needs no reference variance.
    expect(results).toMatch(/RMS = /);
  });

  it('an unsettled fit says so in the exported file, not just on screen (v1.5)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    // A V -- (0,9) (1,1) (2,1) (3,9). No Gaussian fits it, so LM runs out of
    // iterations: converged=false with R² ≈ 0, unarguably not a result.
    for (const [px, py] of [
      [100, 115],
      [130, 235],
      [160, 235],
      [190, 115],
    ] as const) {
      await clickAt(px, py);
    }

    await page.getByTestId('curve-fit-trigger').click();
    await page.getByTestId('curve-fit-model').selectOption('gaussian');
    await page.getByTestId('curve-fit-run').click();
    await page.waitForTimeout(250);
    // The screen half already worked -- assert it so a regression here is
    // distinguishable from a regression in the export half below.
    expect(await page.getByTestId('curve-fit-not-converged').count()).toBe(1);

    // Dismiss the fly-out before exporting: its Popover backdrop covers the top
    // bar, so an Export click would land on the backdrop and merely close it.
    await clickAt(700, 400);
    await page.waitForTimeout(100);

    const csvPath = fitTempFilePath('csv');
    await stubFitSaveDialog(csvPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-csv').click();
    await expect
      .poll(() => (fs.existsSync(csvPath) ? fs.readFileSync(csvPath, 'utf8') : ''))
      .toContain('Curve fit');
    const csv = fs.readFileSync(csvPath, 'utf8');

    // The summary row a reader takes the numbers from carries the verdict...
    const summary = csv.split('\n')[csv.split('\n').findIndex((l) => l.startsWith('series,')) + 1]!;
    expect(summary).toMatch(/,no$/);
    // ...and so does the sampled-curve block, which can be lifted out alone.
    expect(csv).toContain('Fitted curve - Series 1 (did not settle)');

    fs.unlinkSync(csvPath);
  });

  it('clicking the fitted curve on canvas re-opens Curve Fit to edit it (v1.1)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await addLinePoints(); // a straight line through (100,235)..(190,145)

    await page.getByTestId('curve-fit-trigger').click();
    await page.getByTestId('curve-fit-run').click();
    await page.waitForTimeout(150);
    // Opening the fly-out drops us into Pan (autoclose). Close it by clicking its
    // MUI Popover backdrop -- a canvas click lands on the backdrop, dismissing the
    // fly-out (and is consumed by it, so nothing reaches the canvas).
    await clickAt(700, 400);
    await page.waitForTimeout(100);
    expect(await page.getByTestId('curve-fit-panel').count()).toBe(0);

    // Click ON the fitted line (midway between two points, not on a marker) ->
    // it re-opens Curve Fit. Markers are inert in Pan, so the click reaches it.
    await clickAt(145, 190);
    await page.waitForTimeout(100);
    expect(await page.getByTestId('curve-fit-panel').isVisible()).toBe(true);
  });

  it('restricting to an x-range excludes points outside it', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await addLinePoints();

    await page.getByTestId('curve-fit-trigger').click();
    await page.getByTestId('curve-fit-restrict').click();
    await page.locator('[data-testid="curve-fit-xmin"]').fill('0');
    await page.locator('[data-testid="curve-fit-xmax"]').fill('1.5');
    await page.getByTestId('curve-fit-run').click();
    await page.waitForTimeout(150);

    expect(await textOf('curve-fit-output')).toContain('n = 2');
  });

  it('computing Geometry reports arc length/area, and the closed toggle changes the area label', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    // Deliberately not (100,250) -- that's the shared X1/Y1 calibration
    // handle's own pixel, which would swallow the click (see this file's
    // other describe blocks' notes on this exact trap). (1,0) to (4,4) is
    // the same 3-4-5 triangle shifted, giving the same exact arc
    // length/area as (0,0)-(3,4) without colliding with any handle.
    await clickAt(130, 250); // data (1, 0)
    await clickAt(220, 190); // data (4, 4)

    await page.getByTestId('geometry-trigger').click();
    await page.getByTestId('geometry-run').click();
    await page.waitForTimeout(150);

    let summary = await textOf('geometry-summary');
    expect(summary).toContain('Arc length = 5.00000');
    expect(summary).toContain('Area under curve = 6.00000');

    await page.getByTestId('geometry-closed').click();
    await page.getByTestId('geometry-run').click();
    await page.waitForTimeout(150);
    summary = await textOf('geometry-summary');
    expect(summary).toContain('Enclosed area');
  });

  // v1.1 fast-follow: the Closed-curve toggle is per-series. Switching to (or
  // adding) a series that has no geometry must read false, not leak the previous
  // series' committed value.
  it('the Closed-curve toggle does not leak across a series switch', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(130, 250); // (1, 0)
    await clickAt(220, 190); // (4, 4) -- Series 1 has 2 points

    await page.getByTestId('geometry-trigger').click();
    await page.getByTestId('geometry-closed').click(); // closed = true
    await page.getByTestId('geometry-run').click(); // commit geometry on Series 1
    await page.waitForTimeout(120);
    expect(await page.getByTestId('geometry-closed').isChecked()).toBe(true);
    await clickAt(600, 400); // dismiss the fly-out

    // A brand-new series has no geometry -> the toggle must be back to false.
    await addSeries();
    await page.waitForTimeout(120);
    await page.getByTestId('geometry-trigger').click();
    expect(await page.getByTestId('geometry-closed').isChecked()).toBe(false);

    // Switching back to Series 1 reloads its committed 'closed' value.
    await clickAt(600, 400);
    await page.getByTestId('series-select').selectOption('0');
    await page.waitForTimeout(120);
    await page.getByTestId('geometry-trigger').click();
    expect(await page.getByTestId('geometry-closed').isChecked()).toBe(true);
  });

  it('reports a clear stale/broken state instead of computing Geometry for fewer than 2 points', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(100, 250); // just one point

    await page.getByTestId('geometry-trigger').click();
    await page.getByTestId('geometry-run').click();
    await page.waitForTimeout(150);

    // The result now lives in the output panel; with <2 points it shows the
    // stale/broken note there AND a callout in the bottom tips bar (v1.1).
    expect(await textOf('geometry-stale')).toMatch(/at least 2 points/);
    expect(await page.getByTestId('geometry-stale-callout').isVisible()).toBe(true);
    expect(await page.getByTestId('geometry-summary').count()).toBe(0);
  });

  it('geometry recomputes live as the series is edited (v1.1)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(130, 250); // data (1, 0)
    await clickAt(220, 190); // data (4, 4) -> arc length 5

    await page.getByTestId('geometry-trigger').click();
    await page.getByTestId('geometry-run').click(); // turn geometry ON
    await page.waitForTimeout(120);
    expect(await textOf('geometry-summary')).toContain('Arc length = 5.00000');
    // Dismiss the fly-out (backdrop click) so the canvas is clickable again.
    await clickAt(600, 400);
    await page.waitForTimeout(80);

    // Add a third point -> geometry RE-DERIVES live (arc length grows), no re-run
    // and no re-open of the fold-out.
    await pickTool('place-point');
    await clickAt(310, 130); // data (7, 8)
    await page.waitForTimeout(80);
    expect(await textOf('geometry-summary')).not.toContain('Arc length = 5.00000');
    expect(await textOf('geometry-summary')).toContain('Arc length =');
  });

  it('a saved and reopened project round-trips the curve fit result', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await addLinePoints();
    await page.getByTestId('curve-fit-trigger').click();
    await page.getByTestId('curve-fit-run').click();
    await page.waitForTimeout(150);
    expect(await textOf('curve-fit-output')).toContain('n = 4');
    // Close the Popover before clicking a top-bar button -- while it's open,
    // MUI's Popover backdrop covers the top bar, so a Save Project click would
    // hit the backdrop (closing the panel) instead of the button.
    await page.keyboard.press('Escape');
    await page.waitForTimeout(100);

    const savePath = path.join(os.tmpdir(), `plottracer-e2e-curvefit-${Date.now()}-${Math.random().toString(36).slice(2)}.json`);
    await app.evaluate(({ dialog }, p) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: p });
    }, savePath);
    await page.getByTestId('save-project').click();
    await page.waitForTimeout(300);

    await resetWorkspace('xy'); // fresh, uncalibrated state before reopening
    await app.evaluate(({ dialog }, p) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
    }, savePath);
    await page.getByTestId('open-project').click();
    await page.waitForTimeout(400);

    await page.getByTestId('curve-fit-trigger').click();
    const results = await textOf('curve-fit-output');
    expect(results).toContain('y = 1.0000 + 2.0000·x');
    expect(results).toContain('n = 4');
    // The degree/restrict controls sync to the loaded fit's own parameters.
    expect(await page.locator('[data-testid="curve-fit-degree"]').inputValue()).toBe('1');

    fs.unlinkSync(savePath);
  });
});

describe('Workspace: Grid Line Removal (checkpoint 28)', () => {
  it('CANNOT BE OPENED before an image, rather than opening and then refusing', async () => {
    // ⚑ This test used to assert the opposite - open the panel on an empty
    // canvas, press Remove, read 'No image loaded.' - which was the DEFECT
    // written down as the expectation. Every control beside it (Export, zoom,
    // undo) was gated on having an image; this one offered a colour picker, a
    // tolerance and a button whose only possible outcome was a refusal.
    //
    // Deliberately not calling resetWorkspace(): it opens an image as its first
    // step, and this needs the app's true initial state.
    expect(await page.getByTestId('grid-removal-trigger').isDisabled()).toBe(true);
    // …and the panel body is not merely hidden behind a click that does nothing.
    await page.getByTestId('grid-removal-trigger').click({ force: true });
    await page.waitForTimeout(150);
    expect(await page.getByTestId('grid-removal-run').count()).toBe(0);
  });

  it('is enabled the moment there IS an image', async () => {
    // The companion half: a gate that never opens is just a removal.
    await resetWorkspace('xy');
    expect(await page.getByTestId('grid-removal-trigger').isDisabled()).toBe(false);
  });

  it('is usable before calibrating -- the panel is not axes-type or calibration gated', async () => {
    await resetWorkspace('xy'); // resetWorkspace itself leaves the session uncalibrated
    // the walk's first step, the data area (v2.7): nothing calibrated yet
    expect(await textOf('tips-bar')).toMatch(/Mark the data area/);

    await page.getByTestId('grid-removal-trigger').click();
    await page.getByTestId('grid-removal-run').click();
    await page.waitForTimeout(200);
    expect(await page.getByTestId('grid-removal-error').count()).toBe(0);
  });

  it('preserves the current zoom/pan (keepZoom) and clears any prior error', async () => {
    await resetWorkspace('xy');
    await page.mouse.move(canvasBox.x + 400, canvasBox.y + 300);
    await page.mouse.wheel(0, -300); // zoom in
    await page.waitForTimeout(150);
    const viewBefore = await textOf('view-state');

    await page.getByTestId('grid-removal-trigger').click();
    await page.getByTestId('grid-removal-run').click();
    await page.waitForTimeout(300);

    expect(await textOf('view-state')).toBe(viewBefore);
    expect(await page.getByTestId('grid-removal-error').count()).toBe(0);
  });

  it('the color and tolerance inputs are live and can be re-run without error', async () => {
    await resetWorkspace('xy');
    await page.getByTestId('grid-removal-trigger').click();

    await page.locator('[data-testid="grid-removal-tolerance"]').fill('10');
    expect(await page.locator('[data-testid="grid-removal-tolerance"]').inputValue()).toBe('10');

    await page.getByTestId('grid-removal-run').click();
    await page.waitForTimeout(200);
    expect(await page.getByTestId('grid-removal-error').count()).toBe(0);

    // Running it a second time (e.g. after adjusting tolerance again) must
    // not error just because it's already been applied once.
    await page.getByTestId('grid-removal-run').click();
    await page.waitForTimeout(200);
    expect(await page.getByTestId('grid-removal-error').count()).toBe(0);
  });
});

describe('Workspace: Auto-trace by colour (checkpoint 118)', () => {
  it('is unreachable before calibration (colour trace lives inside Data extraction, v2.7)', async () => {
    // Colour trace is a tool inside the Data extraction card, whose rail button is
    // greyed until calibrated -- tracing produces data points and those need a
    // coordinate system. The old "click Trace, get a Calibrate-first reason" path
    // is replaced by the tool simply being disabled (the button's state IS the
    // reason), consistent with the other tracing mechanisms.
    await resetWorkspace('xy');
    expect(await page.getByTestId('mode-data-extraction').isDisabled()).toBe(true);
  });

  it('a bare canvas click in "By colour" mode does NOT drop a stray data point (v0.8 audit #1)', async () => {
    // Colour trace runs via the Trace button only. A click on the plotted curve
    // is natural (the sibling Flood-fill mechanism traces by clicking the curve),
    // so the router MUST NOT fabricate a raw point in the active series here --
    // that would poison the record invisibly until export (tenet 1/9).
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await selectAutoExtract('colour');
    await clickAt(450, 250); // on a feature, clear of the card
    await page.waitForTimeout(150);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(0);
  });

  it('traces a curve by colour into the active series', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard(); // calibrate first, no panel open over the canvas
    // Trace the sample's navy stress-strain curve. Tolerance 160 matches the navy
    // but not the white background (navy->white distance ~315), so it traces the
    // curve, not the whole image.
    await selectAutoExtract('colour');
    await page.getByTestId('color-trace-color').fill('#1f4e79');
    await page.getByTestId('color-trace-tolerance').fill('160');
    await page.getByTestId('color-trace-run').click();
    await page.waitForTimeout(200);

    const info = await textOf('color-trace-info');
    // on XY Colour trace reads markers (v2.7, David 2026-11-02: lines are Find lines)
    expect(info).toMatch(/Placed [1-9]\d* points? \(one per marker\)/); // a real trace, not "No pixels matched"
    expect(info).not.toMatch(/that is a lot of the image/); // and not the whole image
    expect(await page.getByTestId('series-select').locator('option:checked').textContent()).toMatch(/^Series 1 \([1-9]/);
  });

  it('shows a live colour-match preview while the card is open, updating with tolerance (checkpoint 121)', async () => {
    await resetWorkspace('xy');
    // The preview itself is pixel-space, but the Auto-extract umbrella is greyed
    // until calibrated (v0.8), so calibrate first, then open the colour mechanism.
    await calibrateXYStandard();
    await selectAutoExtract('colour');
    await page.getByTestId('data-extraction-card').waitFor({ state: 'visible' });

    // The sample's navy curve at a tolerance that matches it: a real, bounded
    // highlight (not zero, not the whole image).
    await page.getByTestId('color-trace-color').fill('#1f4e79');
    await page.getByTestId('color-trace-tolerance').fill('160');
    await page.waitForTimeout(150);
    const preview160 = await textOf('color-trace-preview');
    expect(preview160).toMatch(/[1-9][\d,]* px highlighted/);

    // A much tighter tolerance matches fewer pixels -> the live count drops. This
    // is what proves the overlay is recomputed from the current inputs, not stale.
    const count160 = Number(preview160.replace(/,/g, '').match(/(\d+) px/)![1]);
    await page.getByTestId('color-trace-tolerance').fill('20');
    await page.waitForTimeout(150);
    const preview20 = await textOf('color-trace-preview');
    const count20 = Number(preview20.replace(/,/g, '').match(/(\d+) px/)?.[1] ?? '0');
    expect(count20).toBeLessThan(count160);

    // Leaving the colour mechanism tears the preview down -- the overlay never
    // lingers. (The rail button folds the Data extraction card; the docked card isn't
    // an Escape-dismissable popover anymore.)
    await page.getByTestId('mode-data-extraction').click();
    await page.waitForTimeout(150);
    expect(await page.getByTestId('color-trace-preview').count()).toBe(0);
  });

  it('on XY Colour trace reads points only, one per marker: no shape to choose, lines are Find lines (checkpoint 122; v2.7)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await selectAutoExtract('colour');
    await page.getByTestId('data-extraction-card').waitFor({ state: 'visible' });

    // David, 2026-11-02: "points only on XY, lines are Find lines" - measured first on spectra, where reading a
    // line one point per pixel column lost the steep sides and sharp tips (docs/v2.7-workflow-walk.md)
    expect(await page.getByTestId('color-trace-shape').count()).toBe(0);
    expect(await page.getByTestId('color-trace-min-blob').count()).toBe(1);

    // Run the blob detector over the sample's navy curve: it reduces the matched
    // pixels to blob centroids (this sample is one connected curve, so the info
    // reports the blob-based wording rather than the curve trace's).
    await page.getByTestId('color-trace-color').fill('#1f4e79');
    await page.getByTestId('color-trace-tolerance').fill('160');
    await page.getByTestId('color-trace-run').click();
    await page.waitForTimeout(200);
    const info = await textOf('color-trace-info');
    expect(info).toMatch(/Placed [1-9]\d* point.*one per marker/);
  });

  // Helper: the live preview's highlighted-pixel count.
  async function previewCount(): Promise<number> {
    const t = await textOf('color-trace-preview');
    return Number(t.replace(/,/g, '').match(/(\d+) px/)?.[1] ?? '0');
  }

  it('Colour trace searches the data area and has no box of its own: a drag on the figure changes nothing', async () => {
    // David, 2026-11-02: "the data area is the only search box". Until v2.7 Colour trace kept a second rectangle,
    // seeded from the data area and redrawn by a drag on the figure.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await selectAutoExtract('colour');
    await page.getByTestId('color-trace-color').fill('#1f4e79');
    await page.getByTestId('color-trace-tolerance').fill('160');
    await page.waitForTimeout(150);
    const inArea = await previewCount();
    expect(inArea).toBeGreaterThan(0);
    expect(await page.getByTestId('color-trace-region-hint').count()).toBe(0);
    expect(await page.getByTestId('color-trace-region-clear').count()).toBe(0);
    // a drag across part of the figure, which used to restrict the trace to it
    await dragMarker(250, 160, 390, 240);
    await page.waitForTimeout(150);
    expect(await previewCount()).toBe(inArea);
    // and the search follows the data area itself: made smaller with the calibration card open (its free top-right
    // corner; the others carry calibration points), fewer pixels match
    await page.getByTestId('mode-calibrate').click();
    await dragMarker(400, 100, 260, 180);
    await selectAutoExtract('colour');
    await page.waitForTimeout(150);
    expect(await previewCount()).toBeLessThan(inArea);
  });

  it('⚑⚑ a click lands on the FIGURE through the armed-pipette banner', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await selectAutoExtract('colour');
    await page.getByTestId('data-extraction-card').waitFor({ state: 'visible' });
    await page.getByTestId('color-trace-eyedropper').click();
    await page.getByTestId('eyedropper-hint').waitFor({ state: 'visible' });

    const banner = (await page.getByTestId('eyedropper-hint').boundingBox())!;
    await refreshCanvasBox();
    await page.mouse.click(banner.x + banner.width / 2, banner.y + banner.height / 2);
    await page.waitForTimeout(150);

    expect(
      await page.getByTestId('eyedropper-hint').count(),
      'the click was swallowed by the banner instead of reaching the figure'
    ).toBe(0);
  });

  it('⚑ the Cancel button still takes the press - the way out stays clickable', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await selectAutoExtract('colour');
    await page.getByTestId('data-extraction-card').waitFor({ state: 'visible' });
    await page.getByTestId('color-trace-eyedropper').click();
    await page.getByTestId('eyedropper-hint').waitFor({ state: 'visible' });
    await page.getByTestId('eyedropper-cancel').click();
    await page.waitForTimeout(120);
    expect(await page.getByTestId('eyedropper-hint').count()).toBe(0);
  });

  it('⚑⚑ the armed-pipette banner does not overlap the calibration card', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await selectAutoExtract('colour');
    await page.getByTestId('data-extraction-card').waitFor({ state: 'visible' });
    await page.getByTestId('color-trace-eyedropper').click();
    await page.getByTestId('eyedropper-hint').waitFor({ state: 'visible' });

    const hint = await page.getByTestId('eyedropper-hint').boundingBox();
    const card = await page.getByTestId('calibration-bar').boundingBox();
    expect(hint, 'the banner must be on screen').not.toBeNull();
    expect(card, 'the calibration card must be on screen').not.toBeNull();
    const overlaps =
      hint!.x < card!.x + card!.width &&
      hint!.x + hint!.width > card!.x &&
      hint!.y < card!.y + card!.height &&
      hint!.y + hint!.height > card!.y;
    expect(
      overlaps,
      `banner ${JSON.stringify(hint)} overlaps card ${JSON.stringify(card)}`
    ).toBe(false);
  });

  it('By colour: the eyedropper still samples with the region marquee always live', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await selectAutoExtract('colour');
    await page.getByTestId('data-extraction-card').waitFor({ state: 'visible' });

    await page.getByTestId('color-trace-eyedropper').click();
    await page.getByTestId('eyedropper-hint').waitFor({ state: 'visible' });
    // The hint is worded for the trace target, not the series eyedropper's copy.
    expect(await textOf('eyedropper-hint')).toMatch(/colour to trace/i);

    // Click exposed canvas (clear of the left-docked card and the top hint). The
    // click is consumed as a sample (the hint detaches).
    await refreshCanvasBox();
    await clickAt(600, 320);
    await page.waitForTimeout(120);
    expect(await page.getByTestId('eyedropper-hint').count()).toBe(0);
  });

  it('the bundled scatter example traces one point per marker end to end (checkpoint 123)', async () => {
    // Open the scatter example (loads its image + pre-selects XY), capture the
    // figure, and calibrate. Calibration VALUES are irrelevant here: the blob
    // count is pixel-space (native resolution), so it doesn't depend on the fit.
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('example-scatter').waitFor({ state: 'visible' });
    await page.getByTestId('example-scatter').click();
    await waitForImageFitted();
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(100);
    // the data area round the example's own plot frame (its truth file's corners), as the card asks first
    await markDataAreaImage(78, 40, 875, 636);
    await calibrateXYStandard();

    // Auto-extract ▸ Scattered points on the navy markers.
    await selectAutoExtract('colour');
    await page.getByTestId('data-extraction-card').waitFor({ state: 'visible' });
    await page.getByTestId('color-trace-color').fill('#1f4e79');
    await page.getByTestId('color-trace-tolerance').fill('60');
    await page.getByTestId('color-trace-run').click();
    await page.waitForTimeout(200);

    // The sample has 26 well-separated markers -> one centroid each. A tight band
    // (not exactly 26) tolerates a 1-px antialiasing-edge difference in the
    // browser's PNG decode, while still proving "one point per marker" - not one
    // giant blob (the whole curve) and not hundreds of noise specks.
    const rows = await page.getByTestId('points-table').locator('tbody tr').count();
    expect(rows).toBeGreaterThanOrEqual(24);
    expect(rows).toBeLessThanOrEqual(28);
  });
});

describe('Workspace: the Data extraction card, top to bottom (v2.7, David 2026-11-02)', () => {
  const cardText = async () => (await page.getByTestId('data-extraction-card').innerText()).replace(/\s+/g, ' ');

  it('given a calibrated figure, the card reads: Auto-extract, then Series with + Add over the tools, then Trace by hand, then Split a line, with lines between', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard(); // leaves the Data extraction card open
    const t = await cardText();
    const order = ['Data extraction', 'Auto-extract all series', 'Reads every series the legend names', 'Find individual series', 'Series:', '+ Add', 'Find lines', 'Colour trace', 'Fill a region', 'Follow guide points', 'Trace by hand', 'Place points', 'Split a line'];
    let at = -1;
    for (const w of order) {
      const i = t.indexOf(w, at + 1);
      expect(i, `"${w}" after the one before it in: ${t}`).toBeGreaterThan(at);
      at = i;
    }
    // no Into: Auto-extract reads into the series the legend names, and the tools' series is the Series row
    expect(t).not.toMatch(/Into:/);
    expect(await page.getByTestId('extract-divider').count()).toBe(3);
  });

  it('+ Add is on the card and not in the right panel, which keeps its dropdown to pick and show the active series', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard(); // leaves the Data extraction card open
    expect(await page.getByTestId('data-extraction-card').getByTestId('add-series').count()).toBe(1);
    expect(await page.getByTestId('add-series').count()).toBe(1);
    await page.getByTestId('add-series').click();
    // the right panel shows the new series as active, and the card's Series row names it
    expect(await page.getByTestId('series-select').locator('option:checked').textContent()).toMatch(/^Series 2/);
    expect(await page.getByTestId('extract-series-name').inputValue()).toBe('Series 2');
  });

  it('the Series row is a dropdown renamed on the spot: a name typed there is the series name everywhere, and picking from it makes a series active', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard(); // leaves the Data extraction card open
    await page.getByTestId('add-series').click();
    await page.getByTestId('extract-series-name').fill('Control');
    await page.getByTestId('extract-series-name').press('Enter');
    expect(await page.getByTestId('series-select').locator('option').allTextContents()).toEqual(['Series 1 (0)', 'Control (0)']);
    await page.getByTestId('extract-series-open').click();
    await page.getByTestId('extract-series-option-0').click();
    expect(await page.getByTestId('extract-series-name').inputValue()).toBe('Series 1');
    expect(await page.getByTestId('series-select').inputValue()).toBe('0');
  });

  it('one colour on the card: shown at the bottom while Find lines or Colour trace is picked, the same for both, and not for a tool that reads none', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('find-lines');
    await page.getByTestId('color-trace-color').fill('#1f4e79');
    expect(await page.getByTestId('extract-colour').count()).toBe(1);
    // below the tools: the card's last group is the picked tool's
    const t = await cardText();
    expect(t.indexOf('Colour:')).toBeGreaterThan(t.indexOf('Split a line'));
    await pickTool('color-trace');
    expect(await page.getByTestId('extract-colour').count()).toBe(1);
    expect(await page.getByTestId('color-trace-color').inputValue()).toBe('#1f4e79');
    await pickTool('place-point');
    expect(await page.getByTestId('extract-colour').count()).toBe(0);
  });

  it('a colour picked from the figure shows the figure where it was picked beside it; a typed colour shows none', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('color-trace');
    expect(await page.getByTestId('color-crop').count()).toBe(0);
    await page.getByTestId('color-trace-eyedropper').click();
    await clickAt(600, 320);
    await expect.poll(() => page.getByTestId('color-crop').count()).toBe(1);
    expect(await page.getByTestId('color-crop').getAttribute('src')).toMatch(/^data:image\/png;base64,/);
    await page.getByTestId('color-trace-color').fill('#ff0000');
    expect(await page.getByTestId('color-crop').count()).toBe(0);
  });

  it('what the picked tool said is at the very bottom of the card', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('color-trace');
    await page.getByTestId('color-trace-color').fill('#1f4e79');
    await page.getByTestId('color-trace-tolerance').fill('160');
    await page.getByTestId('color-trace-run').click();
    await page.getByTestId('color-trace-info').waitFor();
    expect(await page.getByTestId('extract-said').getByTestId('color-trace-info').count()).toBe(1);
    const t = await cardText();
    expect(t.trimEnd().endsWith((await textOf('color-trace-info')).replace(/\s+/g, ' ').trim())).toBe(true);
  });
});

describe('Workspace: analysis panels are floating Popovers (checkpoint 40)', () => {
  // The three panels (Grid Removal / Curve Fit / Geometry) moved from inline
  // sidebar accordions (checkpoint 36) to floating Popovers opened from top-bar
  // trigger buttons (ui/src/FloatingPanel.tsx). MUI's Popover unmounts its body
  // when closed, so a panel's content (its run button) is simply absent from
  // the DOM until its trigger is clicked.
  it('the Grid Removal panel is closed by default and opens on its trigger', async () => {
    await resetWorkspace('xy');
    expect(await page.getByTestId('grid-removal-run').count()).toBe(0);

    await page.getByTestId('grid-removal-trigger').click();
    await page.getByTestId('grid-removal-run').waitFor({ state: 'visible' });
    expect(await page.getByTestId('grid-removal-panel').isVisible()).toBe(true);

    // Closes on an outside click (MUI Popover backdrop). Retried, the same
    // synthetic-click/ClickAwayListener timing note ZoomControls' own
    // outside-click test documents.
    for (let attempt = 0; attempt < 3; attempt++) {
      await page.mouse.click(20, 20);
      await page.waitForTimeout(150);
      if ((await page.getByTestId('grid-removal-run').count()) === 0) break;
    }
    expect(await page.getByTestId('grid-removal-run').count()).toBe(0);
  });

  it('Curve Fit and Geometry are independent Popovers -- opening one leaves the other closed', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    expect(await page.getByTestId('curve-fit-run').count()).toBe(0);
    expect(await page.getByTestId('geometry-run').count()).toBe(0);

    await page.getByTestId('curve-fit-trigger').click();
    await page.getByTestId('curve-fit-run').waitFor({ state: 'visible' });
    // Opening Curve Fit did not open Geometry.
    expect(await page.getByTestId('geometry-run').count()).toBe(0);
  });
});

describe('Workspace: multi-dataset/series support (checkpoint 30)', () => {
  it('"+ Add Series" is out of reach until calibrated: it is on the Data extraction card, whose rail button waits for the calibration', async () => {
    await resetWorkspace('xy');
    expect(await page.getByTestId('mode-data-extraction').isDisabled()).toBe(true);
    expect(await page.getByTestId('add-series').count()).toBe(0);
    await calibrateXYStandard();
    expect(await (await addSeriesButton()).isDisabled()).toBe(false);
  });

  it('adding a series switches the active one; each keeps its own points independently', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // Series 1: (5, 5)
    await expectRow([5, 5]);

    await addSeries();
    await page.waitForTimeout(100);
    // The new series is active and empty (dropdown shows its 0 count); the
    // spreadsheet shows every series at once now, so Series 1's row remains.
    expect(await page.getByTestId('series-option-1').textContent()).toContain('(0)');

    await clickAt(400, 100); // Series 2: (10, 10)
    // Row 1 holds each series independently: Series 1 (5,5), Series 2 (10,10).
    await expectRow([5, 5, 10, 10]);
  });

  it('renaming and recoloring a series updates that series only', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await addSeries();
    await page.waitForTimeout(100);

    // Rename each series via the dropdown + the active-series name field.
    await page.getByTestId('series-select').selectOption('0');
    await page.waitForTimeout(80);
    await page.getByTestId('series-name').fill('Control');
    await page.getByTestId('series-name').blur();
    await page.getByTestId('series-select').selectOption('1');
    await page.waitForTimeout(80);
    await page.getByTestId('series-name').fill('Treated');
    await page.getByTestId('series-name').blur();
    expect(await page.getByTestId('series-option-0').textContent()).toContain('Control');
    expect(await page.getByTestId('series-option-1').textContent()).toContain('Treated');

    // Recolor the active series (Series 2); Series 1's color is untouched. The
    // colour controls live in a Popover off the swatch button now (ckpt 91), so
    // open it before reaching the hex field.
    await page.getByTestId('series-select').selectOption('1');
    await page.waitForTimeout(80);
    await page.getByTestId('series-color-button').click();
    await page.getByTestId('series-color').evaluate((el: HTMLInputElement) => {
      el.value = '#123456';
      el.dispatchEvent(new Event('input', { bubbles: true }));
      el.dispatchEvent(new Event('change', { bubbles: true }));
    });
    expect(await page.getByTestId('series-color').inputValue()).toBe('#123456');
    await page.keyboard.press('Escape'); // close the popover before switching series
    await page.getByTestId('series-select').selectOption('0');
    await page.waitForTimeout(80);
    await page.getByTestId('series-color-button').click();
    expect(await page.getByTestId('series-color').inputValue()).not.toBe('#123456');
  });

  it('recolours a series from a palette swatch - no native colour dialog (checkpoint 89)', async () => {
    // The bug: the series-colour picker was a native <input type="color">, the
    // exact dialog checkpoint 49 found CRASHES this Electron build on Linux
    // (fixed for Grid Removal, missed here). The swatches are the crash-free
    // path -- one click sets the colour, no dialog opens.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.getByTestId('series-color-button').click(); // open the colour popover
    // tab10's second colour is orange #ff7f0e -- click its swatch.
    await page.getByTestId('series-swatch-ff7f0e').click();
    await page.waitForTimeout(80);
    expect((await page.getByTestId('series-color').inputValue()).toLowerCase()).toBe('#ff7f0e');
  });

  it('removing a series keeps at least one and falls back to a sensible active series', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await addSeries();
    await page.waitForTimeout(100);
    expect(await page.locator('[data-testid^="series-option-"]').count()).toBe(2);
    expect(await page.getByTestId('series-remove').isVisible()).toBe(true);

    // Removes the active series (the just-added Series 2).
    await page.getByTestId('series-remove').click();
    await page.waitForTimeout(100);
    expect(await page.locator('[data-testid^="series-option-"]').count()).toBe(1);
    // The sole remaining series has no delete button -- always keep at least one.
    expect(await page.getByTestId('series-remove').count()).toBe(0);
  });

  it('removing the active series clears the point selection -- a stale index must not act on the newly-active series', async () => {
    // v2.0 pre-launch audit: unlike switching series (which explicitly clears
    // selection), removing the active series never did. Series 1 gets its own
    // point (auto-selected, index 0). Series 2 is added, made active, and gets
    // its OWN point (also auto-selected, also index 0 -- the numeric
    // coincidence that let this bug hide: a stale index still resolves to a
    // REAL point after the fallback reactivates Series 1). Deleting the
    // ACTIVE series (2) falls back to Series 1. Without the fix, the stale
    // selection silently survives and a bare Delete keypress -- which the
    // user never asked to act on Series 1 at all -- removes Series 1's own
    // point.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // Series 1: point 0, auto-selected
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(1);

    await addSeries();
    await page.waitForTimeout(100);
    await clickAt(400, 100); // Series 2: point 0, auto-selected, Series 2 now active

    await page.getByTestId('series-remove').click(); // removes the ACTIVE series (2)
    await page.waitForTimeout(100);
    expect(await page.locator('[data-testid^="series-option-"]').count()).toBe(1); // fell back to Series 1

    await page.keyboard.press('Delete'); // nothing legitimately selected -> must be a no-op
    await page.waitForTimeout(100);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(1); // Series 1's own point survives
  });

  it('⚑ Shift-clicking a DATA POINT adds it to the selection instead of replacing it', async () => {
    // v2.0 pre-launch audit (round 2). `handleMarkerClick` implements
    // Shift-toggle multi-select and SAYS so in its own comment -- "Shift
    // toggles one in/out, a plain click makes it the sole selection" -- but
    // ImageCanvas rendered data-point markers with
    // `onClick={() => onMarkerClick?.(point.id)}`, dropping the event
    // entirely, so `shiftKey` arrived undefined on every data-dot click. The
    // calibration-handle branch two hundred lines above forwards it
    // correctly, which is why this survived: the mechanism demonstrably
    // worked, just never for the markers the Select tool is FOR.
    //
    // Asserted through Delete rather than through any selection styling: the
    // count of points that actually go is the thing the user loses.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(200, 200);
    await clickAt(250, 175);
    await clickAt(300, 150);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(3);

    await page.getByTestId('mode-select').click();
    await page.waitForTimeout(100);

    await refreshCanvasBox();
    await page.mouse.click(canvasBox.x + 200, canvasBox.y + 200);
    await page.waitForTimeout(100);
    await page.keyboard.down('Shift');
    await page.mouse.click(canvasBox.x + 250, canvasBox.y + 175);
    await page.waitForTimeout(100);
    await page.keyboard.up('Shift');

    // Two points are selected, so Delete must remove BOTH. Without the fix
    // the Shift-click replaced the selection and only one goes.
    await page.keyboard.press('Delete');
    await page.waitForTimeout(150);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(1);
  });

  it('a saved and reopened project round-trips multiple series with their names, colors, and points', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.getByTestId('series-name').fill('Control'); // active series 0
    await page.getByTestId('series-name').blur();
    await clickAt(250, 175); // Control: (5, 5)

    await addSeries();
    await page.waitForTimeout(100);
    await page.getByTestId('series-name').fill('Treated'); // active series 1
    await page.getByTestId('series-name').blur();
    await clickAt(400, 100); // Treated: (10, 10)

    const savePath = path.join(os.tmpdir(), `plottracer-e2e-multiseries-${Date.now()}-${Math.random().toString(36).slice(2)}.json`);
    await app.evaluate(({ dialog }, p) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: p });
    }, savePath);
    await page.getByTestId('save-project').click();
    await page.waitForTimeout(300);

    await resetWorkspace('xy'); // fresh, uncalibrated state before reopening
    await app.evaluate(({ dialog }, p) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
    }, savePath);
    await page.getByTestId('open-project').click();
    await page.waitForTimeout(400);

    expect(await page.locator('[data-testid^="series-option-"]').count()).toBe(2);
    expect(await page.getByTestId('series-option-0').textContent()).toContain('Control');
    expect(await page.getByTestId('series-option-1').textContent()).toContain('Treated');

    // The spreadsheet shows both restored series at once: row 1 is
    // Control (5,5) then Treated (10,10).
    await expectRow([5, 5, 10, 10]);

    fs.unlinkSync(savePath);
  });

  it('an inactive series\' points render but are not draggable -- a drag there pans the background instead', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // Series 1: (5, 5), local (250,175)
    await addSeries();
    await page.waitForTimeout(100);

    // Series 1's point at local (250,175) is now rendered as a non-
    // interactive inactive-series marker (Series 2 is active). Dragging
    // starting exactly there must fall through to the Stage background, not move
    // the point -- same "look but don't touch" mechanism Pan mode already relies
    // on (checkpoints 12/17). In Pan mode that fall-through is observable as a
    // pan (the mouse model routes a tool-mode left-drag to nothing, so we assert
    // the fall-through in the mode where it still visibly pans).
    await page.getByTestId('mode-pan').click();
    const before = await textOf('view-state');
    await dragMarker(250, 175, 300, 220);
    const after = await textOf('view-state');
    expect(after).not.toBe(before); // panned -> the drag reached the Stage, not the marker

    // Series 1's point is untouched -- still exactly (5, 5) in its column.
    // (Series 2 has no point -- the drag panned rather than placing one -- so
    // row 1 has only Series 1's pair after blank cells are filtered.)
    await expectRow([5, 5]);
  });

  it('renders an adaptive spreadsheet: a column per series, per-type value dims, no pixel column (checkpoint 57)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // Series 1: (5, 5)
    await addSeries();
    await page.waitForTimeout(100);
    await clickAt(400, 100); // Series 2: (10, 10)

    // One header column per series.
    expect(await page.getByTestId('series-col-0').textContent()).toContain('Series 1');
    expect(await page.getByTestId('series-col-1').textContent()).toContain('Series 2');

    // XY value-dim headers are X and Y -- and the pixel column is gone.
    const headerText = await page.getByTestId('points-table').locator('thead').innerText();
    expect(headerText).toMatch(/\bX\b/);
    expect(headerText).toMatch(/\bY\b/);
    expect(headerText).not.toMatch(/px|pixel|on image/i);

    // Both series sit side by side in one row.
    await expectRow([5, 5, 10, 10]);
  });
});

describe('Workspace: Zoom Controls (checkpoint 34)', () => {
  // Parses "71%" -> 71. Same shape as this file's readViewState-adjacent
  // helpers above, kept local since only this describe block needs it.
  function readPercent(text: string): number {
    const m = text.match(/(\d+)%/);
    if (!m) throw new Error(`unexpected zoom-controls-button text: ${text}`);
    return Number(m[1]);
  }

  it('is disabled until an image is loaded', async () => {
    // Deliberately not calling resetWorkspace() -- it always opens an image
    // as its first step (same reasoning as the Grid Line Removal describe
    // block's own "no image loaded" test above); this one needs the app's
    // true initial state.
    expect(await page.getByTestId('zoom-controls-button').isDisabled()).toBe(true);
  });

  it('shows the fitted zoom percentage once an image loads, and opens a dropdown with Zoom In/Out/Fit/Actual Size', async () => {
    await resetWorkspace('xy');
    expect(await page.getByTestId('zoom-controls-button').isDisabled()).toBe(false);
    const fittedText = await textOf('zoom-controls-button');
    expect(fittedText).toMatch(/^\d+%/); // MUI's icon/span markup adds trailing whitespace to textContent

    await page.getByTestId('zoom-controls-button').click();
    await page.waitForTimeout(150);
    expect(await page.getByTestId('zoom-in').isVisible()).toBe(true);
    expect(await page.getByTestId('zoom-out').isVisible()).toBe(true);
    expect(await page.getByTestId('zoom-fit').isVisible()).toBe(true);
    expect(await page.getByTestId('zoom-100').isVisible()).toBe(true);
  });

  it('Zoom In/Out change the displayed percentage, matching the direction of the click', async () => {
    await resetWorkspace('xy');
    const fittedPercent = readPercent(await textOf('zoom-controls-button'));

    await page.getByTestId('zoom-controls-button').click();
    await page.waitForTimeout(150);
    await page.getByTestId('zoom-in').click();
    await page.waitForTimeout(150);
    const zoomedInPercent = readPercent(await textOf('zoom-controls-button'));
    expect(zoomedInPercent).toBeGreaterThan(fittedPercent);

    await page.getByTestId('zoom-out').click();
    await page.waitForTimeout(150);
    await page.getByTestId('zoom-out').click();
    await page.waitForTimeout(150);
    const zoomedOutPercent = readPercent(await textOf('zoom-controls-button'));
    expect(zoomedOutPercent).toBeLessThan(fittedPercent);
  });

  it('Actual Size shows exactly 100%, and Fit to Window returns to the original fitted percentage', async () => {
    await resetWorkspace('xy');
    const fittedPercent = readPercent(await textOf('zoom-controls-button'));

    await page.getByTestId('zoom-controls-button').click();
    await page.waitForTimeout(150);
    await page.getByTestId('zoom-100').click();
    await page.waitForTimeout(150);
    expect(readPercent(await textOf('zoom-controls-button'))).toBe(100);

    // The dropdown is still open (see the next test for why that's
    // deliberate) -- Fit to Window is right there to click again.
    await page.getByTestId('zoom-fit').click();
    await page.waitForTimeout(150);
    expect(readPercent(await textOf('zoom-controls-button'))).toBe(fittedPercent);
  });

  it('the dropdown stays open after a Zoom In click, matching Ketcher\'s own real behavior', async () => {
    await resetWorkspace('xy');

    await page.getByTestId('zoom-controls-button').click();
    await page.waitForTimeout(150);
    await page.getByTestId('zoom-in').click();
    await page.waitForTimeout(150);
    // Still open -- confirmed by the dropdown's own items still being
    // reachable, not just "didn't crash". A second click, to make sure
    // it wasn't a one-off.
    expect(await page.getByTestId('zoom-out').isVisible()).toBe(true);
    await page.getByTestId('zoom-in').click();
    await page.waitForTimeout(150);
    expect(await page.getByTestId('zoom-out').isVisible()).toBe(true);
  });

  it('closes on an outside click', async () => {
    await resetWorkspace('xy');

    await page.getByTestId('zoom-controls-button').click();
    await page.waitForTimeout(150);
    expect(await page.getByTestId('zoom-out').isVisible()).toBe(true);

    // A raw mouse click (not a locator .click(), which does its own
    // actionability wait that can hang on an element a modal backdrop is
    // intercepting) on a point well outside the dropdown -- MUI Popover's
    // own invisible backdrop catches it and closes.
    //
    // Retried up to 3 times, deliberately: confirmed by hand (a dedicated
    // debug script, elementFromPoint(20,20) verified it really is the
    // backdrop, not some other element eating the click) that the very
    // first synthetic outside click after opening the dropdown
    // occasionally doesn't register as a close, in both the dev harness
    // and the production entry point alike -- so it isn't a devtools- or
    // entry-point-specific cause, just some Playwright-synthetic-click/
    // MUI-ClickAwayListener timing interaction under automation this
    // wasn't worth chasing further, the same "confirmed real, not chased
    // further" call this file's own history has made before (e.g. the
    // checkpoint 25/29/30 sequential-Electron-launch resource-contention
    // notes). A second or third click reliably closes it. A real user's
    // outside click isn't affected -- this is specifically about how a
    // synthetic click is dispatched, not the app's own behavior.
    for (let attempt = 0; attempt < 3; attempt++) {
      await page.mouse.click(20, 20);
      await page.waitForTimeout(150);
      if (!(await page.getByTestId('zoom-out').isVisible())) break;
    }
    expect(await page.getByTestId('zoom-out').isVisible()).toBe(false);
  });
});

describe('Workspace: Zoom Slider (checkpoint 37)', () => {
  function readPercent(text: string): number {
    const m = text.match(/(\d+)%/);
    if (!m) throw new Error(`unexpected zoom-controls-button text: ${text}`);
    return Number(m[1]);
  }

  // MUI's Slider renders its focusable thumb as a nested element with
  // role="slider" carrying aria-valuenow; the data-testid sits on the
  // styled root, so scope the role lookup under it.
  function sliderThumb() {
    return page.getByTestId('zoom-slider').getByRole('slider');
  }
  async function readSliderValue(): Promise<number> {
    const v = await sliderThumb().getAttribute('aria-valuenow');
    return Number(v);
  }

  it('is present in the dropdown and sits strictly between its endpoints at the fitted zoom', async () => {
    await resetWorkspace('xy');
    await page.getByTestId('zoom-controls-button').click();
    await page.waitForTimeout(150);
    expect(await page.getByTestId('zoom-slider').isVisible()).toBe(true);
    const v = await readSliderValue();
    // A freshly fitted image is neither at min (5%) nor max (2000%) zoom,
    // so its log-mapped slider position is strictly interior.
    expect(v).toBeGreaterThan(0);
    expect(v).toBeLessThan(100);
  });

  it('driving the slider to each extreme sets exactly min (5%) and max (2000%) zoom', async () => {
    await resetWorkspace('xy');
    await page.getByTestId('zoom-controls-button').click();
    await page.waitForTimeout(150);

    // End/Home jump a MUI slider to its max/min -- the log mapping puts
    // those at scale 20 (2000%) and 0.05 (5%), the view's own limits.
    await sliderThumb().focus();
    await page.keyboard.press('End');
    await page.waitForTimeout(150);
    expect(readPercent(await textOf('zoom-controls-button'))).toBe(2000);

    await page.keyboard.press('Home');
    await page.waitForTimeout(150);
    expect(readPercent(await textOf('zoom-controls-button'))).toBe(5);
  });

  it('stays in sync with the discrete Zoom In button (they drive the same zoom state)', async () => {
    await resetWorkspace('xy');
    await page.getByTestId('zoom-controls-button').click();
    await page.waitForTimeout(150);
    const before = await readSliderValue();

    await page.getByTestId('zoom-in').click();
    await page.waitForTimeout(150);
    const after = await readSliderValue();
    expect(after).toBeGreaterThan(before);
  });
});

describe('Workspace: Alt key-tips (v1.6)', () => {
  // ⚑ The half that makes removing the native menu a trade rather than a regression:
  // Alt was spent revealing the hidden menu bar, so these badges could not exist while
  // it did. They cure the keystone's named failure -- a shortcut-only path -- by
  // turning keyboard knowledge into on-screen state on demand.

  it('shows each control its own accelerator while Alt is held, and nothing before', async () => {
    await resetWorkspace('xy');

    // Nothing on screen by default -- the badges are on demand, not clutter.
    expect(await page.getByTestId('keytip-undo').count()).toBe(0);
    // ...but the affordance that TELLS you they exist is permanent, or the cure would
    // itself be a shortcut-only path.
    expect(await textOf('keytips-hint')).toContain('Alt');

    await page.keyboard.down('Alt');
    await page.getByTestId('keytip-undo').waitFor({ state: 'visible', timeout: 5000 });
    expect(await textOf('keytip-undo')).toMatch(/Z$/);
    // ⚑ Redo has THREE real bindings (Ctrl+Z/Ctrl+Shift+Z/Ctrl+Y, all since ckpt 38),
    // so the badge names the one that platform's users were trained on: Ctrl+Y on
    // Windows/Linux, Cmd+Shift+Z on macOS. Badging the other teaches a keystroke their
    // other applications will not answer to.
    expect(await textOf('keytip-redo')).toMatch(process.platform === 'darwin' ? /Z$/ : /Y$/);
    // The real accelerator, not an Office-style letter to press next.
    expect(await textOf('keytip-undo')).toMatch(/Ctrl|⌘/);

    // ⚑ LATCHED (David, seeing it run): releasing Alt does NOT take them down. Holding
    // a modifier while hunting for a key you have not learnt yet is exactly the
    // position someone reading the badges is in, so requiring the hold defeats it.
    await page.keyboard.up('Alt');
    await page.waitForTimeout(150);
    expect(await page.getByTestId('keytip-undo').count()).toBe(1);

    // ...until you do something else. Esc dismisses them having done nothing.
    await page.keyboard.press('Escape');
    await expect.poll(() => page.getByTestId('keytip-undo').count(), { timeout: 5000 }).toBe(0);
  });

  it('lights up the LEFT RAIL too, not just the top bar (David)', async () => {
    // ⚑ The rail already carries a permanent faint digit on every tool, so without
    // this the window lands half-dressed while Alt is held -- teal chips across the
    // top bar, untouched grey digits down the rail. Reading the flag from context is
    // what makes every IconButton join in without opting in one by one.
    await resetWorkspace('xy');
    expect(await page.getByTestId('keytip-mode-calibrate').count()).toBe(0);

    await page.keyboard.press('Alt');
    await page.getByTestId('keytip-mode-calibrate').waitFor({ state: 'visible', timeout: 5000 });
    // The rail's own digit, promoted into the same badge the top bar shows -- and on
    // the SAME SIDE as the digit already there, so it reads as that number lighting up
    // rather than as a second, different badge (David). Calibrate is 2 since v2.7 (David, 2026-10-31).
    expect(await textOf('keytip-mode-calibrate')).toBe('2');

    await page.keyboard.press('Escape');
    await expect.poll(() => page.getByTestId('keytip-mode-calibrate').count(), { timeout: 5000 }).toBe(0);
  });

  it('completes the OFFICE sequence on the rail - Alt, then the badged key', async () => {
    // ⚑ David's point, and it is why the ONLYOFFICE/Office form was worth adopting: an
    // Office user's fingers press Alt and THEN the key they see. Here that lands on a
    // working path -- not because Alt arms anything (it doesn't, deliberately: see
    // useKeyTips.ts on why we took Office's form and not its mechanism) but because the
    // badged digit is a REAL shortcut that fires with or without Alt held.
    //
    // Pinned because it is otherwise an accident of the tool-shortcut handler bailing
    // on primaryMod (Ctrl/Cmd) while letting Alt through. An `altKey` guard added there
    // for some unrelated reason would silently cost us the muscle-memory inroad, and
    // nothing would notice.
    await resetWorkspace('xy');
    // ⚑ Move OFF calibrate first. A fresh workspace already starts there, so asserting
    // "calibrate is active" after Alt+1 passed whether or not the key did anything --
    // the first version of this test was vacuous, and only survived long enough to be
    // caught because the mutation that should have killed it didn't.
    await page.keyboard.press('0');
    expect(await page.getByTestId('mode-pan').getAttribute('aria-pressed')).toBe('true');

    // Tap Alt and LET GO -- the badges stay, which is what makes this a sequence
    // rather than a chord, and is how an Office user's fingers already work.
    await page.keyboard.press('Alt');
    expect(await textOf('keytip-mode-calibrate')).toBe('2');
    await page.keyboard.press('2');
    expect(await page.getByTestId('mode-calibrate').getAttribute('aria-pressed')).toBe('true');
    expect(await page.getByTestId('mode-pan').getAttribute('aria-pressed')).toBe('false');
  });

  // ⚑ Edit image and Calibrate traded places (David, 2026-10-31): the rail's first group runs Pan, Edit image,
  // Calibrate, and the badges say 0, 1, 2 straight down it.
  it('the rail starts Pan, Edit image, Calibrate, numbered 0, 1, 2 straight down', async () => {
    await resetWorkspace('xy');
    const order = await page.getByTestId('tool-rail').locator('[data-testid^="mode-"]').evaluateAll((els) =>
      els.map((e) => e.getAttribute('data-testid'))
    );
    expect(order.slice(0, 3)).toEqual(['mode-pan', 'mode-image-edit', 'mode-calibrate']);
    await page.keyboard.press('Alt');
    expect(await textOf('keytip-mode-pan')).toBe('0');
    expect(await textOf('keytip-mode-image-edit')).toBe('1');
    expect(await textOf('keytip-mode-calibrate')).toBe('2');
    await page.keyboard.press('1');
    expect(await page.getByTestId('mode-image-edit').getAttribute('aria-pressed')).toBe('true');
  });

  it('drops the badges when the window loses focus mid-hold', async () => {
    // ⚑ Alt+Tab sends the keyup to the OTHER window, so without a blur handler the
    // badges stay up for as long as the app is left alone -- the first thing anyone
    // does after pressing Alt.
    await resetWorkspace('xy');
    await page.keyboard.press('Alt');
    await page.getByTestId('keytip-undo').waitFor({ state: 'visible', timeout: 5000 });
    await page.evaluate(() => window.dispatchEvent(new Event('blur')));
    await expect.poll(() => page.getByTestId('keytip-undo').count(), { timeout: 5000 }).toBe(0);
  });
});

describe('Workspace: Undo/Redo (checkpoint 38)', () => {
  function seriesCount(): Promise<number> {
    return page.locator('[data-testid^="series-option-"]').count();
  }

  it('undoes and redoes a placed data point, with correct button enablement', async () => {
    await resetWorkspace('xy');
    // Fresh (post reset-calibration): the history baseline, nothing to undo.
    expect(await page.getByTestId('undo').isDisabled()).toBe(true);
    expect(await page.getByTestId('redo').isDisabled()).toBe(true);

    await calibrateXYStandard();
    await clickAt(250, 175);
    await expectRow([5, 5]);
    expect(await page.getByTestId('undo').isDisabled()).toBe(false);

    await page.getByTestId('undo').click();
    await page.waitForTimeout(100);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(0);
    expect(await page.getByTestId('redo').isDisabled()).toBe(false);

    await page.getByTestId('redo').click();
    await page.waitForTimeout(100);
    await expectRow([5, 5]);
    expect(await page.getByTestId('redo').isDisabled()).toBe(true);
  });

  it('rolls back the calibration itself with enough undos (multi-level history)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175);
    await expectRow([5, 5]);

    // One undo: the data point is gone but the axes are still calibrated.
    await page.getByTestId('undo').click();
    await page.waitForTimeout(100);
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);

    // Another undo rolls back the runCalibration step -> no longer calibrated.
    // The card status is always present now, so read its text ("N/M set" vs
    // "Calibrated ✓") rather than counting the element.
    await page.getByTestId('undo').click();
    await page.waitForTimeout(100);
    expect(await textOf('calibrated-status')).not.toMatch(/Calibrated/);
  });

  it('undoes and redoes adding a series', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    expect(await seriesCount()).toBe(1);

    await addSeries();
    await page.waitForTimeout(100);
    expect(await seriesCount()).toBe(2);

    await page.getByTestId('undo').click();
    await page.waitForTimeout(100);
    expect(await seriesCount()).toBe(1);

    await page.getByTestId('redo').click();
    await page.waitForTimeout(100);
    expect(await seriesCount()).toBe(2);
  });

  it('coalesces a series rename into a single undo step (blur-commit, not per keystroke)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    const nameInput = page.getByTestId('series-name'); // active series (Series 1)
    await nameInput.click();
    await nameInput.fill('Sample A'); // several characters in one edit
    await nameInput.blur(); // commit-on-blur boundary
    await page.waitForTimeout(100);
    expect(await page.getByTestId('series-name').inputValue()).toBe('Sample A');

    // A single undo restores the ORIGINAL name in one step -- not one letter.
    await page.getByTestId('undo').click();
    await page.waitForTimeout(100);
    expect(await page.getByTestId('series-name').inputValue()).toBe('Series 1');
  });

  it('undoes and redoes via the keyboard (Ctrl+Z / Ctrl+Shift+Z)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175);
    await expectRow([5, 5]);

    // The shortcut is deliberately ignored while a text input has focus, so
    // move focus to a non-input first (a bare click on the page heading).
    await page.mouse.click(4, 4);
    await page.keyboard.press('Control+z');
    await page.waitForTimeout(100);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(0);

    await page.keyboard.press('Control+Shift+z');
    await page.waitForTimeout(100);
    await expectRow([5, 5]);
  });
});

describe('Workspace: Editable datapoints (checkpoint 39)', () => {
  it('editing an XY data value repositions the point (data derived from the moved pixel) and is undoable', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175);
    await expectRow([5, 5]);

    // Click the x value to edit it, set it to 8, commit with Enter. The data
    // reading back as (8.000, 5.000) proves the point's *pixel* moved -- the
    // data column is derived from the pixel via pixelToData, so it can only
    // read 8 if the pixel was repositioned by the inverse (dataToPixel).
    await page.getByTestId('data-value-x-0').dblclick();
    const input = page.getByTestId('data-edit-x-0');
    await input.fill('8');
    await input.press('Enter');
    await page.waitForTimeout(100);
    await expectRow([8, 5]);

    // The edit is one undo step.
    await page.mouse.click(4, 4);
    await page.keyboard.press('Control+z');
    await page.waitForTimeout(100);
    await expectRow([5, 5]);
  });

  it('⚑⚑ F23: opening a value editor and clicking away leaves the reading exactly as it was', async () => {
    // ⚠️ MEASURED before the fix, on this walk: the editor seeded
    // `value.toFixed(3)`, `EditableValue` commits on BLUR, and
    // `commitDataPointEdit` accepted any finite parse - so double-clicking a
    // number and clicking away moved the point to the rounded seed AND marked it
    // as a user reading. A glance recorded as a measurement, with the datum
    // shifted to pay for it. On a log axis a y of 0.00042 seeded `0.000` and the
    // point went to zero.
    //
    // ⚑ The heatmap already had the rule and the mechanism (`seed`, compared at
    // the commit). This asserts the same two facts for a data point: the editor
    // opens with the WHOLE number, and an untouched editor records nothing.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(251, 176); // x = 5.03333..., y = 4.93333... - not round numbers
    // ⚑⚑ THE SCREEN ROUNDS AND THE SEED DOES NOT - both halves pinned here, and
    // that pairing IS the v2.3 precision rule. The table prints at the figure's
    // own resolution (this axis: 0.05 per half-pixel, so two decimals), while the
    // editor below still opens on 5.0333333. A test that asserted four decimals
    // off the SCREEN was asserting a precision the pixels never carried.
    await expectRow([5.03, 4.93], 0, 2);
    const shown = await textOf('data-value-x-0');
    expect(shown).toBe('5.03');

    await page.getByTestId('data-value-x-0').dblclick();
    const seeded = await page.getByTestId('data-edit-x-0').inputValue();
    expect(Number(seeded)).toBeCloseTo(5.0333333, 6);
    expect(seeded).not.toBe('5.033'); // the seed that used to be there

    // Click away: this is the blur that commits.
    await page.mouse.click(4, 4);
    await page.waitForTimeout(100);
    // ⚑ Unchanged, at the resolution the table reports in - and the `toBe(shown)`
    // below is the stronger half: the cell's TEXT is character-for-character what
    // it was before the editor opened. That is the F23 invariant, and rounding the
    // display cannot weaken it, because a moved datum would move this string too.
    await expectRow([5.03, 4.93], 0, 2);
    expect(await textOf('data-value-x-0')).toBe(shown);
    // ⚑ And it is not wearing the mark of a value somebody typed.
    expect(await textOf('data-value-x-0')).not.toMatch(/[[\]]/);
    expect(await page.getByTestId('supplied-legend').count()).toBe(0);
  });

  it('⚑ A4: a value you TYPED wears square brackets; the one beside it, read off the pixels, does not', async () => {
    // The one fact the mark carries, on every type: THIS NUMBER DID NOT COME
    // FROM THE PIXELS. A user's own reading is a measurement with a better
    // instrument, so it is recorded through the same transform as ours - what
    // the record keeps is WHICH INSTRUMENT, and the brackets are that, said in
    // text so they survive a paste into a spreadsheet.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175);
    await expectRow([5, 5]);

    // Before anything is typed: no brackets anywhere, and no key on screen for
    // a mark that is not being used.
    expect(await textOf('data-value-x-0')).not.toMatch(/[[\]]/);
    expect(await page.getByTestId('supplied-legend').count()).toBe(0);

    await page.getByTestId('data-value-x-0').dblclick();
    const input = page.getByTestId('data-edit-x-0');
    await input.fill('8');
    await input.press('Enter');
    await page.waitForTimeout(100);

    // The X cell is marked; Y, which nobody typed, is not. The datum still
    // MOVED - the reading is 8 through the axes' own inverse, not a number
    // pasted over the old one.
    expect(await textOf('data-value-x-0')).toMatch(/^\[.+\]$/);
    expect(await textOf('data-value-y-0')).not.toMatch(/[[\]]/);
    await expectRow([8, 5]);

    // ⚑ AND THE KEY IS ON SCREEN. A mark nothing explains is tribal knowledge:
    // the persona this project designs against can only use what he sees.
    expect(await textOf('supplied-legend')).toContain('user edited value');

    // ⚑ AND THE WAY BACK IS NAMED ON THE VALUE ITSELF. There is no re-read for a
    // point - the figure never held its position - so undo is the mechanism, and
    // the cell says so instead of offering a control that cannot exist.
    expect(await page.getByTestId('data-value-x-0').getAttribute('title')).toContain('Ctrl+Z');
    expect(await page.getByTestId('data-value-y-0').getAttribute('title')).not.toContain('Ctrl+Z');
  });

  it('⚑ A4: moving the point takes the brackets off - it was read off the pixels again', async () => {
    // The mark is not a sticky label on a number, it is a statement about the
    // reading in front of you. An arrow nudge, a drag and a cap adjustment all
    // converge on one method in the model, which is where the clearing lives -
    // the same convergence the derived-sample guard uses.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175);
    await page.getByTestId('data-value-x-0').dblclick();
    const input = page.getByTestId('data-edit-x-0');
    await input.fill('8');
    await input.press('Enter');
    await page.waitForTimeout(100);
    expect(await textOf('data-value-x-0')).toMatch(/^\[.+\]$/);

    // Select the row and nudge it one pixel.
    await page.getByTestId('point-row-0').click();
    await page.keyboard.press('ArrowRight');
    await page.waitForTimeout(100);

    expect(await textOf('data-value-x-0')).not.toMatch(/[[\]]/);
    expect(await page.getByTestId('supplied-legend').count()).toBe(0);
  });

  it('leaves non-XY datapoint values read-only (no edit affordance)', async () => {
    // Bar axes: dataToPixel is an unimplemented stub, so the table is plain
    // text with no click-to-edit spans (data-value-*).
    await resetWorkspace('bar');
    await markDataArea(100, 100, 500, 400); // the card asks for the data area first (v2.7)
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    // ⚑ …and the CATEGORY axis, the other half of the same walk since v2.3.
    // ⚑ ONE category, because this figure has one bar - the table has a row per
    // DECLARED category since v2.3, not per captured point.
    await clickCategoryTicks([100, 400], [500, 400], 1);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    await clickAt(300, 250);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(1);
    expect(await page.getByTestId('data-value-x-0').count()).toBe(0);
  });
});

describe('Workspace: keyboard point nudge (checkpoint 106)', () => {
  it('arrow keys nudge the selected point (zoom-scaled), and each nudge is its own undo step', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('place-point');
    await clickAt(250, 175); // reads (5,5); the newest point is auto-selected
    await expectRow([5, 5]);

    const [x0, y0] = await rowValues(0);
    // ArrowRight → +px → X up (X 0..10 over px 100..400); ArrowUp → -py → Y up
    // (Y 0..10 over px 250..100, so a smaller py is a larger Y). Shift = coarse;
    // press enough to move the value clearly -- direction is what we assert, and
    // it is zoom-independent by construction.
    for (let i = 0; i < 20; i++) await page.keyboard.press('Shift+ArrowRight');
    for (let i = 0; i < 20; i++) await page.keyboard.press('Shift+ArrowUp');
    await page.waitForTimeout(100);
    const [x1, y1] = await rowValues(0);
    expect(x1!).toBeGreaterThan(x0!);
    expect(y1!).toBeGreaterThan(y0!);

    // Each press commits on keyup, so it is its own undo step: one Ctrl+Z steps
    // back exactly one nudge (the last ArrowUp) -- Y drops but stays above start.
    await page.keyboard.press('Control+z');
    await page.waitForTimeout(100);
    const [, y2] = await rowValues(0);
    expect(y2!).toBeLessThan(y1!);
    expect(y2!).toBeGreaterThan(y0!);
  });

  it('Del removes the selected point', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('place-point');
    await clickAt(250, 175); // one point, auto-selected
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(1);
    await page.keyboard.press('Delete');
    await page.waitForTimeout(100);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(0);
  });
});

// Enter/Esc/Del as global "accept / back out / remove" keys (mouse+keyboard
// theme, David 2026-07-20). Each mirrors an on-screen button, so it is an
// accelerator, not a hidden-only path -- it must behave exactly as clicking that
// button would.
describe('Workspace: Enter / Esc / Del global keys', () => {
  it('Enter runs calibration once all four points are placed (the "Calibrate" button)', async () => {
    await resetWorkspace('xy');
    // Place the four calibration points by hand (not calibrateXYStandard, which
    // clicks the button) so Enter is the thing that actually calibrates.
    await markDataArea(100, 100, 400, 250); // the card asks for the data area first (v2.7)
    await clickAt(100, 250);
    await confirmValue('0');
    await clickAt(400, 250);
    await confirmValue('10');
    await clickAt(100, 250);
    await confirmValue('0');
    await clickAt(100, 100);
    await confirmValue('10');
    expect(await textOf('calibrated-status')).not.toMatch(/Calibrated/);
    await page.keyboard.press('Enter');
    await page.waitForTimeout(150);
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);
  });

  it('Esc clears the active point selection (so a following Del deletes nothing)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('place-point');
    await clickAt(250, 175); // one point, auto-selected
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(1);
    await page.keyboard.press('Escape'); // back out of the selection
    await page.waitForTimeout(50);
    await page.keyboard.press('Delete'); // nothing selected now -> no-op
    await page.waitForTimeout(100);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(1);
  });

  it('Del removes the active measurement (the on-canvas "line")', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await enterMeasureMode();
    await page.waitForTimeout(200); // let measure mode settle (documented flake)
    await clickAt(460, 300); // slope endpoint A
    await clickAt(660, 180); // slope endpoint B -> records one slope measurement
    expect(await page.locator('[data-testid^="measure-row-"]').count()).toBe(1);
    await clickAt(460, 300); // click endpoint A to select the measurement
    expect(await textOf('tips-bar')).toMatch(/Measurement point selected/i);
    await page.keyboard.press('Delete');
    await page.waitForTimeout(100);
    expect(await page.locator('[data-testid^="measure-row-"]').count()).toBe(0);
  });
});

// Mouse model (David 2026-07-20): left = active tool; Ctrl+Left and middle button
// pan from any tool; a plain left-drag in a tool mode neither pans nor places;
// right-click raises a target-sensitive quick menu.
describe('Workspace: mouse model + context menu', () => {
  async function dragButton(
    fromLx: number,
    fromLy: number,
    toLx: number,
    toLy: number,
    opts: { button?: 'left' | 'middle'; ctrl?: boolean; space?: boolean } = {}
  ) {
    await refreshCanvasBox();
    if (opts.ctrl) await page.keyboard.down('Control');
    // Space-pan arms only when focus is NOT on a control (v1.0 audit fix: a focused
    // button/dropdown keeps Space as its own activation key). Selecting a tool via
    // its rail button leaves that button focused, so blur it first to reach the
    // normal working state (focus on canvas/body) where Space pans.
    if (opts.space) {
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur?.());
      await page.keyboard.down('Space');
    }
    await page.mouse.move(canvasBox.x + fromLx, canvasBox.y + fromLy);
    await page.mouse.down({ button: opts.button ?? 'left' });
    await page.mouse.move(canvasBox.x + toLx, canvasBox.y + toLy, { steps: 6 });
    await page.mouse.up({ button: opts.button ?? 'left' });
    if (opts.space) await page.keyboard.up('Space');
    if (opts.ctrl) await page.keyboard.up('Control');
    await page.waitForTimeout(120);
  }

  it('Ctrl+Left pans while a tool (Place Point) is active', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('place-point');
    const before = await viewOffset();
    await dragButton(300, 300, 380, 360, { ctrl: true });
    const after = await viewOffset();
    expect(after).not.toEqual(before);
    // and no point was placed by the pan gesture
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(0);
  });

  it('the middle button pans while a tool is active', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('place-point');
    const before = await viewOffset();
    await dragButton(300, 300, 380, 360, { button: 'middle' });
    const after = await viewOffset();
    expect(after).not.toEqual(before);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(0);
  });

  it('a plain left-drag in a tool mode neither pans nor places a point', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('place-point');
    const before = await viewOffset();
    await dragButton(300, 300, 380, 360); // plain left, clearly a drag
    const after = await viewOffset();
    expect(after).toEqual(before); // pan moved to Ctrl+Left / middle
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(0);
  });

  it('Space+Left pans while a tool (Place Point) is active, placing no point', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('place-point');
    const before = await viewOffset();
    await dragButton(300, 300, 380, 360, { space: true });
    const after = await viewOffset();
    expect(after).not.toEqual(before);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(0);
  });

  it('a Space+Left drag starting on a marker pans without moving the point', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('place-point');
    await clickAt(250, 175); // point at (5, 5)
    await expectRow([5, 5]);
    const before = await viewOffset();
    await dragButton(250, 175, 330, 235, { space: true });
    const after = await viewOffset();
    expect(after).not.toEqual(before); // panned
    await expectRow([5, 5]); // Space+Left cancels the marker drag in favour of the pan
  });

  it('Space is not stolen from a focused text field (the reverted-bug regression)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard(); // ends on Place points; series-name field is present
    const name = page.getByTestId('series-name');
    await name.fill('');
    await name.focus();
    await page.keyboard.type('a b'); // the space must reach the field, not arm a pan
    expect(await name.inputValue()).toBe('a b');
  });

  it('Space does NOT arm a pan while a control (a focused button) has focus (audit B1/C4)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    // Focus a real button (the Data extraction rail tool) and keep it focused: Space
    // is that button's activation key, so a Space+Left drag must NOT pan.
    await page.getByTestId('mode-data-extraction').focus();
    const before = await viewOffset();
    await refreshCanvasBox();
    await page.keyboard.down('Space'); // no blur -- button stays focused
    await page.mouse.move(canvasBox.x + 300, canvasBox.y + 300);
    await page.mouse.down();
    await page.mouse.move(canvasBox.x + 380, canvasBox.y + 360, { steps: 6 });
    await page.mouse.up();
    await page.keyboard.up('Space');
    await page.waitForTimeout(120);
    expect(await viewOffset()).toEqual(before); // did not pan
  });

  it('right-clicking a data point offers Delete point, which removes it', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('place-point');
    await clickAt(250, 175); // one point
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(1);
    await refreshCanvasBox();
    await page.mouse.click(canvasBox.x + 250, canvasBox.y + 175, { button: 'right' });
    await page.getByTestId('ctx-delete-point').waitFor({ state: 'visible' });
    await page.getByTestId('ctx-delete-point').click();
    await page.waitForTimeout(100);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(0);
  });

  it('right-clicking empty canvas offers view actions (Fit to view / Reset zoom)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await refreshCanvasBox();
    // Empty canvas, clear of the calibration handles and of the cards along
    // the top (the folded calibration and legend cards).
    await page.mouse.click(canvasBox.x + 550, canvasBox.y + 230, { button: 'right' });
    await page.getByTestId('ctx-fit-view').waitFor({ state: 'visible' });
    expect(await page.getByTestId('ctx-reset-zoom').isVisible()).toBe(true);
    await page.getByTestId('ctx-reset-zoom').click();
    await page.waitForTimeout(100);
    expect(await textOf('view-state')).toMatch(/scale: 1\.000/);
  });

  it('a middle-drag starting on a marker pans the view without moving the point', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('place-point');
    await clickAt(250, 175); // point at (5, 5)
    await expectRow([5, 5]);
    const before = await viewOffset();
    await dragButton(250, 175, 330, 235, { button: 'middle' });
    const after = await viewOffset();
    expect(after).not.toEqual(before); // panned
    await expectRow([5, 5]); // the point did not move (middle never drags a marker)
  });

  it('a Ctrl+Left drag starting on a marker pans without moving the point', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('place-point');
    await clickAt(250, 175); // point at (5, 5)
    await expectRow([5, 5]);
    const before = await viewOffset();
    await dragButton(250, 175, 330, 235, { ctrl: true });
    const after = await viewOffset();
    expect(after).not.toEqual(before); // panned
    await expectRow([5, 5]); // the marker drag was cancelled in favour of the pan
  });

  it('right-clicking a data point offers Edit value, which opens its inline editor', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('place-point');
    await clickAt(250, 175); // point 0 at (5, 5)
    await refreshCanvasBox();
    await page.mouse.click(canvasBox.x + 250, canvasBox.y + 175, { button: 'right' });
    await page.getByTestId('ctx-edit-value').click();
    // The sidebar X cell for point 0 is now an editable input (checkpoint 39) and
    // keeps focus (the menu's focus-restore is disabled so it isn't blurred shut).
    await page.getByTestId('data-edit-x-0').waitFor({ state: 'visible' });
    // ⚑ F23: the editor opens with the WHOLE value, not `5.000` - a seed rounded
    // for display is a different number to commit than the one double-clicked.
    expect(Number(await page.getByTestId('data-edit-x-0').inputValue())).toBeCloseTo(5, 6);
  });

  it('right-clicking a measurement offers Delete measurement', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await enterMeasureMode();
    await page.waitForTimeout(200);
    await clickAt(460, 300); // slope endpoint A
    await clickAt(660, 180); // slope endpoint B -> one measurement
    expect(await page.locator('[data-testid^="measure-row-"]').count()).toBe(1);
    await refreshCanvasBox();
    await page.mouse.click(canvasBox.x + 460, canvasBox.y + 300, { button: 'right' }); // on endpoint A
    await page.getByTestId('ctx-delete-measurement').click();
    await page.waitForTimeout(100);
    expect(await page.locator('[data-testid^="measure-row-"]').count()).toBe(0);
  });
});

// Keyboard zoom lives on the native Electron View-menu accelerators
// (CmdOrCtrl+Equal/-/0/1 -> menu:zoom-*, electron-menu.cjs, wired to the canvas in
// ImageCanvas). Those fire OS-native and are NOT reachable via Playwright/CDP key
// dispatch, so they can't be e2e'd here (v1.0 audit test-gap #1, accepted). What IS
// testable, and matters, is the renderer's rule that primary-modified keys defer to
// the menu and must NEVER fall through to the bare-digit tool shortcuts -- otherwise
// Ctrl+1 (the menu's "Actual Size") would also switch tools and Ctrl+3 would delete
// a point (audit finding C1).
describe('Workspace: primary-modified keys defer to the native menu', () => {
  it('Ctrl+3 does not delete a point and Ctrl+1 does not switch tools', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard(); // ends on Place points
    await clickAt(250, 175); // one point
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(1);
    // Bare '3' would delete the active point; Ctrl+3 must NOT (it is the menu's).
    await page.keyboard.press('Control+3');
    await page.waitForTimeout(80);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(1);
    // Bare '1' would open Edit image; Ctrl+1 (menu "Actual Size") must NOT switch tools.
    await page.keyboard.press('Control+1');
    await page.waitForTimeout(80);
    expect(await page.getByTestId('extract-tool-place-point').getAttribute('aria-pressed')).toBe('true');
    expect(await page.getByTestId('mode-image-edit').getAttribute('aria-pressed')).toBe('false');
  });
});

describe('Workspace: drag-and-drop / paste image (checkpoint 45)', () => {
  const sampleBase64 = () => fs.readFileSync(SAMPLE_IMAGE).toString('base64');

  it('loads an image dropped onto the canvas', async () => {
    // Deliberately not resetWorkspace() -- that opens via the native dialog;
    // this exercises the drop path from the app's fresh (no-image) state.
    expect(await page.getByTestId('zoom-controls-button').isDisabled()).toBe(true);

    const dt = await page.evaluateHandle((b64) => {
      const arr = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
      const file = new File([arr], 'dropped.png', { type: 'image/png' });
      const data = new DataTransfer();
      data.items.add(file);
      return data;
    }, sampleBase64());
    await page.dispatchEvent('[data-testid="canvas-container"]', 'drop', { dataTransfer: dt });

    await waitForImageFitted();
    // The image loaded: the top-bar zoom control (disabled with no image) is
    // now enabled via ImageCanvas's onStatusChange.
    expect(await page.getByTestId('zoom-controls-button').isDisabled()).toBe(false);
  });

  it('loads an image pasted from the clipboard (Ctrl+V)', async () => {
    expect(await page.getByTestId('zoom-controls-button').isDisabled()).toBe(true);

    await page.evaluate((b64) => {
      const arr = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
      const file = new File([arr], 'pasted.png', { type: 'image/png' });
      const data = new DataTransfer();
      data.items.add(file);
      window.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true }));
    }, sampleBase64());

    await waitForImageFitted();
    expect(await page.getByTestId('zoom-controls-button').isDisabled()).toBe(false);
  });
});

describe('Workspace: categorical line (checkpoint 101)', () => {
  it('calibrates value-only, captures points, and exports Position + Value', async () => {
    await resetWorkspace('categorical');
    // ⚑⚑ TWO clicks on the VALUE (Y) axis, and no X VALUE is ever typed - that is
    // still the whole point: "X is not numeric", so there is no X coordinate to
    // enter. What the walk DOES ask for since v2.3 is where the category axis
    // RUNS, which is geometry rather than a number: two clicks and a count.
    await markDataArea(100, 100, 500, 300); // the card asks for the data area first (v2.7)
    await clickAt(100, 250);
    await confirmValue('0');
    await clickAt(100, 100);
    await confirmValue('100');
    await clickCategoryTicks([100, 300], [500, 300], 4);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);

    // Place points at different x positions (out of order).
    await pickTool('place-point'); // Calibrate picks no tool (David, 2026-11-01)
    await clickAt(350, 200);
    await clickAt(200, 150);

    const csvPath = path.join(os.tmpdir(), `plottracer-e2e-cat-${Date.now()}-${Math.random().toString(36).slice(2)}.csv`);
    await app.evaluate(({ dialog }, p) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: p });
    }, csvPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-csv').click();
    await page.waitForTimeout(300);
    const lines = fs.readFileSync(csvPath, 'utf8').trim().split('\n');
    expect(lines[0]).toMatch(/Position/);
    expect(lines[0]).toMatch(/Value/);
    expect(lines.length).toBe(3); // header + 2 points
    // ⚑⚑ POSITION IS THE BAND, not a rank among this series' own points (v2.3).
    // The walk marked the category axis 100..500 with four categories, so the
    // bands are 100-200, 200-300, 300-400, 400-500 and these two readings fall
    // in the second and the third. That is the whole A2 fix: an unmarked
    // chart's `Position` was capture order wearing a coordinate's clothes.
    const cols = lines[0]!.split(',');
    const posCol = cols.indexOf('Position');
    const positions = lines.slice(1).map((l) => Number(l.split(',')[posCol]));
    expect(positions.sort()).toEqual([2, 3]);
    fs.unlinkSync(csvPath);
  });
});

describe('Workspace: capture figure (checkpoint 102)', () => {
  it('gates calibration on capture, then captures the framed figure', async () => {
    await resetWorkspace('xy', { capture: false }); // don't auto-capture: test the flow
    // The capture affordance is offered before calibration -- on the calibration
    // card as the "Capture figure first" prompt (v0.8: the card is the capture
    // step until captured, then becomes the calibration card).
    expect(await page.getByTestId('capture-figure').count()).toBe(1);

    // Mandatory (checkpoint 103): calibration is gated on capture. In v0.8 the
    // gate is the Calibrate tool being DISABLED pre-capture (the rail is a
    // toolbox, not a catch-all) -- a stronger, on-screen guarantee than the old
    // runtime "capture first" refusal, and the refusal path is now unreachable
    // because the only enabled pre-capture tool is Pan.
    expect(await page.getByTestId('mode-calibrate').isDisabled()).toBe(true);

    // Capture (confirm auto-accepted). The whole fitted image IS the figure, so
    // this is a no-op crop: it establishes the figure-of-record without cropping.
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(200);
    expect(await page.getByTestId('capture-figure').count()).toBe(0); // captured -> button gone
    expect(await page.getByTestId('mode-calibrate').isDisabled()).toBe(false); // now enabled

    // Now calibration proceeds.
    await page.getByTestId('mode-calibrate').click();
    await calibrateXYStandard();
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);
  });
});

describe('Workspace: supported-format guidance (checkpoint 65)', () => {
  const sampleBase64 = () => fs.readFileSync(SAMPLE_IMAGE).toString('base64');

  it('shows a first-run empty state naming the supported formats, then hides it once an image loads', async () => {
    // Fresh no-image state: the empty-state guidance is visible and names the
    // exact formats that actually load.
    await page.getByTestId('empty-state').waitFor({ state: 'visible' });
    const text = await page.getByTestId('empty-state').textContent();
    expect(text).toMatch(/PNG, JPG, GIF, BMP, WEBP, SVG/);
    expect(await page.getByTestId('empty-state-open').isVisible()).toBe(true);

    // Dropping a real image loads it and the empty state disappears.
    const dt = await page.evaluateHandle((b64) => {
      const arr = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
      const file = new File([arr], 'dropped.png', { type: 'image/png' });
      const data = new DataTransfer();
      data.items.add(file);
      return data;
    }, sampleBase64());
    await page.dispatchEvent('[data-testid="canvas-container"]', 'drop', { dataTransfer: dt });
    await waitForImageFitted();
    expect(await page.getByTestId('empty-state').count()).toBe(0);
  });

  it('surfaces a clear error (not a silent no-op) when an unsupported file is dropped', async () => {
    await page.getByTestId('empty-state').waitFor({ state: 'visible' });

    // A non-image, non-paged-document file (PDF and TIFF are both supported now --
    // B7). It reaches loadImageFile via the drop handler's files[0] fallback and is
    // refused by name rather than silently ignored.
    const dt = await page.evaluateHandle(() => {
      const file = new File([new Uint8Array([0x00, 0x01, 0x02, 0x03])], 'notes.bin', { type: 'application/octet-stream' });
      const data = new DataTransfer();
      data.items.add(file);
      return data;
    });
    await page.dispatchEvent('[data-testid="canvas-container"]', 'drop', { dataTransfer: dt });

    await page.getByTestId('open-error').waitFor({ state: 'visible' });
    const err = await page.getByTestId('open-error').textContent();
    expect(err).toMatch(/notes\.bin/);
    expect(err).toMatch(/PlotTracer reads/); // names the supported formats (which now include TIFF)
    // The canvas stays empty (no image was loaded) and still guides the user.
    expect(await page.getByTestId('empty-state').isVisible()).toBe(true);
  });
});

describe('Workspace: Help / examples (checkpoint 46)', () => {
  it('the Help ▸ About shows the app version (asked 2026-07-19)', async () => {
    // You should be able to tell which build you are running from inside the app,
    // not just the installer. The version is injected at build time from
    // package.json (ui/vite.config.ts __APP_VERSION__).
    await page.getByTestId('help-trigger').click();
    const version = await page.getByTestId('app-version').textContent();
    expect(version).toMatch(/^v\d+\.\d+\.\d+/);
  });

  it('the Help dropdown lists example graphs; opening one loads its image and matching graph type', async () => {
    // Fresh state (no resetWorkspace): the zoom control is disabled with no image.
    expect(await page.getByTestId('zoom-controls-button').isDisabled()).toBe(true);

    await page.getByTestId('help-trigger').click();
    await page.getByTestId('example-polar').waitFor({ state: 'visible' });
    // All bundled examples are listed. 22: XY, XY-multi, scatter, dash-styles,
    // error-bar, histogram, bar, bar-grouped, bar-stacked, bar-floating,
    // categorical, box-plot, polar, spider, the four pies (plain, exploded,
    // donut, tilted), ternary, map, CCR, multi-page PDF.
    //
    // ⚑ Four pies rather than one, and that is the point of the type rather
    // than padding: a pie's hard cases are not variations on the plain one.
    // The donut has no centre to click, the exploded slice does not share
    // the centre it does have, and the tilted one is a circle only under an
    // affine map. One example would show that pie "works" while leaving
    // three of its four shapes untried. Same reasoning gave Bar three more
    // (v2.0, 2026-07-30): grouped, stacked and floating are each a distinct
    // capture shape, not a variation on the plain single-series case.
    //
    // ⚑ And error bars got a SECOND one (2026-08-03): the ± SD figure is
    // symmetric, so a mirrored lower cap happens to land right and the
    // workflow's one real trap never shows. The asymmetric 95% CI figure is the
    // only way to see that an untouched cap reports a symmetry the figure never
    // drew. Same reasoning as the pies -- one example can show a capability
    // "works" while leaving the case it exists for untried.
    //
    // ⚑ A count is a real assertion here, not bookkeeping: an example that ships
    // without its Help entry is invisible, which is how a graph type ends up with
    // no way in for anyone who did not build it.
    // 24 -> 26 with v2.2's heatmaps, then 27: a heatmap's two axes are each
    // independently a CATEGORY or a VALUE, and there is now one example per
    // case, because a figure cannot demonstrate a combination it does not have.
    // The weld figure is value × value with unequal cells and no drawn borders;
    // the IC50 figure is category × category, named compounds against named cell
    // lines, with printed rules and a LOG key; the timecourse is the MIXED case,
    // named treatments against real time, so its two axes are captured by
    // opposite means in one figure. The first two shipped as value × value only
    // until David read the calibration card and said so.
    // 27 -> 28 with v2.4's hatched bar chart. It is here to be practised on: a
    // hatch parts a bar's fill into fragments, and no other example ships a
    // figure where that happens, so without it the join has nothing a person
    // can try it against. ⚑ This count is why the example's Help entry exists
    // at all - it was added without updating this number, and the board caught
    // it before the tag rather than a user finding an invisible example.
    // 28 -> 29 with the candlestick's trading week. ⚑ AND IT CAUGHT THAT ONE
    // TOO, in the other direction: the figure and its `.truth.json` had been
    // committed for two commits with no entry in `examples.ts`, so the one type
    // whose card you could pick had nothing to open. This assertion is the
    // reason a silent example cannot survive a board run.
    // 29 -> 30 with v2.6's contour plot (potential-energy surface) - the new
    // Contour type's only figure, so without it the card opens nothing.
    expect(await page.locator('[data-testid^="example-"]').count()).toBe(30);

    await page.getByTestId('example-polar').click();
    await waitForImageFitted();
    // The example's image loaded (zoom now enabled) and its graph type was
    // pre-selected.
    expect(await page.getByTestId('zoom-controls-button').isDisabled()).toBe(false);
    expect(await page.getByTestId('axes-type-trigger').textContent()).toContain('Polar');
  });

  it('the Line (categorical X) example loads and pre-selects its type (checkpoint 107)', async () => {
    // David: the categorical type needed an example so a first-time user can see
    // what it means. Verify the new entry wires to the right graph type. The
    // type's own picker LABEL was shortened to plain "Line" 2026-07-30 (the
    // parenthetical moved to the icon); the example's own name still says
    // "(categorical X)" since that's teaching content, not the type's label.
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('example-categorical').waitFor({ state: 'visible' });
    await page.getByTestId('example-categorical').click();
    await waitForImageFitted();
    expect(await page.getByTestId('zoom-controls-button').isDisabled()).toBe(false);
    expect(await page.getByTestId('axes-type-trigger').textContent()).toContain('Line');
  });

  it('the multi-page PDF example opens as a PDF with the page flipper (checkpoint 114)', async () => {
    // Unlike the image examples, this one opens through the pdf.js path so the
    // user can exercise the multi-figure flow directly. The deterministic
    // "PDF opened" signal is the retained-source button (waitForImageFitted can
    // resolve on a stale image -- ckpt 104's lesson).
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('example-multipage-pdf').waitFor({ state: 'visible' });
    await page.getByTestId('example-multipage-pdf').click();
    await page.getByTestId('extract-another-figure').waitFor({ state: 'visible' });
    expect(await textOf('pdf-page-label')).toMatch(/Page 1 \/ 3/); // 3 figures, one per page
    expect(await page.getByTestId('source-pdf-bundled').count()).toBe(1); // source retained
  });
});

describe('Workspace: calibration & safety UX (checkpoint 37)', () => {
  it('reusing a placed pixel pre-fills the new value with the reused point\'s value', async () => {
    await resetWorkspace('xy');
    await declineCommonOrigin();
    await markDataArea(100, 100, 400, 250); // the card asks for the data area first (v2.7)
    await clickAt(100, 250);
    await confirmValue('7'); // X1 = 7
    await clickAt(400, 250);
    await confirmValue('10'); // X2

    // At the Y1 step, reuse X1's pixel: the value box should default to X1's
    // own value (7), since a reused pixel is the same physical point.
    await page.getByTestId('reuse-x1').click();
    await page.locator('[data-testid="data-value-input"]').waitFor({ state: 'visible' });
    expect(await page.locator('[data-testid="data-value-input"]').inputValue()).toBe('7');
  });

  it('a data point can be dropped on the origin even though a calibration handle sits there', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard(); // X1/Y1 share the origin pixel (100,250)
    await pickTool('place-point');

    // Clicking the origin -- directly on top of the X1/Y1 handles -- must place
    // a data point (0,0), not get swallowed by the handle (handles are inert
    // outside Calibrate mode now).
    await clickAt(100, 250);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(1);
    await expectRow([0, 0]);
  });

  it('⚑⚑ CANCELLING an export does not mark the work saved (audit F8)', async () => {
    // ⚠️⚠️ SILENT WORK LOSS. `exportData` called `markClean()` unconditionally
    // after `saveFile`, which returns null when the user presses Escape in the
    // OS dialog. So: Export, change your mind, and the document is marked clean
    // with nothing written anywhere. Close the app and the unsaved-work guard
    // stays quiet, because it has been told there is nothing to lose.
    //
    // ⚑ `saveProject` has gated this correctly since the v2.0 round-2 audit -
    // *"only a real write clears the unsaved flag"* - and the export path beside
    // it never got the same fix. One rule, two callers, one of them not using it.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('place-point');
    await clickAt(250, 175); // definitely unsaved work

    // The user opens Export, picks CSV, and then CANCELS the save dialog.
    await app.evaluate(({ dialog }) => {
      // ⚑ `filePath: ''` rather than undefined: Electron types it as a string,
      // and `canceled` is what the main process actually branches on.
      dialog.showSaveDialog = async () => ({ canceled: true, filePath: '' });
    });
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-csv').click();
    await page.waitForTimeout(500);

    // The work is still unsaved, so a destructive action must still warn.
    dialogMessages = [];
    await page.getByTestId('axes-type-trigger').click();
    await page.getByTestId('axes-option-bar').click();
    expect(dialogMessages.some((m) => /unsaved work/i.test(m))).toBe(true);
  }, 60000);

  it('warns before discarding unsaved work when the axes type is changed', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard(); // now dirty (calibration committed)
    await pickTool('place-point');
    await clickAt(250, 175); // a data point, definitely unsaved work

    dialogMessages = [];
    await page.getByTestId('axes-type-trigger').click();
    await page.getByTestId('axes-option-bar').click();
    // The confirm() fired (auto-accepted by the harness), and the switch went
    // through once accepted.
    expect(dialogMessages.some((m) => /unsaved work/i.test(m))).toBe(true);
    expect(await page.getByTestId('axes-type-trigger').textContent()).toContain('Bar');
  });

  it('grid-removal eyedropper: shows a hint, then samples a color from the image', async () => {
    await resetWorkspace('xy');
    await page.getByTestId('grid-removal-trigger').click();
    await page.getByTestId('grid-removal-eyedropper').click();
    // Panel closes, an on-canvas hint appears. Wait for the Popover (and its
    // invisible click-capturing backdrop) to fully detach before clicking the
    // canvas, or the sampling click lands on the closing backdrop instead.
    await page.getByTestId('eyedropper-hint').waitFor({ state: 'visible' });
    await page.getByTestId('grid-removal-panel').waitFor({ state: 'detached' });

    // Clicking the image samples that pixel's color and dismisses the hint. ⚑ The eyedropper's click wins over the
    // calibration card's data-area drag (v2.7): it was swallowed by it, found by this test.
    await clickAt(300, 150);
    expect(await page.getByTestId('eyedropper-hint').count()).toBe(0);
    // The sampled color is now shown in the (reopened) panel's hex field.
    await page.getByTestId('grid-removal-trigger').click();
    expect(await page.getByTestId('grid-removal-color').inputValue()).toMatch(/^#[0-9a-fA-F]{6}$/);
  });

  it('series eyedropper: takes the series colour from the image (checkpoint 90)', async () => {
    // The user's actual want: match a series to the colour the FIGURE draws it
    // in, via the same safe on-canvas sampler as Grid Removal -- NOT the native
    // screen-picker that crashed. One mechanism, routed by target.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.getByTestId('series-color-button').click(); // open the colour popover
    const before = await page.getByTestId('series-color').inputValue();

    // The eyedropper closes the popover (so the sampling click lands on the
    // image, not the backdrop) and arms the sampler.
    await page.getByTestId('series-eyedropper').click();
    await page.getByTestId('eyedropper-hint').waitFor({ state: 'visible' });
    // Wait for the Popover (and its invisible click-capturing backdrop) to fully
    // detach before the sampling click, or it lands on the closing backdrop
    // instead of the image (same guard the grid-removal eyedropper test uses).
    await page.getByTestId('series-color-menu').waitFor({ state: 'detached' });
    // Sample a spot on the figure with a definite colour.
    await clickAt(300, 150);
    expect(await page.getByTestId('eyedropper-hint').count()).toBe(0);

    // Reopen the popover to read the result: the active series' colour is now
    // whatever that pixel was -- a full hex, and different from the default.
    await page.getByTestId('series-color-button').click();
    const after = await page.getByTestId('series-color').inputValue();
    expect(after).toMatch(/^#[0-9a-fA-F]{6}$/);
    expect(after).not.toBe(before);
  });

  it('the Help dropdown closes when an example is selected', async () => {
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('example-xy').waitFor({ state: 'visible' });
    await page.getByTestId('example-xy').click();
    // Choosing an example both loads it and dismisses the dropdown (it used to
    // stay open, obscuring the canvas). Wait for the Popover to leave the DOM
    // (MUI keeps it briefly during the close transition).
    await page.getByTestId('help-panel').waitFor({ state: 'detached' });
    await waitForImageFitted();
  });

  it('offers the 4-series multi-series example and loads it as an XY chart', async () => {
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('example-xy-multi').waitFor({ state: 'visible' });
    expect(await page.getByTestId('example-xy-multi').textContent()).toContain('Multiseries');
    await page.getByTestId('example-xy-multi').click();
    await page.getByTestId('help-panel').waitFor({ state: 'detached' });
    await waitForImageFitted();
    expect(await textOf('axes-type-trigger')).toContain('XY');
  });

  it('the canvas cursor is a crosshair while placing points, a grab hand only when panning', async () => {
    await resetWorkspace('xy');
    // The inline cursor lives on the Konva stage wrapper div (not the base
    // image canvas), so read it off whichever div carries a cursor style.
    const cursor = () =>
      page.evaluate(() => {
        const d = [...document.querySelectorAll('div')].find((el) =>
          /cursor:\s*(crosshair|grab|grabbing)/.test(el.getAttribute('style') || '')
        );
        return (d?.getAttribute('style')?.match(/cursor:\s*(\w+)/) || [])[1] ?? null;
      });
    await page.getByTestId('mode-calibrate').click();
    expect(await cursor()).toBe('crosshair');
    await page.getByTestId('mode-pan').click();
    expect(await cursor()).toBe('grab');
  });

  // The Measure tool (a ruler in the left rail) folds out the Measure card --
  // the image-measurement UI (Distance/Angle/Area/Slope + recorded list). Canvas
  // measuring isn't wired yet; this covers the rail-icon toggle + fold-out shell.
  describe('Measure card', () => {
    it('folds the card out from the rail ruler and toggles it closed again', async () => {
      await resetWorkspace('xy');
      // Tool 5, not gated on calibration (Set-scale works on any image).
      expect(await page.getByTestId('mode-measure').isVisible()).toBe(true);
      // Hidden until the ruler is pressed.
      expect(await page.getByTestId('measure-card').count()).toBe(0);

      await page.getByTestId('mode-measure').click();
      expect(await page.getByTestId('measure-card').isVisible()).toBe(true);
      expect(await page.getByTestId('measure-tool-slope').isVisible()).toBe(true);
      // Uncalibrated → no chart reference yet (the ref now lives in the output
      // panel's Measurements section, v1.1 step 2).
      // ⚑ Slope is the tool that is armed here, so the line must name SLOPE's
      // requirement (F32). It used to say "Pixels (set a scale or calibrate)" -
      // one line for two different situations, each told one remedy that works
      // and one that does not: a scale cannot answer a slope, and calibrating
      // the axes cannot answer a length. The old assertion, `/Pixels|set a
      // scale/i`, passed on either half and so could not tell them apart.
      expect(await page.getByTestId('measure-ref').textContent()).toMatch(/slope reads against calibrated XY axes/i);

      // Pressing it again closes the card (press-again-to-close toggle).
      await page.getByTestId('mode-measure').click();
      await page.getByTestId('measure-card').waitFor({ state: 'detached' });
      expect(await page.getByTestId('measure-card').count()).toBe(0);
    });

    it('measures a slope in data units after calibration and records it', async () => {
      await resetWorkspace('xy');
      // Same calibration the other XY tests use: X 100->400 px = 0->10,
      // Y 250->100 px = 0->10, so a click at local (lx,ly) maps to data
      // x=(lx-100)/30, y=(250-ly)/15.
      await calibrateXYStandard();
      await page.getByTestId('mode-measure').click();
      // Slope is the default tool. Two points: (160,220)->data (2,2) and
      // (340,130)->data (8,8), so the secant slope is exactly (8-2)/(8-2)=1.
      await clickAt(350, 250);
      await clickAt(450, 200);
      const rows = await page.locator('[data-testid^="measure-row-"]').allTextContents();
      expect(rows.length).toBe(1);
      expect(rows[0]).toMatch(/slope\s*1\b/);
      // Deleting it empties the recorded list.
      await page.locator('[data-testid^="measure-row-"] button[title="Delete"]').click();
      expect(await page.locator('[data-testid^="measure-row-"]').count()).toBe(0);
    });

    it('a measure click snaps to a data point and never moves or deletes it (v1.1)', async () => {
      await resetWorkspace('xy');
      await calibrateXYStandard(); // ends on Place points
      await clickAt(250, 175); // a data point at (5,5)
      const before = await page.getByTestId('point-row-0').innerText();

      await page.getByTestId('mode-measure').click();
      await page.getByTestId('measure-tool-distance').click();
      // Click ~on the data point: in Measure mode the marker is inert, so the
      // click PLACES a measurement vertex (snapped to the point) instead of being
      // eaten by the marker's own select/drag (which used to move the point).
      await clickAt(252, 177);
      await clickAt(400, 100); // second vertex -> records the distance
      await page.waitForTimeout(50);
      expect(await page.locator('[data-testid^="measure-row-"]').count()).toBe(1);

      // Back in Place Point, the data point is untouched: still one, same value.
      await pickTool('place-point');
      expect(await page.locator('[data-testid^="point-row-"]').count()).toBe(1);
      expect(await page.getByTestId('point-row-0').innerText()).toBe(before);
    });

    it('sets a px→unit scale and measures a distance in real units (no calibration needed)', async () => {
      await resetWorkspace('xy');
      await page.getByTestId('mode-measure').click();

      // Set scale: two points, declare that span is 100 mm.
      await page.getByTestId('measure-set-scale').click();
      await clickAt(350, 200);
      await clickAt(450, 200);
      await page.getByTestId('set-scale-value').fill('100');
      await page.getByTestId('set-scale-unit').fill('mm');
      await page.getByTestId('set-scale-confirm').click();

      // With the Distance tool, the ref bar reflects the scale.
      await page.getByTestId('measure-tool-distance').click();
      expect(await page.getByTestId('measure-ref').textContent()).toMatch(/Scale:\s*1 px/);

      // Measuring the SAME segment must read back exactly the declared 100 mm,
      // whatever the on-screen pixel length happens to be.
      await clickAt(350, 200);
      await clickAt(450, 200);
      const rows = await page.locator('[data-testid^="measure-row-"]').allTextContents();
      expect(rows.length).toBe(1);
      expect(rows[0]).toMatch(/100\s*mm/);
    });

    it('measures a right angle as 90°', async () => {
      await resetWorkspace('xy');
      await page.getByTestId('mode-measure').click();
      await page.getByTestId('measure-tool-angle').click();
      // vertex, then +x arm, then -y arm → a right angle (scale-invariant).
      await clickAt(300, 300);
      await clickAt(500, 300);
      await clickAt(300, 100);
      const rows = await page.locator('[data-testid^="measure-row-"]').allTextContents();
      expect(rows.length).toBe(1);
      expect(rows[0]).toMatch(/^90°/);
    });

    it('closes a polygon area, gated on 3+ points', async () => {
      await resetWorkspace('xy');
      await page.getByTestId('mode-measure').click();
      await page.getByTestId('measure-tool-area').click();
      await clickAt(350, 200);
      await clickAt(400, 200);
      // Two points: Finish is disabled (need at least 3).
      expect(await page.getByTestId('area-finish').isDisabled()).toBe(true);
      await clickAt(400, 400);
      expect(await page.getByTestId('area-finish').isDisabled()).toBe(false);
      await page.getByTestId('area-finish').click();
      const rows = await page.locator('[data-testid^="measure-row-"]').allTextContents();
      expect(rows.length).toBe(1);
      expect(rows[0]).toMatch(/px²/);
    });

    it('undo/redo covers a recorded measurement (checkpoint 56)', async () => {
      await resetWorkspace('xy');
      await page.getByTestId('mode-measure').click();
      // A distance needs no calibration, so this exercises measurement undo
      // independent of the session's own calibration undo.
      await page.getByTestId('measure-set-scale').click();
      await clickAt(350, 200);
      await clickAt(450, 200);
      await page.getByTestId('set-scale-value').fill('100');
      await page.getByTestId('set-scale-confirm').click();
      await page.getByTestId('measure-tool-distance').click();
      await clickAt(350, 200);
      await clickAt(450, 200);
      expect(await page.locator('[data-testid^="measure-row-"]').count()).toBe(1);

      await page.getByTestId('undo').click();
      expect(await page.locator('[data-testid^="measure-row-"]').count()).toBe(0);
      await page.getByTestId('redo').click();
      expect(await page.locator('[data-testid^="measure-row-"]').count()).toBe(1);
    });
  });
});

describe('Workspace: active point selection + delete (checkpoint 58)', () => {
  it('clicks a data point to select it, then Del deletes just that one', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // point 1: (5, 5)
    await clickAt(300, 150); // point 2: (~6.67, ~6.67)
    await clickAt(350, 130); // point 3: (~8.33, ~8)
    expect(await page.locator('[data-testid^="point-row-"]').count()).toBe(3);

    // Click the middle marker to make it the active point, then Del deletes it.
    await clickAt(300, 150);
    await page.keyboard.press('Delete');
    await page.waitForTimeout(100);

    // Only the middle point is gone -- the 1st and 3rd remain (not the last).
    const rows: number[][] = [];
    for (const r of await page.locator('[data-testid^="point-row-"]').all()) {
      const cells = await r.locator('td').allInnerTexts();
      rows.push(cells.slice(1).map((c) => c.trim()).filter(Boolean).map(Number));
    }
    expect(rows.length).toBe(2);
    expect(rows[0]![0]).toBeCloseTo(5, 2);
    expect(rows[1]![0]).toBeCloseTo(8.333, 2);
  });

  it('Del peels off the newest (auto-selected) point when nothing was clicked', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // (5, 5)
    await clickAt(400, 100); // (10, 10) -- last, auto-selected
    await page.keyboard.press('Delete');
    await page.waitForTimeout(100);
    const rows = await page.locator('[data-testid^="point-row-"]').all();
    expect(rows.length).toBe(1);
    const cells = await rows[0]!.locator('td').allInnerTexts();
    expect(cells.slice(1).map((c) => c.trim()).filter(Boolean).map(Number)).toEqual([5, 5]);
  });
});

describe('Workspace: Select tool (marquee range-select + bulk delete)', () => {
  // Places 4 data points, then drags a box around a subset in Select mode and
  // deletes them in one Del. The Select tool subsumes the old delete-active
  // button: a click selects the nearest, a drag box-selects a range, Del removes
  // the whole selection, and it NEVER selects calibration handles (David).
  async function placeFourPoints() {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    // Well clear of the calibration handles at (100,250)/(400,250)/(100,100).
    await clickAt(200, 200);
    await clickAt(250, 180);
    await clickAt(320, 300);
    await clickAt(360, 320);
    expect(await page.locator('[data-testid^="point-row-"]').count()).toBe(4);
  }

  async function marquee(fromLx: number, fromLy: number, toLx: number, toLy: number) {
    await page.mouse.move(canvasBox.x + fromLx, canvasBox.y + fromLy);
    await page.mouse.down();
    await page.mouse.move(canvasBox.x + toLx, canvasBox.y + toLy, { steps: 6 });
    await page.mouse.up();
    await page.waitForTimeout(50);
  }

  it('box-selects a range of points and Del removes exactly them', async () => {
    await placeFourPoints();
    await page.getByTestId('mode-select').click();

    // A box around the first two points (200,200) and (250,180) only.
    await marquee(170, 150, 285, 230);
    expect(await textOf('tips-bar')).toMatch(/2 points selected/);

    await page.keyboard.press('Delete');
    await page.waitForTimeout(100);

    // The two bottom-right points survive; the boxed pair is gone.
    const rows: number[][] = [];
    for (const r of await page.locator('[data-testid^="point-row-"]').all()) {
      const cells = await r.locator('td').allInnerTexts();
      rows.push(cells.slice(1).map((c) => c.trim()).filter(Boolean).map(Number));
    }
    expect(rows.length).toBe(2);
  });

  it('a marquee over the whole canvas never selects calibration handles', async () => {
    await placeFourPoints();
    await page.getByTestId('mode-select').click();

    // A box spanning every data point AND all three calibration handles. If
    // handles were selectable the count would exceed 4 -- it must stay 4.
    await marquee(70, 70, 420, 340);
    expect(await textOf('tips-bar')).toMatch(/4 points selected/);
  });

  it('single-click selects the nearest point; Esc clears the selection', async () => {
    await placeFourPoints();
    await page.getByTestId('mode-select').click();

    await clickAt(200, 200);
    expect(await textOf('tips-bar')).toMatch(/1 point selected/);

    await page.keyboard.press('Escape');
    await page.waitForTimeout(50);
    // On XY the tip also says a click on a line picks it (v2.6); both name the point click.
    expect(await textOf('tips-bar')).toMatch(/click a point/i);
  });

  it('switching the active series clears a marquee selection (no cross-series delete)', async () => {
    // Release-gate audit finding (rc.2): selectedPointIndices had no stale-clear
    // guard, so a marquee made on Series 1 survived a switch to Series 2 -- the
    // tips bar kept claiming "N selected" and Del acted on the wrong series. This
    // must FAIL without the clear in handleSelectDataset.
    await placeFourPoints(); // 4 points in Series 1
    await addSeries(); // Series 2 (empty), now active
    await page.getByTestId('series-select').selectOption('0'); // back to Series 1

    await page.getByTestId('mode-select').click();
    await marquee(170, 150, 285, 230); // box the first two points of Series 1
    expect(await textOf('tips-bar')).toMatch(/2 points selected/);

    // Switch to the empty Series 2 -- the selection must clear, not linger.
    await page.getByTestId('series-select').selectOption('1');
    await page.waitForTimeout(50);
    expect(await textOf('tips-bar')).not.toMatch(/points selected/);

    // And a Del now can't destroy Series 1's boxed points: switch back, all 4 remain.
    await page.keyboard.press('Delete');
    await page.waitForTimeout(50);
    await page.getByTestId('series-select').selectOption('0');
    await page.waitForTimeout(50);
    expect(await page.locator('[data-testid^="point-row-"]').count()).toBe(4);
  });

  // v1.1 #6: the Select tool became a Ketcher-style multi-tool -- a first click
  // activates the current sub-mode, a second opens the fold-out picker, and
  // picking a mode folds it in + makes it active. These behaviours are
  // placement-independent (they don't depend on where the fold-out sits).
  async function lasso(loop: [number, number][]) {
    await page.mouse.move(canvasBox.x + loop[0]![0], canvasBox.y + loop[0]![1]);
    await page.mouse.down();
    for (const [x, y] of loop.slice(1)) await page.mouse.move(canvasBox.x + x, canvasBox.y + y, { steps: 3 });
    await page.mouse.up();
    await page.waitForTimeout(50);
  }

  it('first click activates; a second opens the fold-out; picking a mode folds in + sticks', async () => {
    await placeFourPoints();
    const selectBtn = page.getByTestId('mode-select');

    await selectBtn.click(); // first click: activate the current sub-mode, NO card
    expect(await selectBtn.getAttribute('aria-pressed')).toBe('true');
    expect(await page.getByTestId('select-foldout-card').count()).toBe(0);

    await selectBtn.click(); // second click (already active): open the picker
    expect(await page.getByTestId('select-foldout-card').isVisible()).toBe(true);

    await page.getByTestId('select-mode-lasso').click(); // pick -> folds in
    expect(await page.getByTestId('select-foldout-card').count()).toBe(0);

    // Reopening shows Lasso as the active (pressed) mode -> the swap stuck.
    await selectBtn.click();
    expect(await page.getByTestId('select-mode-lasso').getAttribute('aria-pressed')).toBe('true');
  });

  it('the Select rail button carries a fold-out arrow', async () => {
    await placeFourPoints();
    expect(await page.getByTestId('mode-select').getByTestId('foldout-arrow').count()).toBe(1);
  });

  it('lasso sub-mode selects the points inside a freeform loop', async () => {
    await placeFourPoints();
    await page.getByTestId('mode-select').click(); // activate
    await page.getByTestId('mode-select').click(); // open picker
    await page.getByTestId('select-mode-lasso').click(); // pick lasso, folds in
    expect(await page.getByTestId('select-foldout-card').count()).toBe(0);

    // A loop around the two top-left points (200,200)+(250,180) only.
    await lasso([[170, 150], [285, 150], [285, 235], [170, 235], [170, 150]]);
    expect(await textOf('tips-bar')).toMatch(/2 points selected/);
  });

  it('whole-series sub-mode selects every point of the series on one click', async () => {
    await placeFourPoints();
    await page.getByTestId('mode-select').click();
    await page.getByTestId('mode-select').click();
    await page.getByTestId('select-mode-series').click();

    await clickAt(200, 200); // click ONE point -> the whole series
    expect(await textOf('tips-bar')).toMatch(/4 points selected/);
  });

  // v1.1 fast-follow: the sub-mode strip is a plain div (not a Popover), so it
  // had no click-away -- it lingered until an explicit toggle. An outside click
  // must now fold it in, like the fly-outs do.
  it('an outside click dismisses the Select sub-mode strip', async () => {
    await placeFourPoints();
    await page.getByTestId('mode-select').click(); // activate
    await page.getByTestId('mode-select').click(); // open the picker
    expect(await page.getByTestId('select-foldout-card').isVisible()).toBe(true);

    await clickAt(600, 400); // click empty canvas, away from the strip
    await page.waitForTimeout(50);
    expect(await page.getByTestId('select-foldout-card').count()).toBe(0);
  });

  // v1.1 fast-follow: a stray single click in lasso mode (a too-short trace) must
  // CLEAR the selection -- matching the marquee's empty box -- instead of leaving
  // the previous selection stranded.
  it('a stray lasso click clears the current selection', async () => {
    await placeFourPoints();
    await page.getByTestId('mode-select').click();
    await page.getByTestId('mode-select').click();
    await page.getByTestId('select-mode-lasso').click(); // lasso, folds in

    await lasso([[170, 150], [285, 150], [285, 235], [170, 235], [170, 150]]);
    expect(await textOf('tips-bar')).toMatch(/2 points selected/);

    await clickAt(600, 400); // a stray click on empty canvas (no drag)
    await page.waitForTimeout(50);
    expect(await textOf('tips-bar')).not.toMatch(/\d+ points selected/);
  });

  // v1.1 fast-follow: a tall legacy fold-out card (Measure/Image/Error-bars) must
  // scroll inside itself rather than spill off the bottom of a short window. The
  // cap is a maxHeight + overflowY on the card root; without it the card is
  // free-height with visible overflow.
  it('a fold-out card caps its height so it never spills off a short window', async () => {
    await resetWorkspace('xy');
    await page.getByTestId('mode-measure').click();
    const card = page.getByTestId('measure-card');
    expect(await card.isVisible()).toBe(true);
    const style = await card.evaluate((el) => {
      const s = getComputedStyle(el);
      return { overflowY: s.overflowY, maxHeight: s.maxHeight };
    });
    expect(style.overflowY).toBe('auto');
    expect(style.maxHeight).toMatch(/px$/); // resolved calc(100vh - 16px), not 'none'
  });
});

describe('Workspace: resizable sidebar (checkpoint 60)', () => {
  it('widens the right panel by dragging its resize handle', async () => {
    await resetWorkspace('xy');
    const sidebarWidth = () =>
      page.locator('[style*="--sidebar-width"]').evaluate((el: HTMLElement) => el.style.getPropertyValue('--sidebar-width'));
    // ⚑ Asserted against the CONSTANT, not a literal, so raising the default is
    // a one-line change rather than a hunt through the e2e - and so this cannot
    // pass while the app and the store disagree about what the default is.
    expect(await sidebarWidth()).toBe(`${DEFAULT_PANEL_WIDTH}px`);

    const handle = await page.getByTestId('sidebar-resize').boundingBox();
    if (!handle) throw new Error('resize handle has no bounding box');
    // Drag the handle left -> the sidebar (which grows leftward) gets wider.
    await page.mouse.move(handle.x + 3, handle.y + 120);
    await page.mouse.down();
    await page.mouse.move(handle.x - 140, handle.y + 120, { steps: 6 });
    await page.mouse.up();
    await page.waitForTimeout(100);
    expect(parseInt(await sidebarWidth(), 10)).toBeGreaterThan(DEFAULT_PANEL_WIDTH + 100);
  });
});

describe('Workspace: image editing (checkpoint 62)', () => {
  it('rotates the image from the fold-out card, keeping calibrated data aligned', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // a data point reading (5, 5)

    // Mirrors the Measure card: a rail icon folds out the Image card.
    await page.getByTestId('mode-image-edit').click();
    expect(await page.getByTestId('image-edit-card').isVisible()).toBe(true);

    await page.getByTestId('image-edit-rotate-cw').click();
    await page.waitForTimeout(400);
    // The point (and calibration) rotated WITH the image, so its data value is
    // unchanged -- still (5, 5).
    const cells = await page.locator('[data-testid^="point-row-"]').first().locator('td').allInnerTexts();
    const vals = cells.slice(1).map((c) => c.trim()).filter(Boolean).map(Number);
    expect(vals[0]).toBeCloseTo(5, 1);
    expect(vals[1]).toBeCloseTo(5, 1);
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);

    // Press-again-to-close (the Measure-card dynamic).
    await page.getByTestId('mode-image-edit').click();
    await page.getByTestId('image-edit-card').waitFor({ state: 'detached' });
    expect(await page.getByTestId('image-edit-card').count()).toBe(0);
  });

  it('crops to a dragged rectangle, keeping calibrated data aligned (checkpoint 63)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard(); // handles at (100,250),(400,250),(100,100)
    await clickAt(250, 175); // a data point reading (5, 5)

    await page.getByTestId('mode-image-edit').click();
    await page.getByTestId('image-edit-crop').click();
    // Before a drag, the bar prompts for one and Apply is disabled.
    expect(await page.getByTestId('crop-bar').isVisible()).toBe(true);
    expect(await page.getByTestId('crop-apply').isDisabled()).toBe(true);

    // Drag a crop rectangle to the right of the folded-out Image Edit card. (A
    // drag starting UNDER the card now also works -- see the next test -- but this
    // one keeps the original right-side drag.) The point's data value survives
    // regardless of whether it's inside the crop (the crop is a uniform document
    // shift), so the rectangle need not enclose it.
    await refreshCanvasBox();
    await page.mouse.move(canvasBox.x + 470, canvasBox.y + 120);
    await page.mouse.down();
    await page.mouse.move(canvasBox.x + 640, canvasBox.y + 320, { steps: 8 });
    await page.mouse.up();
    await page.waitForTimeout(200);

    expect(await page.getByTestId('crop-bar').innerText()).toMatch(/Crop to/);
    expect(await page.getByTestId('crop-apply').isDisabled()).toBe(false);

    await page.getByTestId('crop-apply').click();
    await page.waitForTimeout(400);

    // The crop shifted the whole document uniformly, so the point's data value
    // is unchanged -- still (5, 5) -- and the axes stay calibrated.
    const cells = await page.locator('[data-testid^="point-row-"]').first().locator('td').allInnerTexts();
    const vals = cells.slice(1).map((c) => c.trim()).filter(Boolean).map(Number);
    expect(vals[0]).toBeCloseTo(5, 1);
    expect(vals[1]).toBeCloseTo(5, 1);
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);
    // The crop confirm bar clears once applied.
    expect(await page.getByTestId('crop-bar').count()).toBe(0);
  });

  /**
   * ⚑⚑ MASK AN AREA - the legend that no measurement can refuse.
   *
   * David, 2026-09-12, after an inset legend was traced as data again and again:
   * *"the legend on the graph still keeps on causing issues. Can it be masked?"*
   * A legend inside the plot box draws the series' own ink at roughly the
   * series' own size, so colour, size and a plot-box gate all fail to separate
   * it from the bars it describes. The person looking at the figure can, and
   * this is the gesture: the SAME drag-rectangle the crop already uses, ending
   * in paint instead of a crop.
   *
   * ⚑ GATE 4: the walk clicks only what the card's own prompt asks for - "Drag a
   * rectangle over the area to paint out, such as a legend" - and then Apply.
   */
  // ⚑⚑ v2.7: A MASK IS A RECTANGLE OVER THE FIGURE, NOT PAINT (David, 2026-11-01, "then we change this of
  // course"). The picture keeps every pixel; the area is recorded, shaded on the canvas, and blanked for the
  // readers (`withMasksBlanked`, whose unit cases say what a reader sees).
  it('⚑⚑ masks a dragged rectangle: the picture keeps its pixels, and the image and the data stay where they are', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // a data point reading (5, 5)

    // Mask an area is on the Legend card since v2.7 (David, 2026-10-31); the drag is recorded on release
    await page.getByTestId('mode-legend').click();
    await page.getByTestId('legend-mask').click();
    expect(await textOf('tips-bar')).toMatch(/Mask an area: drag a box/);

    // A patch of the figure's own ink, well right of the folded-out card.
    // ⚠️ Measured against the CANVAS ELEMENT's own box, not the container's: the
    // fitted image is centred inside the container with an offset, so a
    // coordinate taken from one frame and read back in the other is shifted by
    // it - which is how this test first failed, sampling the edge of the mask
    // instead of its middle.
    const cbox = (await page.getByTestId('base-canvas').boundingBox())!;
    const at = (fx: number, fy: number) => ({ x: cbox.x + cbox.width * fx, y: cbox.y + cbox.height * fy });
    // ⚑⚑ THE RECTANGLE IS FOUND, AND THE CLAIM IS COUNTED. Fractions of the
    // canvas failed on the full board, because the canvas is the CONTAINER and
    // the fitted image sits centred inside it - a fraction holding ink in one
    // run is blank margin in another. And "every sample inside is one colour"
    // is the wrong question anyway on a figure that is mostly white paper: a
    // grid of 25 points can miss a curve and read uniform while the ink is
    // still there. So the ink locates itself, and what is asserted is the
    // number of ink pixels inside the rectangle: some before, none after.
    // ⚑⚑ TWO REFERENCES, BECAUSE THE CANVAS HOLDS TWO THINGS. It is the
    // container, and the fitted image sits inside it on the app's own
    // background. A single "commonest colour" reference counted that
    // background as ink, which is how this case last failed - the mask had
    // applied perfectly and 78,000 pixels of page surround were still being
    // called ink. So: the corner pixel is the PAGE, everything unlike it is the
    // IMAGE, and inside the image the commonest colour is the PAPER.
    const inkIn = (box?: { x0: number; y0: number; x1: number; y1: number }) =>
      page.getByTestId('base-canvas').evaluate((el, b) => {
        const c = el as HTMLCanvasElement;
        const d = c.getContext('2d')!.getImageData(0, 0, c.width, c.height).data;
        const key = (i: number) => `${d[i]},${d[i + 1]},${d[i + 2]},${d[i + 3]}`;
        const pageColour = key(0);
        let ix0 = c.width;
        let iy0 = c.height;
        let ix1 = -1;
        let iy1 = -1;
        for (let y = 0; y < c.height; y += 1) {
          for (let x = 0; x < c.width; x += 1) {
            if (key((y * c.width + x) * 4) === pageColour) continue;
            if (x < ix0) ix0 = x;
            if (y < iy0) iy0 = y;
            if (x > ix1) ix1 = x;
            if (y > iy1) iy1 = y;
          }
        }
        if (ix1 < ix0) {
          ix0 = 0;
          iy0 = 0;
          ix1 = c.width - 1;
          iy1 = c.height - 1;
        }
        const tally = new Map<string, number>();
        for (let y = iy0; y <= iy1; y += 1) {
          for (let x = ix0; x <= ix1; x += 1) {
            const k = key((y * c.width + x) * 4);
            tally.set(k, (tally.get(k) ?? 0) + 1);
          }
        }
        let paper = pageColour;
        let most = 0;
        for (const [k, n] of tally) {
          if (n > most) {
            most = n;
            paper = k;
          }
        }
        const x0 = Math.max(ix0, b ? b.x0 : ix0);
        const y0 = Math.max(iy0, b ? b.y0 : iy0);
        const x1 = Math.min(ix1, b ? b.x1 : ix1);
        const y1 = Math.min(iy1, b ? b.y1 : iy1);
        let count = 0;
        let minX = c.width;
        let minY = c.height;
        let maxX = -1;
        let maxY = -1;
        for (let y = y0; y <= y1; y += 1) {
          for (let x = x0; x <= x1; x += 1) {
            if (key((y * c.width + x) * 4) === paper) continue;
            count += 1;
            if (x < minX) minX = x;
            if (y < minY) minY = y;
            if (x > maxX) maxX = x;
            if (y > maxY) maxY = y;
          }
        }
        return { count, minX, minY, maxX, maxY, width: c.width, height: c.height };
      }, box ?? null);

    const ink = await inkIn();
    expect(ink.count, 'the figure must be on the canvas at all').toBeGreaterThan(0);
    // The ink's own extent, pulled in a tenth so the mask has paper around it to
    // take its colour from.
    const inset = (a: number, b: number) => Math.round(a + (b - a) * 0.1);
    const RECT_PX = {
      x0: inset(ink.minX, ink.maxX),
      y0: inset(ink.minY, ink.maxY),
      x1: inset(ink.maxX, ink.minX),
      y1: inset(ink.maxY, ink.minY),
    };
    const RECT = [
      RECT_PX.x0 / ink.width,
      RECT_PX.y0 / ink.height,
      RECT_PX.x1 / ink.width,
      RECT_PX.y1 / ink.height,
    ] as const;

    const before = await inkIn(RECT_PX);
    expect(before.count, 'the area to be masked must not already be blank').toBeGreaterThan(0);

    const sizeBefore = await textOf('view-state');
    const from = at(RECT[0], RECT[1]);
    const to = at(RECT[2], RECT[3]);
    await page.mouse.move(from.x, from.y);
    await page.mouse.down();
    await page.mouse.move(to.x, to.y, { steps: 8 });
    await page.mouse.up();
    await page.waitForTimeout(400);

    // ⚑⚑ THE WALKTHROUGH ASKS WHETHER THE GESTURE WORKS. Where the dragged rectangle lands depends on the view,
    // the fit and the window; what can only be answered here is that the drag reached the figure, Apply recorded
    // the area, and the picture under it was left alone - its ink is all still there.
    expect(await textOf('masked-areas')).toBe('1');
    const after = await inkIn(RECT_PX);
    expect(after.count, 'the picture keeps its pixels under a mask').toBe(before.count);

    // ⚑⚑ Masking removes EVIDENCE, not geometry: the image is the same size, the
    // point still reads (5, 5), and nothing claims the figure was cropped.
    expect(await textOf('view-state'), 'the view did not refit - no crop happened').toBe(sizeBefore);
    const cells = await page.locator('[data-testid^="point-row-"]').first().locator('td').allInnerTexts();
    const vals = cells.slice(1).map((c) => c.trim()).filter(Boolean).map(Number);
    expect(vals[0]).toBeCloseTo(5, 1);
    expect(vals[1]).toBeCloseTo(5, 1);
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);
    expect(await page.getByTestId('provenance').count(), 'a mask is not a crop').toBe(0);
  });

  it('a crop drag can START under the fold-out card (v1.0 audit fix)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.getByTestId('mode-image-edit').click();
    await page.getByTestId('image-edit-crop').click();
    expect(await page.getByTestId('crop-apply').isDisabled()).toBe(true);

    // Start the drag at local x=60 -- squarely UNDER the Image Edit card (it
    // overlays the left of the canvas). While the rectangle is being drawn the
    // card passes pointer events through, so the drag reaches the Konva stage and
    // the crop arms -- which it could not before this fix.
    await refreshCanvasBox();
    await page.mouse.move(canvasBox.x + 60, canvasBox.y + 90);
    await page.mouse.down();
    await page.mouse.move(canvasBox.x + 300, canvasBox.y + 320, { steps: 8 });
    await page.mouse.up();
    await page.waitForTimeout(200);

    // The rectangle registered: Apply is now enabled (it was disabled before).
    expect(await page.getByTestId('crop-bar').innerText()).toMatch(/Crop to/);
    expect(await page.getByTestId('crop-apply').isDisabled()).toBe(false);
  });

  it('a stray click while Crop is armed does not set a degenerate 0x0 crop rect (v2.0 audit)', async () => {
    // Before this fix, onCropRect had no click-vs-drag guard at all (unlike
    // onRegionRect/onSelectRect, which each had their own, inconsistent
    // ones) -- a plain click set a 0x0 pending rect, and Apply would have
    // silently no-op'd with no message explaining why.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.getByTestId('mode-image-edit').click();
    await page.getByTestId('image-edit-crop').click();
    expect(await page.getByTestId('crop-apply').isDisabled()).toBe(true);

    await clickAt(470, 120); // a plain click, not a drag
    await page.waitForTimeout(150);

    // Still no usable rect -- matching the pre-drag state, not "Crop to 0x0".
    expect(await page.getByTestId('crop-bar').innerText()).not.toMatch(/Crop to/);
    expect(await page.getByTestId('crop-apply').isDisabled()).toBe(true);
  });

  it('deskews via the fine-angle slider and Auto-straighten (checkpoint 64)', async () => {
    await resetWorkspace('xy');
    // A deliberately TILTED x-axis: X1 at (100,250), X2 lower at (400,280) --
    // ~5.7° down-to-the-right, so Auto-straighten has real work to do.
    await markDataArea(100, 100, 400, 280); // the card asks for the data area first (v2.7)
    await clickAt(100, 250);
    await confirmValue('0');
    await clickAt(400, 280);
    await confirmValue('10');
    await clickAt(100, 250);
    await confirmValue('0');
    await clickAt(100, 100);
    await confirmValue('10');
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);

    await page.getByTestId('mode-image-edit').click();

    // The slider drives the live preview angle (read back from the readout).
    await page.getByTestId('deskew-slider').focus();
    for (let i = 0; i < 30; i++) await page.keyboard.press('ArrowRight'); // +3.0°
    expect(await page.getByTestId('deskew-angle').innerText()).toMatch(/3\.0°/);

    // Auto-straighten reads the tilted X1->X2 handles and seeds the angle that
    // levels them (~-5.7°); it does NOT apply on its own.
    await page.getByTestId('deskew-auto').click();
    const autoDeg = parseFloat(await page.getByTestId('deskew-angle').innerText());
    expect(autoDeg).toBeLessThan(-3); // clearly negative, levelling the down-right tilt
    expect(autoDeg).toBeGreaterThan(-8);

    // Apply bakes it; the slider resets and the axes remain calibrated.
    await page.getByTestId('deskew-apply').click();
    await page.waitForTimeout(400);
    expect(await page.getByTestId('deskew-angle').innerText()).toMatch(/0\.0°/);
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);

    // The strong correctness property: the x-axis is now genuinely level, so a
    // second Auto-straighten computes ~0°.
    await page.getByTestId('deskew-auto').click();
    expect(parseFloat(await page.getByTestId('deskew-angle').innerText())).toBeCloseTo(0, 1);
  });

  // Deferred audit #4: image edits used to history.reset(), so a rotate/flip/
  // crop/deskew could not be undone -- the snapshot restored the points but not
  // the raster, which would have stranded them on the wrong image. The snapshot
  // now carries the baked image src, so the edit is a normal undoable step.
  async function firstPointValue(): Promise<number[]> {
    const cells = await page.locator('[data-testid^="point-row-"]').first().locator('td').allInnerTexts();
    return cells.slice(1).map((c) => c.trim()).filter(Boolean).map(Number);
  }

  it('undoes and redoes a rotate - the raster reverts with the points (audit #4)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // a data point reading (5, 5)
    const dims0 = await textOf('image-dims');

    await page.getByTestId('mode-image-edit').click();
    await page.getByTestId('image-edit-rotate-cw').click();
    await page.waitForTimeout(400);
    const dimsRotated = await textOf('image-dims');
    expect(dimsRotated).not.toBe(dims0); // a 90° rotate swaps width/height
    // The edit is now undoable (it used to history.reset the stack).
    expect(await page.getByTestId('undo').isDisabled()).toBe(false);

    // Undo: the raster reverts to its pre-rotate dimensions, and the point +
    // calibration come back with it (value unchanged -- they rotated together).
    await page.getByTestId('undo').click();
    await page.waitForTimeout(400);
    expect(await textOf('image-dims')).toBe(dims0);
    const undone = await firstPointValue();
    expect(undone[0]).toBeCloseTo(5, 1);
    expect(undone[1]).toBeCloseTo(5, 1);
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);

    // Redo: back to the rotated raster.
    await page.getByTestId('redo').click();
    await page.waitForTimeout(400);
    expect(await textOf('image-dims')).toBe(dimsRotated);
  });

  it('undoes a crop - the raster and its provenance both roll back (re-editable crop, audit #4)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175); // (5, 5)
    const dims0 = await textOf('image-dims');

    await page.getByTestId('mode-image-edit').click();
    await page.getByTestId('image-edit-crop').click();
    await refreshCanvasBox();
    // Start the drag clear of the left image-edit fold-out card (it overlaps the
    // canvas). The crop shifts the whole document uniformly, so the point's data
    // value survives whether or not the rect encloses it -- calibration shifts too.
    await page.mouse.move(canvasBox.x + 450, canvasBox.y + 90);
    await page.mouse.down();
    await page.mouse.move(canvasBox.x + 780, canvasBox.y + 450, { steps: 8 });
    await page.mouse.up();
    await page.waitForTimeout(200);
    expect(await page.getByTestId('crop-bar').innerText()).toMatch(/Crop to/);
    expect(await page.getByTestId('crop-apply').isDisabled()).toBe(false);
    await page.getByTestId('crop-apply').click();
    await page.waitForTimeout(400);
    const dimsCropped = await textOf('image-dims');
    expect(dimsCropped).not.toBe(dims0);
    expect(await textOf('provenance')).toMatch(/cropped from/);

    // Undo the crop: dimensions restored, the "cropped from" provenance gone, the
    // point kept and still reading (5, 5).
    await page.getByTestId('undo').click();
    await page.waitForTimeout(400);
    expect(await textOf('image-dims')).toBe(dims0);
    if (await page.getByTestId('provenance').count()) {
      expect(await textOf('provenance')).not.toMatch(/cropped from/);
    }
    const kept = await firstPointValue();
    expect(kept[0]).toBeCloseTo(5, 1);
    expect(kept[1]).toBeCloseTo(5, 1);
  });

  it('image editing is available BEFORE capture -- prep the raw source, then capture the clean figure (David 2026-07-21)', async () => {
    await resetWorkspace('xy', { capture: false }); // image loaded, NOT yet captured
    // The Image-edit rail tool is enabled pre-capture (it used to require capture).
    expect(await page.getByTestId('mode-image-edit').isDisabled()).toBe(false);

    await page.getByTestId('mode-image-edit').click();
    expect(await page.getByTestId('image-edit-card').count()).toBe(1);
    // Auto-straighten levels off calibration handles that don't exist yet, so it
    // self-greys pre-capture (nothing to design around).
    expect(await page.getByTestId('deskew-auto').isDisabled()).toBe(true);

    // Rotate the raw 900x700 sample 90 deg -- BEFORE any capture.
    await page.getByTestId('image-edit-rotate-cw').click();
    await page.waitForTimeout(400);

    // Close the image-edit card (press-again-to-close) so the top-center capture
    // prompt is back, then Capture: the prepared (rotated) raster is what gets frozen.
    await page.getByTestId('mode-image-edit').click();
    await page.getByTestId('image-edit-card').waitFor({ state: 'detached' });
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(200);
    expect(await page.getByTestId('capture-figure').count()).toBe(0); // captured

    // Calibrate so the data sidebar (which carries the image-dims readout) renders,
    // then confirm the captured figure carries the pre-capture rotate: the raw
    // 900x700 became 700x900 -- proof the edit hit the raster before capture and
    // survived into the figure of record.
    await page.getByTestId('mode-calibrate').click();
    await calibrateXYStandard();
    expect(await textOf('image-dims')).toBe('700×900');
  });
});

/**
 * Checkpoint 66 -- Histogram as a graph type.
 *
 * Calibration is XY's exactly (a histogram's x axis is an ordinary numeric
 * axis), so calibrateXYStandard applies unchanged and the same local->data
 * mapping holds: x = (lx-100)/30, y = (250-ly)/15. What differs is capture:
 * each bin is a tuple of the bar's two top corners, so a bin spanning local
 * x 250..400 at local y 175 is binStart 5, binEnd 10, value 5.
 */
describe('Workspace: Histogram graph type (checkpoint 66)', () => {
  // Local copies: the originals live inside another describe block's scope.
  function tempFilePath(extension: string): string {
    return path.join(os.tmpdir(), `plottracer-e2e-hist-${Date.now()}-${Math.random().toString(36).slice(2)}.${extension}`);
  }
  async function stubSaveDialog(targetPath: string) {
    await app.evaluate(({ dialog }, p) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: p });
    }, targetPath);
  }

  /** The bin table's cells for one row, as displayed. */
  async function binRow(index: number): Promise<string[]> {
    const cells = page.locator(`[data-testid="bin-row-${index}"] td`);
    const all = (await cells.allTextContents()).map((t) => t.trim());
    // Drop the trailing per-row delete-action cell (the ✕, checkpoint 129) so
    // this stays a readout of the bin's DATA columns (#, start, end, value).
    return all.slice(0, -1);
  }

  it('offers Histogram in the graph-type dropdown, beside XY rather than hidden behind Bar', async () => {
    await resetWorkspace('xy');
    await page.getByTestId('axes-type-trigger').click();
    // the card's name, without the "Suggested" a classified figure adds under one of them (v2.9: suggested on open)
    const labels = (await page.locator('[data-testid^="axes-option-"]').allTextContents()).map((t) => t.replace(/Suggested$/, ''));
    await page.keyboard.press('Escape');
    // Adjacency is the point: Bar is the tempting-but-wrong pick for a
    // histogram (it has no numeric x at all), so the right entry has to be
    // visible right next to it -- nothing here may depend on tribal knowledge.
    // "Error Bars" is deliberately gone (checkpoint 79): it was checkpoint 70's
    // interim graph type, and error bars are rail tool 6 now, so error attaches
    // to an ordinary series after you have traced it rather than being a kind of
    // chart you must pick before you start.
    // "Line" (checkpoint 101; label shortened from "Line (categorical X)"
    // 2026-07-30) sits beside Bar: it shares Bar's value-only calibration (X is a
    // category, not a number) but plots points.
    // "Box Plot" (checkpoint 107) joins them -- also BarAxes underneath -- promoted
    // from a hidden Bar toggle to a discoverable entry (a keystone-test fix).
    // "Spider / Radar" (v1.4) sits beside Polar for the same adjacency reason: both
    // are read outwards from a shared centre, and the difference that matters -- one
    // radial scale with a measured angle, versus N independent axes and no angle at
    // all -- is a question the user should be asked next to the alternative, not
    // left to discover after calibrating the wrong one.
    // ⚑⚑ v2.5 REGROUPED THE PICKER, and the rule changed with it. David:
    // *"Just because pies are round does not make them more aligned with polar
    // or others. The data represented in bars are sometimes shown as a pie and
    // vice versa. Histograms, the odd one out, even though it looks like a bar,
    // is actually more aligned with a box or candlestick, as it describes an
    // absolute distribution, a statistical measurement."* So the grouping is by
    // WHAT THE DATA IS, not by what the chart looks like.
    //
    // ⚠️ THE EXPECTED ORDER IS NO LONGER WRITTEN OUT HERE, and that is the fix
    // for a real hazard rather than a tidy-up: a hand-copied list beside
    // `ALL_AXES_TYPE_CONFIGS` is a SECOND REGISTRY of the same fact, free to
    // agree with itself while disagreeing with the app. What this test is
    // uniquely able to prove is that THE PICKER RENDERS WHAT THE REGISTRY SAYS -
    // the DOM half, which no unit test can reach.
    //
    // ⚑ The agreed LAYOUT - which type sits in which row - is pinned by
    // `engine/__tests__/pickerLayout.test.ts`, in rows, where a diff reads the
    // way the screen does. One fact, two properties, neither duplicated.
    expect(labels.map((l) => l.trim())).toEqual(ALL_AXES_TYPE_CONFIGS.map((c) => c.label));
    // ⚑ Not vacuous: the picker really did render every card, including the two
    // that arrived in v2.5.
    expect(labels).toHaveLength(ALL_AXES_TYPE_CONFIGS.length);
    expect(labels.map((l) => l.trim())).toContain('Candlestick');
  });

  it('captures a bin from a bar\'s two top corners -- both edges and the height', async () => {
    await resetWorkspace('histogram');
    await calibrateXYStandard();
    await clickAt(250, 175); // top-left corner  -> x=5,  y=5
    await clickAt(400, 175); // top-right corner -> x=10, y=5
    // 1 = row number, then the derived interval and magnitude.
    expect(await binRow(0)).toEqual(['1', '5', '10', '5']);
  });

  it('is independent of click order -- the right corner first gives the same bin', async () => {
    await resetWorkspace('histogram');
    await calibrateXYStandard();
    await clickAt(400, 175); // right corner clicked FIRST
    await clickAt(250, 175);
    expect(await binRow(0)).toEqual(['1', '5', '10', '5']);
  });

  it('shows a half-captured bin as its own row with no interval invented for it', async () => {
    await resetWorkspace('histogram');
    await calibrateXYStandard();
    await clickAt(250, 175); // only one corner so far
    // Which edge a lone click is isn't known until the second corner decides
    // the ordering, so every derived cell must stay blank rather than guess.
    expect(await binRow(0)).toEqual(['1', '-', '-', '-']);
  });

  it('names its tuples "bin", not Box Plot\'s "box"', async () => {
    await resetWorkspace('histogram');
    await calibrateXYStandard();
    const tip = await textOf('tips-bar');
    expect(tip).toContain('new bin');
    expect(tip).not.toContain('box');
  });

  it('exports bins as interval + value columns, skipping a half-captured bin', async () => {
    await resetWorkspace('histogram');
    await calibrateXYStandard();
    await clickAt(250, 175);
    await clickAt(400, 175); // complete bin: 5..10 @ 5
    await clickAt(160, 220); // a lone corner -- must not reach the file

    const csvPath = tempFilePath('csv');
    await stubSaveDialog(csvPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-csv').click();
    await page.waitForTimeout(300);

    const csv = fs.readFileSync(csvPath, 'utf8');
    const lines = csv.trim().split('\n');
    expect(lines[0]).toBe('bin start,bin end,value');
    // Raw floats, not the table's Intl-rounded text -- a click lands
    // sub-pixel, so compare with the tolerance this file uses throughout
    // rather than asserting exact decimals (see expectRow's own note).
    const cells = lines[1]!.split(',').map(Number);
    expect(cells[0]!).toBeCloseTo(5, 2);
    expect(cells[1]!).toBeCloseTo(10, 2);
    expect(cells[2]!).toBeCloseTo(5, 2);
    // Exactly one data row: half a bin has no interval, and a blank edge
    // would read downstream as a real zero.
    expect(lines).toHaveLength(2);
    fs.unlinkSync(csvPath);
  });

  it('a saved and reopened histogram comes back a Histogram, not a plain XY chart', async () => {
    // The schema-risk test. Histogram serializes as 'XYAxes' (inventing a
    // 'HistogramAxes' string would write a file neither WPD nor PlotTracer's
    // earlier releases could read), so the graph type rides in the axes
    // metadata -- and the class name alone can no longer identify it. If that
    // disambiguation regresses, this project silently reopens as XY and the
    // bins become meaningless loose points.
    await resetWorkspace('histogram');
    await calibrateXYStandard();
    await clickAt(250, 175);
    await clickAt(400, 175);

    const savePath = tempFilePath('json');
    await stubSaveDialog(savePath);
    await page.getByTestId('save-project').click();
    await page.waitForTimeout(300);

    await resetWorkspace('xy'); // deliberately land on XY before reopening
    await app.evaluate(({ dialog }, p) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
    }, savePath);
    await page.getByTestId('open-project').click();
    await page.waitForTimeout(400);

    expect((await page.getByTestId('axes-type-trigger').textContent())?.trim()).toContain('Histogram');
    expect(await binRow(0)).toEqual(['1', '5', '10', '5']);
    fs.unlinkSync(savePath);
  });
});

/**
 * Checkpoint 68 - per-axes calibration options.
 *
 * The 2026-07-15 parity re-audit's biggest finding: WPD exposes these on its
 * calibration sidebar and we hardcoded every one to a literal across 6 of 7
 * axes types, so log axes - table stakes for scientific figures - were both
 * unreachable and undiscoverable. See CLAUDE.md.
 */
describe('Workspace: per-axes calibration options (checkpoint 68)', () => {
  it('shows XY\'s options on the calibration card, where they can be discovered', async () => {
    await resetWorkspace('xy');
    // Reachability IS the fix here: the capability existed in core/ all along.
    await expect.poll(() => page.getByTestId('calib-option-isLogX').isVisible()).toBe(true);
    await expect.poll(() => page.getByTestId('calib-option-isLogY').isVisible()).toBe(true);
    await expect.poll(() => page.getByTestId('calib-option-skipRotation').isVisible()).toBe(true);
  });

  it('reads a log Y axis correctly end to end', async () => {
    await resetWorkspace('xy');
    await page.getByTestId('calib-option-isLogY').check();
    await declineCommonOrigin();
    await markDataArea(100, 100, 400, 250); // the card asks for the data area first (v2.7)
    await clickAt(100, 250); // X1 = 0
    await confirmValue('0');
    await clickAt(400, 250); // X2 = 10
    await confirmValue('10');
    await clickAt(100, 250); // Y1 = 1   @ local y 250
    await confirmValue('1');
    await clickAt(100, 100); // Y2 = 1000 @ local y 100 -> 3 decades over 150px
    await confirmValue('1000');
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);

    await pickTool('place-point'); // Calibrate picks no tool (David, 2026-11-01)
    await clickAt(250, 200); // one decade up from Y1
    await page.waitForTimeout(200);
    // Linear would read ~334 here; a log axis reads 10.
    const row = await textOf('points-table');
    expect(row).toContain('10');
  });

  it('defaults CCR to 1 week and Map to a bottom-left origin, matching WPD', async () => {
    // Both were silent divergences: we forced 'day' and 'top-left' while WPD's
    // own controls default to week / bottom-left.
    await resetWorkspace('ccr');
    // ⚑ Read off the RADIO that is checked. Both defaults are now visible on the
    // card without opening anything, which is the point of the change - a
    // dropdown showed the default and hid the alternative.
    expect(await page.getByTestId('calib-choice-rotationTime-week').isChecked()).toBe(true);
    expect(await page.getByTestId('calib-choice-rotationTime-day').isChecked()).toBe(false);
    await resetWorkspace('map');
    expect(await page.getByTestId('calib-choice-origin-bottom-left').isChecked()).toBe(true);
    expect(await page.getByTestId('calib-choice-origin-top-left').isChecked()).toBe(false);
  });

  it('offers every axes type its own options - none left hardcoded', async () => {
    const expected: Record<string, string[]> = {
      xy: ['isLogX', 'isLogY', 'skipRotation'],
      // ⚑ v2.0 added the declared-baseline setting; v2.3 added `isStacked`,
      // which REPLACED the Series card's per-series `Stack group` field. The
      // order is the card's layout, and stacking belongs with the other two
      // questions about how this figure draws its bars.
      // ⚑⚑ v2.5 ASKS NOTHING ABOUT THE ORIGIN. The tick box went first - a bar
      // chart whose bars do not share an origin is a Span chart, a type of its
      // own to pick - and then the typed value, because the walk already clicks
      // that line: `Cat 1` is a point ON the axis the bars stand on, and the
      // value axis says what it is worth. David: *"We set the calibration on the
      // value axis (y-axis), and THEN! we also set the x-axis with a value.
      // baseline value == x axis position."*
      // ⚑ `isStacked` left on 2026-09-12: a stacked chart reports a magnitude
      // where a Bar reports a position, which is a TYPE rather than a rendering
      // option. Bar now carries nothing that changes what its value means.
      bar: ['isLog', 'isRotated'],
      stacked: ['isLog', 'isRotated'],
      // v2.0 Phase 6: pinned so Box Plot's options can never again silently
      // inherit Bar's by reference -- it did, briefly, right after Phase 2
      // added hasBaseline/baselineValue to BAR_AXES_CONFIG.options, and
      // nothing here had caught it because Box Plot was never in this list.
      boxplot: ['isLog', 'isRotated'],
      // ⚑⚑ v2.5 ASKS WHAT SHAPE THE DRAWING IS, and the answer changes the walk
      // (`stepsForOptions`) - a circular figure is not asked for P2's angle,
      // a tilted one is, and is asked for the centre's radial value too.
      // ⚑ `Shape` sits FIRST because it decides what the rest of the card means,
      // and `Direction` follows it because it is `onlyWhen: 'isCircular'`: with
      // two angles the sense of rotation is measured, so on a distorted figure
      // that control decides nothing and is not shown. This list is the card as
      // a user meets it on the DEFAULT (circular) setting.
      polar: ['isDegrees', 'isCircular', 'isClockwise', 'isLogR'],
      // ⚑ `isNormal` (Orientation: Normal / Reverse) was removed 2026-09-12.
      // Measured: it did exactly what clicking the corners one place round
      // already does, so it turned a correct reading into a different correct
      // reading with nothing on screen to say which was wanted. The corners
      // carry NAMES instead.
      ternary: ['isRange100'],
      map: ['origin', 'units'],
      ccr: ['rotationTime', 'rotationDirection'],
      // ⚑ ADDED 2026-08-14. The heatmap was never in this list - the same gap
      // that let Box Plot silently inherit Bar's options, which is the reason
      // the list exists. It carries the most options of any type, and four of
      // them are the axis-kind CHOICES, so a regression here is a walk that
      // asks the wrong questions.
      // ⚑ The ORDER matters and is asserted: inside a group, everything before
      // the first `newRow` option shares that axis's line. So the list is also
      // the card's layout, one axis at a time.
      heatmap: [
        'xIsCategory', 'isLogX', 'xTicksCentred',
        'yIsCategory', 'isLogY', 'yTicksCentred',
        'keyIsCategory', 'isLogValue', 'skipRotation',
      ],
    };
    for (const [type, keys] of Object.entries(expected)) {
      await resetWorkspace(type as 'xy');
      const found = await page
        .locator('[data-testid^="calib-option-"]')
        .evaluateAll((els) => els.map((e) => (e as HTMLElement).dataset['testid']!.replace('calib-option-', '')));
      expect(found).toEqual(keys);
    }
  });
});

/**
 * Checkpoint 70 - Error Bars restored.
 *
 * NOT a new feature: the old `npm start` app has shipped this since
 * 2026-07-06 (ui-patches/overrides.js:663-944 + api-bridge.js:169). The
 * rebuild began 2026-07-08 and never carried it across - it had no checkpoint
 * number, while its sibling Box Plot (added a day earlier, same mechanism) did.
 * Found by the third-pass parity audit on 2026-07-15. See CLAUDE.md and
 * kn-development-principles/PAIRING-PRINCIPLES.md §A1.
 *
 * Calibration is XY's, so calibrateXYStandard applies and the same mapping
 * holds: x = (lx-100)/30, y = (250-ly)/15.
 */
// Checkpoint 79. The error CAPTURE UI, and the retirement of checkpoint 70's
// interim "Error Bars" graph type.
//
// The model (docs/error-bars-design.md, David 2026-07-17) is that **recording is
// not interpretation**: an error series is a completely normal series of points,
// and the only thing recorded is its unique name plus which series it relates
// to. No error kind, no symmetric/asymmetric mode, no ±. So these tests assert
// what was RECORDED -- the series, their names, their relation, their points --
// and never a derived reading of it.
// Checkpoint 84. The calibration's implied geometry is DRAWN.
//
// We drew the handles (ckpt 59) and nothing between them, so a mis-clicked
// handle produced a wrong-but-plausible chart with nothing on screen wrong --
// the silent-bad-data failure at its purest.
//
// ⚑ These tests sample the MIDPOINT between two handles, and that specificity is
// the whole point. A first draft counted coloured pixels on the overlay and
// PASSED WITHOUT THE FIX -- because the reticles are coloured ink too, and they
// move when you drag. It was measuring the handles, not the line between them.
// The midpoint is somewhere only the preview can put ink.
describe('Workspace: calibration geometry preview (checkpoint 84)', () => {
  /** Non-transparent overlay pixels inside a canvas-local CSS box. */
  async function overlayInkIn(box: { x: number; y: number; w: number; h: number }): Promise<number> {
    return page.evaluate((b) => {
      const cs = Array.from(document.querySelectorAll('canvas')) as HTMLCanvasElement[];
      for (const c of cs) {
        // The Konva overlay is the transparent one; the base image is opaque.
        const ratio = c.width / Math.max(1, c.clientWidth);
        const probe = c.getContext('2d')!.getImageData(0, 0, Math.min(c.width, 40), Math.min(c.height, 40)).data;
        let clear = 0;
        for (let i = 3; i < probe.length; i += 4) if (probe[i]! < 10) clear++;
        if (clear < 200) continue; // opaque -> the image, not the overlay
        const d = c
          .getContext('2d')!
          .getImageData(Math.round(b.x * ratio), Math.round(b.y * ratio), Math.round(b.w * ratio), Math.round(b.h * ratio)).data;
        let ink = 0;
        for (let i = 3; i < d.length; i += 4) if (d[i]! > 30) ink++;
        return ink;
      }
      return -1;
    }, box);
  }

  it('draws the X axis you implied - ink appears BETWEEN the handles', async () => {
    await resetWorkspace('xy');
    // A band around the midpoint of X1(100,250)..X2(400,250). No reticle reaches
    // here, so before the preview it is empty overlay.
    const mid = { x: 230, y: 242, w: 40, h: 16 };
    expect(await overlayInkIn(mid)).toBe(0);

    await markDataArea(100, 100, 400, 250); // the card asks for the data area first (v2.7)
    await clickAt(100, 250);
    await confirmValue('0');
    await clickAt(400, 250);
    await confirmValue('10');
    await page.waitForTimeout(200);

    // Progressive by design: WPD shows nothing until all four points are down;
    // this is two clicks in, with no calibration run.
    expect(await overlayInkIn(mid)).toBeGreaterThan(0);
  });

  it('follows a dragged handle - live, not baked at click time', async () => {
    await resetWorkspace('xy');
    // the data area a little outside the points, so its own green outline is not the ink measured below
    await markDataArea(90, 90, 410, 262);
    await calibrateXYStandard();
    await page.getByTestId('mode-calibrate').click();
    await page.waitForTimeout(150);

    // Beyond the shortened axis but well inside the original: ink here now,
    // none after X2 is dragged back to x=200.
    const beyond = { x: 300, y: 242, w: 40, h: 16 };
    expect(await overlayInkIn(beyond)).toBeGreaterThan(0);

    await dragMarker(400, 250, 200, 250);
    await page.waitForTimeout(200);
    expect(await overlayInkIn(beyond)).toBe(0);
  });
});

// Checkpoint 83. The loupe shows YOUR OWN POINTS, not just the image.
//
// Until now it took `image` and nothing else -- one drawImage of the raw raster
// -- so the app's flagship precision tool could not answer the one question it
// exists for: did the point land ON the curve? There was no e2e coverage at all,
// which is how it stayed blind for 83 checkpoints. These tests read the loupe
// canvas's real pixels rather than asserting it merely exists.
// Checkpoint 83. The loupe shows YOUR OWN POINTS, not just the image.
//
// Until now it took `image` and nothing else -- one drawImage of the raw raster
// -- so the app's flagship precision tool could not answer the one question it
// exists for: did the point land ON the curve? There was no e2e coverage at all,
// which is how it stayed blind for 83 checkpoints. These tests read the loupe
// canvas's real pixels rather than asserting it merely exists.
// Checkpoint 83. The loupe shows YOUR OWN POINTS, not just the image.
//
// Until now it took `image` and nothing else -- one drawImage of the raw raster
// -- so the app's flagship precision tool could not answer the one question it
// exists for: did the point land ON the curve? There was no e2e coverage at all,
// which is how it stayed blind for 83 checkpoints. These tests read the loupe
// canvas's real pixels rather than asserting it merely exists.
// Checkpoint 83. The loupe shows YOUR OWN POINTS, not just the image.
//
// Until now it took `image` and nothing else -- one drawImage of the raw raster
// -- so the app's flagship precision tool could not answer the one question it
// exists for: did the point land ON the curve? There was no e2e coverage at all,
// which is how it stayed blind for 83 checkpoints. These tests read the loupe
// canvas's real pixels rather than asserting it merely exists.
// Checkpoint 86. Calibration options are reachable AFTER you calibrate.
//
// They used to vanish on calibrate (`!axes` gate), so noticing Y is log after
// tracing points left only a destructive Reset -- the workflow trapped you,
// which is a tenet-1 violation ("nothing may constrain graph in -> data out").
// Checkpoint 87. Switching graph type no longer destroys the document.
//
// It rebuilt the session from scratch and history.reset() made it
// UNRECOVERABLE (there was a confirm, but no way back). And XY<->Histogram share
// an identical calibration, thrown away for a relabel. Both are tenet-1
// violations ("nothing may constrain graph in -> reliable data out").
describe('Workspace: changing graph type is non-destructive (checkpoint 87)', () => {
  async function currentType(): Promise<string> {
    return textOf('axes-type-trigger');
  }
  async function selectType(id: string) {
    await page.getByTestId('axes-type-trigger').click();
    await page.getByTestId(`axes-option-${id}`).click();
    await page.waitForTimeout(200);
  }

  it('preserves calibration switching XY -> Histogram (identical frame)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    expect(await textOf('calibrated-status')).toContain('Calibrated');

    await selectType('histogram');
    // Still calibrated -- no re-clicking four points -- and now a histogram.
    expect(await textOf('calibrated-status')).toContain('Calibrated');
    expect(await currentType()).toContain('Histogram');
  });

  it('is UNDOABLE -- Ctrl+Z brings the whole old document back', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('place-point');
    await clickAt(200, 200);
    await clickAt(300, 150);
    expect(await page.locator('[data-testid^="point-row-"]').count()).toBe(2);

    // Switch to an INCOMPATIBLE type -- full reset (points gone, back to Bar).
    await selectType('bar');
    expect(await currentType()).toContain('Bar');
    expect(await page.locator('[data-testid^="point-row-"]').count()).toBe(0);

    // The tenet-1 fix: this used to be unrecoverable (history.reset). Undo
    // restores the graph type AND the points AND the calibration.
    await page.keyboard.press('Control+z');
    await page.waitForTimeout(200);
    expect(await currentType()).toContain('XY');
    expect(await page.locator('[data-testid^="point-row-"]').count()).toBe(2);
  });

  it('does full reset across an incompatible frame (Bar has different clicks)', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await selectType('bar');
    // Bar's calibration is 2 points vs XY's 4 -- nothing to carry, so it drops
    // to an uncalibrated Bar chart rather than pretending.
    expect(await currentType()).toContain('Bar');
    expect(await textOf('calibrated-status')).not.toContain('Calibrated');
  });
});

describe('Workspace: calibration options survive calibration (checkpoint 86)', () => {
  it('lets you switch Log Y after calibrating, WITHOUT losing your points', async () => {
    await resetWorkspace('xy');
    // Y over 1..1000: a log scale cannot hold the standard walk's Y1 = 0, and Calibrate rightly refuses it
    await markDataArea(100, 100, 400, 250); // the card asks for the data area first (v2.7)
    await clickAt(100, 250);
    await confirmValue('0');
    await clickAt(400, 250);
    await confirmValue('10');
    await clickAt(100, 250);
    await confirmValue('1');
    await clickAt(100, 100);
    await confirmValue('1000');
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    // Trace some data -- the thing you must not lose.
    await pickTool('place-point');
    await clickAt(200, 200);
    await clickAt(300, 150);
    expect(await page.locator('[data-testid^="point-row-"]').count()).toBe(2);

    // The card auto-folded on calibrate; the options are not shown while folded.
    expect(await page.getByTestId('calib-option-isLogY').count()).toBe(0);

    // Unfold and flip Log Y -- the capability that used to require a full Reset.
    await page.getByTestId('calib-fold').click();
    await page.getByTestId('calib-option-isLogY').check();
    await page.waitForTimeout(200);
    // ⚑ Any change to the calibration loses it (David, 2026-11-01): Not calibrated until Calibrate is pressed.
    expect(await textOf('calib-status')).toContain('Not calibrated');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calib-status')).toMatch(/^Calibrated/);

    // The whole point: the option changed and every point is still here. (Calibrate folded the card again.)
    await page.getByTestId('calib-fold').click();
    expect(await page.getByTestId('calib-option-isLogY').isChecked()).toBe(true);
    expect(await page.locator('[data-testid^="point-row-"]').count()).toBe(2);
  });

  it('auto-folds the card on calibrate, keeping the figure clear', async () => {
    await resetWorkspace('xy');
    // Options ARE visible during calibration (the card starts expanded).
    expect(await page.getByTestId('calib-option-isLogY').count()).toBe(1);
    await calibrateXYStandard();
    // ...and hidden after, because the card folded -- no click-swallow.
    await page.waitForTimeout(150);
    expect(await page.getByTestId('calib-option-isLogY').count()).toBe(0);
  });

  it('an option changed after calibration loses it, and Calibrate re-projects the values', async () => {
    // Not just cosmetic: flipping Log Y must re-read the existing handles, or the
    // reported values would be stale. Since 2026-11-01 the flip loses the
    // calibration and Calibrate does the re-reading.
    await resetWorkspace('xy');
    // Calibrate Y over 1..1000 so linear vs log give clearly different readings.
    await markDataArea(100, 100, 400, 250); // the card asks for the data area first (v2.7)
    await clickAt(100, 250);
    await confirmValue('0');
    await clickAt(400, 250);
    await confirmValue('10');
    await clickAt(100, 250);
    await confirmValue('1');
    await clickAt(100, 100);
    await confirmValue('1000');
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);

    await pickTool('place-point');
    await clickAt(250, 175); // a third of the way up from Y1
    const linear = await textOf('point-row-0');

    await page.getByTestId('calib-fold').click();
    await page.getByTestId('calib-option-isLogY').check();
    await page.waitForTimeout(200);
    // ⚑ Any change to the calibration loses it (David, 2026-11-01): Not calibrated until Calibrate is pressed.
    expect(await textOf('calib-status')).toContain('Not calibrated');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calib-status')).toMatch(/^Calibrated/);
    const log = await textOf('point-row-0');

    // The same pixel now reads a different value -- the re-projection happened.
    expect(log).not.toBe(linear);
  });
});

describe('Workspace: the loupe shows your own points (checkpoint 83)', () => {
  /** A cheap signature of the loupe's pixels, for comparing two states. */
  async function loupeSignature(): Promise<number> {
    return page.getByTestId('zoom-loupe').locator('canvas').evaluate((el) => {
      const c = el as HTMLCanvasElement;
      const d = c.getContext('2d')!.getImageData(0, 0, c.width, c.height).data;
      let h = 0;
      for (let i = 0; i < d.length; i += 4) h = (h * 31 + d[i]! + d[i + 1]! * 3 + d[i + 2]! * 7) | 0;
      return h;
    });
  }

  it('draws a placed point inside the magnifier', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await refreshCanvasBox();

    // Hover a little to the SIDE of where the point will go, so it lands
    // off-centre in the loupe and cannot be confused with the centre reticle
    // (a screen offset of d appears at d * MAGNIFICATION inside the loupe).
    await page.mouse.move(canvasBox.x + 258, canvasBox.y + 200);
    await page.waitForTimeout(200);
    expect(await page.getByTestId('zoom-loupe').count()).toBe(1);
    // The loupe must ride above the floating cards (calib/auto-extract/HUD) or
    // they occlude it (David, playtest 2026-07-24).
    expect(await page.getByTestId('zoom-loupe').evaluate((el) => Number(getComputedStyle(el).zIndex))).toBeGreaterThan(1100);
    const before = await loupeSignature();

    await clickAt(250, 200); // place a point right there
    await page.mouse.move(canvasBox.x + 258, canvasBox.y + 200);
    await page.waitForTimeout(200);
    const after = await loupeSignature();

    // Colour-independent and unambiguous: the same image crop, at the same
    // cursor, must LOOK DIFFERENT once a point exists under it. Before ckpt 83
    // these were identical -- the loupe took `image` and nothing else, so it was
    // structurally blind to your own points.
    expect(after).not.toBe(before);
  });

  it('is not painting everywhere - an empty region still shows the image alone', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await refreshCanvasBox();

    // Same cursor, far from any point: placing a point elsewhere must NOT change
    // what the loupe shows here. Guards the inverse of the test above -- that
    // the overlay is composited at the RIGHT place, not smeared across the view.
    await page.mouse.move(canvasBox.x + 430, canvasBox.y + 120);
    await page.waitForTimeout(200);
    const before = await loupeSignature();

    await clickAt(250, 200); // a point far away
    await page.mouse.move(canvasBox.x + 430, canvasBox.y + 120);
    await page.waitForTimeout(200);
    expect(await loupeSignature()).toBe(before);
  });

  it('shows calibration handles too - the loupe is how you place them precisely', async () => {
    // Handles live on the same overlay layer, so they arrive for free. This is
    // why the loupe was the right fix to make first: it improves CALIBRATION
    // accuracy, not just point placement.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.getByTestId('mode-calibrate').click();
    await refreshCanvasBox();
    await page.mouse.move(canvasBox.x + 108, canvasBox.y + 250);
    await page.waitForTimeout(200);
    expect(await page.getByTestId('zoom-loupe').count()).toBe(1);
    // The X1 reticle is drawn in the calibration step colour; assert the loupe
    // is not a bare image crop by checking SOMETHING saturated is in there.
    const painted = await page.getByTestId('zoom-loupe').locator('canvas').evaluate((el) => {
      const c = el as HTMLCanvasElement;
      const d = c.getContext('2d')!.getImageData(0, 0, c.width, c.height).data;
      let n = 0;
      for (let i = 0; i < d.length; i += 4) {
        const max = Math.max(d[i]!, d[i + 1]!, d[i + 2]!);
        const min = Math.min(d[i]!, d[i + 1]!, d[i + 2]!);
        if (max - min > 60) n++; // saturated => not greyscale chart paper
      }
      return n;
    });
    expect(painted).toBeGreaterThan(0);
  });
});

describe('Workspace: the loupe dodges an open tool card (2026-07-20)', () => {
  // David: "overlay + dodge" -- a left fold-out card keeps floating over the
  // figure, but the loupe must hop clear of it rather than hide behind, or draw
  // over, the card you are driving. Without the avoid-rect wiring the loupe's
  // default up-offset reaches back up into a card the cursor sits just below.
  it('keeps the loupe out of the Measure card when hovering in the band below it', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await enterMeasureMode();
    await refreshCanvasBox();

    const card = await page.getByTestId('measure-card').boundingBox();
    if (!card) throw new Error('measure card not visible');

    // Hover on the canvas within the card's x-band but just BELOW the card, so
    // the loupe's up-offset would land on the card unless it dodges.
    const hoverX = card.x + 20;
    const hoverY = Math.min(card.y + card.height + 25, canvasBox.y + canvasBox.height - 25);
    await page.mouse.move(hoverX, hoverY, { steps: 3 });
    await page.waitForTimeout(200);

    expect(await page.getByTestId('zoom-loupe').count()).toBe(1);
    const loupe = await page.getByTestId('zoom-loupe').boundingBox();
    if (!loupe) throw new Error('loupe not visible');

    const overlaps =
      loupe.x < card.x + card.width &&
      loupe.x + loupe.width > card.x &&
      loupe.y < card.y + card.height &&
      loupe.y + loupe.height > card.y;
    expect(overlaps).toBe(false);
  });

  it('hides the loupe while the cursor is over the click-through auto-extract card (2026-07-24)', async () => {
    // The auto-extract card is click-through (pointer-events:none, so points place
    // under it), which leaks its hover to the canvas -- without loupeHideRect the
    // loupe pops into the plot centre while you're just using the card.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await selectAutoExtract('flood');
    await page.getByTestId('data-extraction-card').waitFor({ state: 'visible' });
    await refreshCanvasBox();
    const card = await page.getByTestId('data-extraction-card').boundingBox();
    if (!card) throw new Error('auto-extract card not visible');
    // Hover the CENTRE of the card itself.
    await page.mouse.move(card.x + card.width / 2, card.y + card.height / 2, { steps: 3 });
    await page.waitForTimeout(200);
    expect(await page.getByTestId('zoom-loupe').count()).toBe(0);
  });
});

describe('Workspace: error capture (checkpoint 79)', () => {
  it('the bundled error-bar example opens as XY, with the picker intact (C3)', async () => {
    // Finding C3, my own regression from ckpt 79: the sample still declared the
    // retired 'errorbar' type, so changeAxesType fell back to XY while the
    // dropdown's state stayed 'errorbar' -- a MUI Select with no matching item,
    // rendering BLANK. The ckpt-79 e2e missed it entirely.
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('example-errorbar').click();
    await page.waitForTimeout(400);
    // The picker shows a real type, not an empty box.
    expect(await textOf('axes-type-trigger')).toContain('XY');
    // And the tool that the example is FOR is right there.
    expect(await page.getByTestId('mode-error-bars').count()).toBe(1);
  });

  it('is a rail tool, NOT a graph type - so you trace first and add error after', async () => {
    await resetWorkspace('xy');
    // The retirement, asserted directly: the picker must no longer offer it.
    // As a graph type the choice came BEFORE you started (trace an XY curve,
    // then want error, and you started over) -- problem #1 of the tuple model.
    await page.getByTestId('axes-type-trigger').click();
    const options = await page.locator('[data-testid^="axes-option-"]').allTextContents();
    expect(options.join('|')).not.toMatch(/error/i);
    // Reachable instead as tool 6, visible on the rail with its shortcut badge.
    expect(await page.getByTestId('mode-error-bars').count()).toBe(1);
  });

  it('the tips bar guides the Error-bars tool instead of telling you to calibrate (v1.3)', async () => {
    // ⚑ Error bars was the ONLY tool with no branch in guidanceTip, so on a
    // CALIBRATED chart it fell through to the uncalibrated fallback: the tips bar
    // said "Pick a graph type, then calibrate the axes to begin" while the
    // calibration card beside it said Calibrated ✓. Caught on a screenshot.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    // The rail gates the tool on "some series has points" (Add data points
    // first), so a datum has to exist before the mode is reachable at all.
    await clickAt(400, 200);
    await page.getByTestId('mode-error-bars').click();
    let tip = (await textOf('tips-bar')) ?? '';
    expect(tip).toContain('drag from a data point out to its error cap');
    expect(tip).not.toContain('calibrate the axes to begin');

    // The empty-ACTIVE-series case is still reachable, because the rail gate asks
    // whether ANY series has points while the tip speaks for the active one.
    // ⚑ "+ Add" is on the Data extraction card since v2.7 (David, 2026-11-02): the user opens it, adds, and goes
    // back to Error bars.
    await addSeries();
    await page.getByTestId('mode-error-bars').click();
    await page.waitForTimeout(100);
    expect(await page.getByTestId('mode-error-bars').getAttribute('aria-pressed')).toBe('true');
    tip = (await textOf('tips-bar')) ?? '';
    expect(tip).toContain('place the data points first');
    expect(tip).not.toContain('calibrate the axes to begin');
  });

  /**
   * ⚑⚑ MIGRATED TO B4, and the migration IS the change being tested. These
   * tests each asserted that a capture produced SERIES called "SD upper" and
   * "SD lower" and read the record out of the series dropdown. Under B4 no such
   * series exists: the caps live on the datum's own tuple, so the record is a
   * pair of COLUMNS on its row. Every test's INTENT survives unchanged - the
   * capture is visible, the mirror is a starting position, the datum does not
   * move, deleting a datum takes its caps - and only where to look has changed.
   *
   * ⚑ Each now types a NAME first, because the pre-filled 'SD' is gone: the
   * kind is in the caption and the app must not choose it. That makes the first
   * drag refuse until the field is filled, which is a real workflow change and
   * is exactly what these steps now walk through.
   */
  async function nameTheError(name: string) {
    await page.getByTestId('error-base-name').fill(name);
  }
  /** A datum's error reading as the data panel shows it, blank if unrecorded. */
  async function errorCell(row: number, role: 'upper' | 'lower' | 'left' | 'right'): Promise<string> {
    const cell = page.getByTestId(`error-cell-0-${row}-${role}`);
    return (await cell.count()) === 0 ? '' : ((await cell.textContent()) ?? '');
  }

  it('the automatic buttons share one light teal tint, which no other button on their cards has', async () => {
    const fill = (id: string) => page.getByTestId(id).evaluate((el) => getComputedStyle(el).backgroundColor);
    const TINT = 'rgb(223, 240, 242)';
    await resetWorkspace('xy');
    await page.mouse.move(5, 5);
    expect(await fill('auto-axis-detect')).toBe(TINT);
    expect(await fill('reset-calibration')).not.toBe(TINT);
    await calibrateXYStandard();
    await clickAt(400, 200);
    await page.getByTestId('mode-legend').click();
    expect(await fill('legend-auto-detect')).toBe(TINT);
    expect(await fill('legend-mark')).not.toBe(TINT);
    await page.getByTestId('mode-data-extraction').click();
    expect(await fill('auto-extract-all')).toBe(TINT);
    expect(await fill('add-series')).not.toBe(TINT);
    await page.getByTestId('mode-error-bars').click();
    expect(await fill('error-bars-find')).toBe(TINT);
  }, 60000);

  it('Find error bars is on the card once a point exists, and says what it found and what it did not', async () => {
    // v2.9, proposed 2026-12-19, not yet agreed with David. The button is offered under the drag's own
    // preconditions (calibrated, a point on the series), so it is never a control that cannot work; pressing it says
    // in a sentence what was recorded and what was not.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(400, 200);
    await page.getByTestId('mode-error-bars').click();
    // David, 2026-12-20: in the same place as the other cards' automatic buttons: first on the card, under its header
    const find = page.getByTestId('error-bars-find');
    expect(await find.isDisabled()).toBe(false);
    const header = await page.getByTestId('error-bars-card').locator('strong', { hasText: 'Error bars' }).boundingBox();
    const target = await page.getByTestId('error-target-select').boundingBox();
    const btn = await find.boundingBox();
    expect(btn!.y).toBeGreaterThan(header!.y);
    expect(btn!.y).toBeLessThan(target!.y);
    // it works on every series at once (David, 2026-12-21), so an empty series picked under Error for does not grey it
    await addSeries();
    await page.getByTestId('mode-error-bars').click();
    const empty = await page.getByTestId('error-target-select').locator('option').last().getAttribute('value');
    await page.getByTestId('error-target-select').selectOption(empty!);
    expect(await find.isDisabled()).toBe(false);
    await page.getByTestId('error-target-select').selectOption('0');
    await nameTheError('SD');
    await page.getByTestId('error-bars-find').click();
    const said = (await textOf('error-bars-find-summary')) ?? '';
    expect(said).toMatch(/error bar ends? found|No error bars found on this figure/);
    // pressed again, its entries in Places to check are replaced, not listed twice
    const listed = async () => page.locator('[data-testid^="place-go-"]').count();
    const once = await listed();
    await page.getByTestId('error-bars-find').click();
    expect(await listed()).toBe(once);
  }, 60000);

  it('given one point with error bars, a point where none is found is warned as not detected, never as not drawn', async () => {
    // David, 2026-12-20: "if one measurement has an error bar, then the expectation is that ALL have one. And if one
    // cannot be detected, that should give a warning ... the expectation is that it is always there."
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(400, 200);
    await clickAt(250, 330);
    await page.getByTestId('mode-error-bars').click();
    await nameTheError('SD');
    await dragMarker(400, 200, 400, 160);
    await page.getByTestId('error-bars-find').click();
    const summary = page.getByTestId('error-bars-find-summary');
    expect(await summary.textContent()).toMatch(/could not be detected, listed in Places to check/);
    expect(await summary.locator('svg').count()).toBe(1); // the warning triangle
    const places = (await page.getByTestId('places-to-check').textContent()) ?? '';
    expect(places).toMatch(/could not be detected, though the figure has error bars/);
    expect(places).not.toMatch(/is drawn here/);
  });

  it("records a cap AND its mirror onto the datum's own row", async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(400, 200); // one datum on Series 1
    await page.getByTestId('mode-error-bars').click();
    await nameTheError('SD');
    const seriesBefore = (await page.locator('[data-testid="series-select"] option').allTextContents()).length;
    // Drag from the datum UP to where the figure draws the cap. The drag IS the
    // link -- nothing else declares it.
    await dragMarker(400, 200, 400, 160);
    // ⚑ The visible change for the user: the series list does NOT grow a pair of
    // entries they never asked for and then have to activate in order to edit.
    expect((await page.locator('[data-testid="series-select"] option').allTextContents()).length).toBe(
      seriesBefore
    );
    // The reading lands on the datum's own row, under the name the user typed --
    // the ONLY place meaning lives, which is why there is no errorKind field.
    expect(await textOf('points-table')).toMatch(/SD upper/);
    expect(await textOf('points-table')).toMatch(/SD lower/);
    expect(Number(await errorCell(0, 'upper'))).toBeCloseTo(6, 1);
    expect(Number(await errorCell(0, 'lower'))).toBeCloseTo(0.67, 1);
  });

  it('Del on a point with error bars takes them with it', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(400, 200);
    await clickAt(250, 330);
    await page.getByTestId('mode-error-bars').click();
    await nameTheError('SD');
    await dragMarker(400, 200, 400, 160);
    expect(await errorCell(0, 'upper')).not.toBe('');
    await pickTool('place-point');
    await clickAt(400, 200); // the point with the bars, in hand
    await page.keyboard.press('Delete');
    await expect.poll(() => textOf('series-select')).toMatch(/Series 1 \(1\)/);
    // nothing on screen tells of caps left without a point (2.9.2 left them), so the saved project is read
    const file = path.join(os.tmpdir(), `plottracer-del-error-${process.pid}.zip`);
    await app.evaluate(({ dialog }, f) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: f });
    }, file);
    await page.getByTestId('save-project').click();
    await expect.poll(() => fs.existsSync(file) && fs.statSync(file).size > 0).toBe(true);
    const saved = readSavedProjectJson(file) as { plotData: { datasetColl: { data: unknown[] }[] } };
    fs.unlinkSync(file);
    expect(saved.plotData.datasetColl.map((d) => d.data.length)).toEqual([1]);
  });

  it('a cap drag must NOT drag the datum it hangs off (v1.3)', async () => {
    // ⚑ Found by David driving the real app on samples/errorbar-tensile-cure.png:
    // "The only way that I can place the error bars is by clicking on the point
    // that they belong to and then dragging out. And that pulls the point with
    // it." The datum silently followed the cursor and landed ON the cap -- across
    // four attempts, every point-1 datum came to rest at the upper-cap value
    // (truth 8.0, recorded 9.53 / 11.24 / 9.52 / 9.50) while the points placed
    // WITHOUT dragging caps were all within 0.1. Not hand-eye: the marker stayed
    // `draggable` in error-bars mode, so one press started both the cap link and
    // Konva's own marker drag. Exactly the defect Measure was hardened against in
    // v1.1; error-bars was simply never added to the inert list.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(400, 200); // datum at x=10, y=3.333
    const before = await rowValues(0);
    expect(before[1]).toBeCloseTo(3.333, 2);
    await page.getByTestId('mode-error-bars').click();
    await nameTheError('SD');
    await dragMarker(400, 200, 400, 160); // drag out to the cap at y=6
    const after = await rowValues(0);
    // The datum is where it was placed -- NOT dragged up to the cap's y=6.
    expect(after[0]).toBeCloseTo(before[0]!, 2);
    expect(after[1]).toBeCloseTo(before[1]!, 2);
    // ...and the gesture still did its job, so this can't be "fixed" by making
    // the tool inert.
    expect(Number(await errorCell(0, 'upper'))).toBeCloseTo(6, 1);
  });

  it('the mirrored cap is a STARTING POSITION, not a symmetry claim', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(400, 200);
    await page.getByTestId('mode-error-bars').click();
    await nameTheError('SD');
    await dragMarker(400, 200, 400, 160);
    // ⚑⚑ NO SERIES TO SELECT FIRST. This step used to read the lower cap's
    // series out of the dropdown and activate it -- the hidden mode David could
    // not have discovered ("I have no way of currently knowing that I have to
    // select the error bar series card, and then magically click the series down
    // at the bottom of it"). The cap belongs to the series already active, so it
    // is draggable where it stands. B3, resolved by B4 rather than by an
    // exception to the active-series guard.
    const lowerBefore = Number(await errorCell(0, 'lower'));
    // The mirror put the lower cap at y=240 (reflected through the datum at 200).
    // Drag it far away; nothing may snap it back or object: an asymmetric bar is
    // just a bar whose cap you moved (David: "we do not NEED to constrain them
    // in any way").
    await dragMarker(400, 240, 400, 285);
    // ⚑ It ACTUALLY moved. The presence of a reading alone held whether the drag
    // did anything or not, which is how the v1.3 gate found a blanket
    // `mode !== 'error-bars'` draggable gate that had frozen every cap: three
    // on-screen strings promised the drag and it silently did nothing.
    expect(Number(await errorCell(0, 'lower'))).toBeLessThan(lowerBefore - 0.2);
    // ...and nothing re-symmetrized the upper one behind your back.
    expect(Number(await errorCell(0, 'upper'))).toBeCloseTo(6, 1);
  });

  it("the error joins its datum's ROW, not a series of its own", async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(400, 200);
    await page.getByTestId('mode-error-bars').click();
    await nameTheError('SD');
    await dragMarker(400, 200, 400, 160);
    // No bespoke "Error bars" table, no ± column: recording, not interpretation.
    expect(await textOf('points-table')).not.toMatch(/±/);
    // ⚑⚑ And exactly ONE series column block, where the old model made three.
    // The side-by-side layout aligned three series BY ROW INDEX, which implied a
    // pairing the model did not hold and showed point 1's caps against the datum
    // at x = 10 -- the screenshot that made David say "the workflow is just not
    // amenable to do that".
    expect(await page.getByTestId('series-col-0').count()).toBe(1);
    expect(await page.getByTestId('series-col-1').count()).toBe(0);
    // One row, not three: a cap is part of a reading, not another reading.
    expect(await page.locator('[data-testid^="point-row-"]').count()).toBe(1);
  });

  it('keyboard Del on a datum takes its error bar with it - the fourth delete door (2026-07-22 audit)', async () => {
    // The Eraser / Select+Del / right-click doors all cascade; the Place-Point
    // keyboard Del must too, or it leaves the caps behind (the old model then
    // re-matched them to the wrong datum and fabricated a whisker on export).
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(400, 200); // datum on Series 1
    await page.getByTestId('mode-error-bars').click();
    await nameTheError('SD');
    await dragMarker(400, 200, 400, 160);
    expect(Number(await errorCell(0, 'upper'))).toBeCloseTo(6, 1);

    // Back in Place Point: select the datum via its table row (a canvas click
    // here would ADD a point), then press Del.
    await pickTool('place-point');
    await page.getByTestId('point-row-0').click();
    await page.keyboard.press('Delete');
    await page.waitForTimeout(150);

    // The datum AND both caps are gone - no half-bar left behind, and no stray
    // cap markers floating on the canvas with no data point under them.
    expect(await page.locator('[data-testid^="point-row-"]').count()).toBe(0);
    const names = await page.locator('[data-testid="series-select"] option').allTextContents();
    expect(names.join('|')).toMatch(/\(0\)/);
  });

  it('refuses to hang a cap on nothing - a press off-datum pans instead', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(400, 200);
    await page.getByTestId('mode-error-bars').click();
    // ⚠️ NAMED FIRST, DELIBERATELY. Without this the drag is refused for a
    // NAMING reason and the snap check never runs - the test would pass against
    // its own defect. (And its old assertion, "no series called SD exists", went
    // vacuous the moment B4 stopped making series at all: under the new model no
    // capture creates one, so it could no longer fail.)
    await page.getByTestId('error-base-name').fill('SD');
    // Press far from any datum: no snap, so no link drag and nothing recorded.
    await dragMarker(420, 120, 420, 90);
    expect(await textOf('points-table')).not.toMatch(/SD upper/);
    expect(await page.locator('[data-testid^="error-cell-"]').count()).toBe(0);
  });

  it('is greyed until a series has points to attach error to (v0.8, David)', async () => {
    // Error bars are a property of a point: with nothing traced there is nothing
    // to attach error to, so the rail tool is disabled rather than clickable-
    // with-a-hint. A greyed tool that only wakes once there's data states its
    // precondition without a mystery -- the button's own state is the message.
    await resetWorkspace('xy');
    // Uncalibrated, no points -> disabled.
    expect(await page.getByTestId('mode-error-bars').isDisabled()).toBe(true);
    await calibrateXYStandard();
    // Calibrated but still no data point -> still disabled.
    expect(await page.getByTestId('mode-error-bars').isDisabled()).toBe(true);
    // Place one point -> now there's a series to attach error to.
    await clickAt(400, 200);
    expect(await page.getByTestId('mode-error-bars').isDisabled()).toBe(false);
    await page.getByTestId('mode-error-bars').click();
    expect(await page.getByTestId('mode-error-bars').getAttribute('aria-pressed')).toBe('true');
  });

  it('names are derived visibly - "SD" becomes "SD upper"/"SD lower" before you drag', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(400, 200);
    await page.getByTestId('mode-error-bars').click();
    await page.getByTestId('error-base-name').fill('95% CI');
    expect(await textOf('error-name-hint')).toMatch(/95% CI upper/);
    expect(await textOf('error-name-hint')).toMatch(/95% CI lower/);
  });

  it('⚑⚑ the name field starts EMPTY - we do not choose the reading for the user', async () => {
    // The design refused an `errorKind` field on purpose: "the kind is not in
    // the geometry, it is in the figure's caption, so we could only ask the user
    // to type it, and asking means offering a default, which is LabPlot's ±30 all
    // over again". The code then pre-filled 'SD' and re-applied it in the hint if
    // you cleared the box, so a figure captioned 95% CI recorded as SD unless the
    // user noticed. B4 raises the stakes: the name is now the EXPORT COLUMN
    // HEADER, so the invented label rides into the file.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(400, 200);
    await page.getByTestId('mode-error-bars').click();
    expect(await page.getByTestId('error-base-name').inputValue()).toBe('');
    // And the card must not fabricate one in its own description either.
    expect(await textOf('error-name-hint')).not.toMatch(/SD upper/);
  });

  it('⚑ with no name the card asks for one instead of promising an outcome', async () => {
    // The third defect, stacked: the model REFUSES the drag with "name the error
    // first" while the card simultaneously promised "Records into SD upper and SD
    // lower". The card described an outcome that could not happen.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(400, 200);
    await page.getByTestId('mode-error-bars').click();
    expect(await textOf('error-name-hint')).toMatch(/[Nn]ame/);
    await page.getByTestId('error-base-name').fill('SEM');
    expect(await textOf('error-name-hint')).toMatch(/SEM upper/);
  });

  it('⚑ common kinds are OFFERED, with nothing preselected', async () => {
    // "Anything we present to the user should be out of convenience, not
    // absolutes" (David). Offering the vocabulary helps TRANSCRIPTION;
    // preselecting one INVENTS a reading.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(400, 200);
    await page.getByTestId('mode-error-bars').click();
    const options = await page.locator('#error-kind-suggestions option').evaluateAll((els) =>
      els.map((e) => (e as HTMLOptionElement).value)
    );
    expect(options).toContain('SD');
    expect(options).toContain('SEM');
    expect(options).toContain('95% CI');
    expect(await page.getByTestId('error-base-name').inputValue()).toBe('');
  });
});

/**
 * Checkpoint 71 - "Reset calibration" is honest and undoable.
 *
 * Found by the fourth-pass audit of WPD's controller layer, which enumerated
 * every *refusal* WPD performs. The input-validation half of that seam was
 * recovered at checkpoint 69; this is the other half - WPD's
 * destructive-action confirmations (`okCancelPopup` appears 4x in its
 * controllers; the new app had exactly one `window.confirm` anywhere).
 *
 * The bug: the button says "Reset calibration" but discarded every series,
 * point and measurement - verified at 250 points across 2 series -> 0 - while
 * `history.reset()` emptied the undo stack so none of it came back, and
 * `markClean()` disarmed the unsaved-work guard too. Both safety nets down, no
 * dialog, and a label that actively promises the data is safe.
 */
describe('Workspace: Reset calibration is honest and undoable (checkpoint 71)', () => {
  it('warns before discarding traced data - naming what is actually lost', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(400, 175);
    dialogMessages.length = 0;
    await page.getByTestId('reset-calibration').click();
    await page.waitForTimeout(200);
    // The label says "calibration"; the dialog must say what really goes.
    expect(dialogMessages.join(' ')).toMatch(/clear every data point/i);
  });

  it('does NOT nag when there is nothing to lose', async () => {
    await resetWorkspace('xy');
    await markDataArea(100, 100, 400, 250); // the card asks for the data area first (v2.7)
    await clickAt(100, 250); // a lone calibration handle, no data
    await confirmValue('0');
    dialogMessages.length = 0;
    await page.getByTestId('reset-calibration').click();
    await page.waitForTimeout(200);
    // A dialog on a free action is noise the user learns to dismiss - which is
    // exactly how a real warning gets ignored later.
    expect(dialogMessages).toEqual([]);
  });

  it('confirms before "Clear all points" wipes a series, and is undoable', async () => {
    // Audit follow-up: Clear-all-points and Delete-series wiped a whole series
    // with no dialog while Reset/Remove-figure confirmed. Now all four confirm,
    // gated on there being something to lose (same as Reset above).
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(400, 175);
    dialogMessages.length = 0;
    await page.getByTestId('clear-points').click();
    await page.waitForTimeout(200);
    expect(dialogMessages.join(' ')).toMatch(/every point in the active series/i);
    // The dialog is auto-accepted (as a user clicking Ok), so the point is gone.
    expect(await page.locator('[data-testid^="point-row-"]').count()).toBe(0);
  });

  it('is undoable - Ctrl+Z brings the data back', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(400, 175); // (5, 5)
    await clickAt(400, 100); // (10, 10)
    expect(await page.locator('[data-testid^="point-row-"]').count()).toBe(2);

    await page.getByTestId('reset-calibration').click(); // dialog auto-accepted
    await page.waitForTimeout(250);
    expect(await page.locator('[data-testid^="point-row-"]').count()).toBe(0);

    await page.keyboard.press('Control+z');
    await page.waitForTimeout(300);
    // The whole point: history.reset() used to make this unrecoverable.
    expect(await page.locator('[data-testid^="point-row-"]').count()).toBe(2);
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);
  });
});

/**
 * Checkpoint 73 - capability gates, not identity gates.
 *
 * Found by the fourth-pass audit of our OWN new code: Histogram and Error Bars
 * build a real XYAxes with identical steps and a working dataToPixel, but six
 * sites tested `config.id === 'xy'` - the config's NAME rather than the axes'
 * CAPABILITY. So those charts silently lost Curve Fit, slope measurement,
 * auto-straighten and click-to-edit, and were told "Calibrate an XY chart
 * first" on a chart the user had just calibrated as XY.
 */
describe('Workspace: capability gates (checkpoint 73)', () => {
  // Checkpoint 73's headline test ("offers Curve Fit on an Error Bars chart,
  // fitting the Values only - n = 3 points from 9 placed") is GONE, deliberately,
  // and it is worth saying why rather than leaving a hole.
  //
  // It proved that getFitPoints' group-skipping branch (written at ckpt 27,
  // unreachable until 73) was finally live. Checkpoint 79 retires the "Error
  // Bars" graph type, which was the only config that was XY-backed AND grouped
  // AND curve-fittable - so that branch is unreachable again. **That is correct,
  // not a regression:** the branch only ever existed to skip Upper/Lower groups
  // in the tuple model, and under the error model an error series is an ordinary
  // ungrouped series, so there is nothing to skip. Curve Fit through a series
  // that has error is now just Curve Fit through an XY series, covered by the
  // ckpt 27 tests. The surviving grouped type (Box Plot, on Bar) does not offer
  // Curve Fit at all. Logged for the audit rather than fixed here: getFitPoints'
  // group-skipping is now dead code.
  it('does NOT offer Curve Fit on a Histogram - fitting bin corners is meaningless', async () => {
    await resetWorkspace('histogram');
    await calibrateXYStandard();
    // Group 0 is "Bin start", so a fit would run through bin corners.
    expect(await page.getByTestId('curve-fit-trigger').count()).toBe(0);
  });

  it('keeps Geometry XY-only - it rejects grouped datasets outright', async () => {
    // A capability check here would be worse UX: the panel would open and could
    // only ever print an error (engine/geometryPanel.ts:28).
    // Vehicle changed to Histogram at ckpt 79 (was the retired Error Bars type):
    // it is the surviving XY-backed GROUPED config, which is what this asserts.
    await resetWorkspace('histogram');
    await calibrateXYStandard();
    expect(await page.getByTestId('geometry-trigger').count()).toBe(0);
    await resetWorkspace('xy');
    await calibrateXYStandard();
    expect(await page.getByTestId('geometry-trigger').count()).toBe(1);
  });

  it('measures a slope on a Histogram instead of demanding an XY chart', async () => {
    // Vehicle changed to Histogram at ckpt 79 (was the retired Error Bars type).
    // The gate under test is unchanged and still load-bearing: `axesKind === 'xy'`
    // rather than `config.id === 'xy'`, so a chart that IS XY underneath but is
    // not NAMED xy keeps its capabilities.
    await resetWorkspace('histogram');
    await calibrateXYStandard();
    await enterMeasureMode();
    await clickAt(350, 250);
    await clickAt(450, 200);
    await page.waitForTimeout(200);
    // Slope needs only pixelToData, which this chart has -- so the Slope tool is
    // offered (icon-only strip now, v1.1 step 2; no label text to match).
    expect(await page.getByTestId('measure-tool-slope').isVisible()).toBe(true);
  });
});

// Checkpoint 75. Series names stop being cosmetic here: the error-capture model
// (docs/error-bars-design.md) relates one series to another BY NAME, so a
// duplicate is an ambiguous relationship rather than an untidy column header.
describe('series names are unique (checkpoint 75)', () => {
  // Local, matching this file's established idiom (the checkpoint 25/66/70
  // blocks each keep their own pair rather than sharing a hoisted one).
  function tempFilePathNames(extension: string): string {
    return path.join(os.tmpdir(), `plottracer-e2e-names-${Date.now()}-${Math.random().toString(36).slice(2)}.${extension}`);
  }
  async function stubSaveDialogNames(targetPath: string) {
    await app.evaluate(({ dialog }, p) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: p });
    }, targetPath);
  }

  it('adding a series after renaming onto its number no longer collides', async () => {
    // The live bug this checkpoint found, driven through the real UI: rename
    // "Series 1" to "Series 2", press Add, and both were called "Series 2".
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.getByTestId('series-name').fill('Series 2');
    await page.getByTestId('series-name').blur();
    await addSeries();
    await page.waitForTimeout(100);
    expect(await page.getByTestId('series-name').inputValue()).toBe('Series 3');
  });

  it('refuses a duplicate name, says why, and keeps the previous one', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.getByTestId('series-name').fill('Control');
    await page.getByTestId('series-name').blur();
    await addSeries();
    await page.waitForTimeout(100);
    await page.getByTestId('series-name').fill('Control');
    await page.getByTestId('series-name').blur();
    await page.waitForTimeout(100);

    expect(await textOf('series-name-error')).toMatch(/already exists/i);
    // The name it had before the rejected edit, not the duplicate.
    expect(await page.getByTestId('series-name').inputValue()).toBe('Series 2');
  });

  it('shows the reason live, at the keystroke that causes it', async () => {
    // The point of the draft: you find out while typing, not after looking away.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.getByTestId('series-name').fill('Control');
    await page.getByTestId('series-name').blur();
    await addSeries();
    await page.waitForTimeout(100);
    await page.getByTestId('series-name').fill('Control'); // no blur
    await page.waitForTimeout(100);
    expect(await textOf('series-name-error')).toMatch(/already exists/i);
  });

  it('refuses a blank name', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.getByTestId('series-name').fill('   ');
    await page.getByTestId('series-name').blur();
    await page.waitForTimeout(100);
    expect(await textOf('series-name-error')).toMatch(/needs a name/i);
    expect(await page.getByTestId('series-name').inputValue()).toBe('Series 1');
  });

  it('still accepts an ordinary rename, and exports it as the column header', async () => {
    // The guard must not break the thing it guards: the name is where meaning
    // lives (a series called "SD" IS the error kind), so it has to reach the file.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await page.getByTestId('series-name').fill('Sample A');
    await page.getByTestId('series-name').blur();
    await clickAt(250, 175);
    await page.waitForTimeout(100);

    await page.getByTestId('export-scope-all').click();
    const csvPath = tempFilePathNames('csv');
    await stubSaveDialogNames(csvPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-csv').click();
    await page.waitForTimeout(300);
    expect(fs.readFileSync(csvPath, 'utf8')).toContain('Sample A');
    fs.unlinkSync(csvPath);
  });
});

describe('Workspace: Trace Challenge (v1.2 game)', () => {
  // docs/v2.7-workflow-walk.md, "The Trace Challenge, by hand" (David, 2026-11-08: "manual-only, give it some TLC")
  it('Cancel before the Trace Challenge leaves the figure as it is', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175);
    await expect.poll(() => page.getByTestId('point-row-0').count()).toBe(1);
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('challenge-start').click();
    await page.getByTestId('challenge-intro').waitFor({ state: 'visible' });
    await page.getByTestId('challenge-cancel').click();
    await expect.poll(() => page.getByTestId('challenge-intro').count()).toBe(0);
    expect(await page.getByTestId('point-row-0').count()).toBe(1);
  });

  it('a Trace Challenge round is traced by hand: the automatic tools are greyed in place, and come back after the game', async () => {
    await page.evaluate(() => window.localStorage.setItem('plottracer.challenge.seed', '20260901'));
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('challenge-start').click();
    await page.getByTestId('challenge-intro').waitFor({ state: 'visible' });
    // the intro says so before the clock starts, and names no automatic tool
    const intro = await textOf('challenge-by-hand');
    expect(intro).toMatch(/by hand/);
    expect(intro).not.toMatch(/Auto-extract|auto-trace|flood-fill|guide points|Find lines|Colour trace/);
    await page.getByTestId('challenge-confirm').click();
    await page.getByTestId('challenge-hud').waitFor({ state: 'visible' });
    await expect.poll(() => textOf('challenge-timer'), { timeout: 15000 }).not.toMatch(/0:00\s*$/);
    await page.getByTestId('data-extraction-card').waitFor({ state: 'visible' });
    const reason = (id: string) => page.getByTestId(id).locator('xpath=..').getAttribute('title');
    expect(await page.getByTestId('auto-extract-all').isDisabled()).toBe(true);
    expect(await reason('auto-extract-all')).toBe('The Trace Challenge is traced by hand.');
    for (const m of ['find-lines', 'color-trace', 'segment-fill', 'interpolate']) {
      expect(await page.getByTestId(`extract-tool-${m}`).isDisabled(), m).toBe(true);
      expect(await reason(`extract-tool-${m}`), m).toBe('The Trace Challenge is traced by hand.');
    }
    expect(await page.getByTestId('extract-tool-place-point').isDisabled()).toBe(false);
    await page.getByTestId('challenge-quit').click();
    await expect.poll(() => page.getByTestId('challenge-hud').count(), { timeout: 5000 }).toBe(0);
    // out of the game (it ends on an empty workspace), a calibrated figure has its automatic tools
    await resetWorkspace('xy');
    await calibrateXYStandard(); // which picks Place points, so the Data extraction card is open
    await page.getByTestId('data-extraction-card').waitFor({ state: 'visible' });
    expect(await page.getByTestId('auto-extract-all').isDisabled()).toBe(false);
    expect(await page.getByTestId('extract-tool-find-lines').isDisabled()).toBe(false);
  }, 60000);

  it('plays a full game - pre-calibrated rounds, scoring, reveal, results, high score, then resets', async () => {
    // Electron persists localStorage across launches, so clear the high-score
    // board first -> this run's fresh total always qualifies (deterministic).
    await page.evaluate(() => window.localStorage.removeItem('plottracer.challenge.highscores'));
    // ⚑⚑ SEED THE DRAW, or this test plays a DIFFERENT GAME every run. The pool
    // spans curve, scatter, histogram, bar and box-plot families and each needs
    // its own click pattern, while the clicks below are fixed coordinates - so
    // an unseeded draw made this pass or fail on luck. It did both: the same
    // assertion went red in `fcad2ca` and again on the v2.5 board, each time
    // with nothing wrong in the app.
    // ⚠️ The seed only fixes WHICH figures are drawn. The BAR rounds now aim at
    // the baseline their own prompt names, through the figure's image
    // coordinates; the other families' coordinates are still aimed at nothing in
    // particular, which is a separate defect this does not pretend to fix.
    await page.evaluate(() => window.localStorage.setItem('plottracer.challenge.seed', '20260901'));

    // The app launches with no image; the challenge starts from a clean slate.
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('challenge-start').click();

    // Intro modal -> confirm.
    await page.getByTestId('challenge-intro').waitFor({ state: 'visible' });
    await page.getByTestId('challenge-confirm').click();

    // Rounds. ⚠️ The pool was 4 XY examples when this was written and is not any
    // more - it spans curve, scatter, histogram, bar and box-plot families - so
    // the round count is read off the HUD rather than assumed.
    await page.getByTestId('challenge-hud').waitFor({ state: 'visible' });
    const roundText = await textOf('challenge-round'); // "Round 1/4"
    const rounds = Number(roundText.match(/\/(\d+)/)?.[1] ?? '0');
    expect(rounds).toBeGreaterThanOrEqual(1);

    for (let r = 0; r < rounds; r++) {
      // loadRound is async (fetch + adoptCalibration + image); wait for the fit so
      // the round is genuinely pre-calibrated before we place points.
      await page.waitForTimeout(300);
      await waitForImageFitted();
      // ⚑⚑ WAIT FOR THE ROUND'S OWN CLOCK TO START, which is the app's real
      // readiness signal rather than a guess about it. `loadRound` awaits the
      // image decode and only then enters place-point and stamps
      // `roundStartMs`, so a running clock means the figure is genuinely on
      // screen and clicks will land.
      //
      // ⚠️ IT USED TO WATCH THE TIPS BAR for "Frame the whole figure" going
      // away, and that prompt clears when capture is set - which happened BEFORE
      // the picture existed. So the test proceeded to click at an empty canvas
      // about one run in three, and it was read as flakiness rather than as the
      // defect it was: the round's clock started before the player had anything
      // to trace.
      await expect
        .poll(async () => await textOf('challenge-timer'), {
          timeout: 15000,
          message: 'the round clock never started, so the figure never arrived',
        })
        .not.toMatch(/0:00\s*$/);
      // "Points placed" is FAMILY-AGNOSTIC, counted from the ROWS THAT CARRY A
      // READING: `point-row-` on XY/scatter, `tuple-derived-` on bar/pie/box,
      // `bin-row-` on a histogram. The very first click of a round can race the
      // async setup, so retry until one registers.
      //
      // ⚠️ IT USED TO READ THE SERIES DROPDOWN's "Series 1 (N)", and that count
      // is GONE for every type whose record is not points (2026-08-26): a
      // histogram said `Series 1 (20)` over ten bins and a bar `Series 1 (30)`
      // over fifteen bars, because two corners make one reading. So this guard
      // went red on the next full board - correctly, having lost its instrument
      // rather than its subject.
      //
      // ⚑ A DECLARED CATEGORY IS NOT A READING, which is why this counts
      // `tuple-derived-` and not table rows. Since v2.4 a calibrated bar chart
      // has one row per declared category BEFORE anything is captured, so a row
      // count would have made this guard pass without a single point being
      // placed - the exact vacuity its own comment below is about.
      const pointCount = async () =>
        page
          .locator(
            '[data-testid^="point-row-"], [data-testid^="tuple-derived-"], [data-testid^="bin-row-"]'
          )
          .count();
      // ⚑⚑ A BAR ROUND IS DRAGGED TO THE BASELINE, BECAUSE THAT IS WHAT THE
      // ROUND'S OWN PROMPT SAYS (v2.5). Bar lost floating to the Span chart, so
      // a bar whose near end misses the baseline has no value at all - and this
      // loop's fractional clicks, aimed at nothing in particular, produced
      // exactly that: four rounds of two-ended bars and a `Points placed` guard
      // reading zero. The old pattern only ever passed because the interval
      // fallback caught it, which is a fixture proving less than its name.
      //
      // ⚑ THE BASELINE IS AT IMAGE y 660.28 on every bar example in the pool -
      // read from their committed `.truth.json` anchors (`p1.py`), which are the
      // instrument this project already trusts, not a number found by nudging.
      // A future bar figure drawn to another layout fails this guard loudly
      // instead of silently recording nothing, which is the right way round.
      //
      // ⚠️ THE UPPER END IS A POINT ON THE BAR, NOT ITS MEASURED TOP. This guard
      // asks whether a reading REGISTERS, never whether it is accurate (the
      // scoring tests do that), and pretending otherwise would be the vacuity
      // its own neighbours warn about.
      const barRound = /baseline/.test(await textOf('challenge-hud'));
      if (barRound) {
        for (const ix of [170, 380, 590]) {
          const top = await imagePoint(ix, 500);
          const foot = await imagePoint(ix, 660.28);
          await dragMarker(top.lx, top.ly, foot.lx, foot.ly);
        }
      } else {
        // ⚑ FRACTIONS OF THE CANVAS, not absolute pixels: the figure is fitted to
        // the container, so a fixed offset lands on a different part of the
        // picture whenever the window size differs. That was the last of this
        // guard's three nondeterminisms, after the unseeded draw and the
        // decode/fit race.
        for (let attempt = 0; attempt < 12 && (await pointCount()) === 0; attempt++) {
          await clickFrac(0.36 + attempt * 0.012, 0.46);
          await page.waitForTimeout(120);
        }
        await clickFrac(0.52, 0.42);
        await clickFrac(0.64, 0.38);
      }

      if (r === 0) {
        // Pre-calibration proof: the round is already calibrated (the player never
        // saw a calibration step).
        expect(await textOf('calib-status')).toMatch(/^Calibrated/);
        // Regression guard: the figure must be CAPTURED so clicks actually place
        // points (this silently placed nothing while capture stayed pending -- the
        // game was unplayable while the e2e "passed" scoring empty extractions).
        expect(await pointCount()).toBeGreaterThan(0);
      }

      await page.getByTestId('challenge-done').click();
      await page.getByTestId('challenge-reveal').waitFor({ state: 'visible' });
      expect(await textOf('challenge-round-adjusted')).toMatch(/\d/);
      await page.getByTestId('challenge-next').click();
      await page.waitForTimeout(80);
    }

    // Results: a total time, and (first ever run) a qualifying high score.
    await page.getByTestId('challenge-results').waitFor({ state: 'visible' });
    expect(await textOf('challenge-total')).toMatch(/\d/);
    await page.getByTestId('challenge-qualify').waitFor({ state: 'visible' });
    await page.getByTestId('challenge-name').fill('Tester');
    await page.getByTestId('challenge-save-score').click();
    expect(await textOf('challenge-highscores')).toContain('Tester');

    // Finish -> back to the blank opening state (no image, challenge gone).
    await page.getByTestId('challenge-finish').click();
    await page.waitForTimeout(150);
    expect(await page.getByTestId('challenge-hud').count()).toBe(0);
    expect(await page.getByTestId('challenge-results').count()).toBe(0);
    expect(await textOf('tips-bar')).toMatch(/Open an image/i);
  }, 60000); // a full 5-round game (image loads + per-round waits) exceeds the 15s default
});


/**
 * Spider / radar charts (v1.4).
 *
 * The UI half of the version. What is worth an e2e rather than a unit test is
 * everything a stray `config.steps` read would break: a spider's calibration
 * length lives in the SESSION, so the card, the progress line and the handle
 * markers all have to walk the unrolled list. A unit test cannot see any of that.
 */
describe('fold-out cards do not overflow sideways', () => {
  // ⚑ A horizontal scrollbar inside a card is never a design choice, and it is
  // easy to reintroduce: `overflowY: 'auto'` makes CSS compute overflow-x to
  // `auto` as well, so one button label a few pixels too wide grows a bar across
  // the whole card. Measured rather than eyeballed.
  it('the Image card fits its own content', async () => {
    await resetWorkspace('spider');
    await page.getByTestId('mode-image-edit').click();
    await page.getByTestId('image-edit-card').waitFor({ state: 'visible' });
    const overflow = await page.getByTestId('image-edit-card').evaluate((el) => el.scrollWidth - el.clientWidth);
    expect(overflow).toBeLessThanOrEqual(0);
  });
});

describe('OpenDocument export', () => {
  // ⚑ ODF is the ISO standard (26300) and several EU administrations require it
  // for public documents - the format this project's own reasoning argues for.
  // What the e2e adds over the engine's structural tests is that the app writes
  // a real file through the production save path, byte for byte.
  it('writes a real .ods a spreadsheet application can sniff', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175);

    const odsPath = path.join(os.tmpdir(), `plottracer-ods-${process.pid}.ods`);
    await app.evaluate(({ dialog }, p) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: p });
    }, odsPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-ods').click();
    await expect.poll(() => (fs.existsSync(odsPath) ? fs.statSync(odsPath).size : 0)).toBeGreaterThan(0);

    const bytes = new Uint8Array(fs.readFileSync(odsPath));
    // The rule readers enforce: mimetype first, and STORED (method 0), sniffed at
    // a fixed offset. A deflated or misplaced mimetype is a valid ZIP that
    // LibreOffice refuses.
    expect(Buffer.from(bytes.subarray(30, 38)).toString()).toBe('mimetype');
    expect(bytes[8]! | (bytes[9]! << 8)).toBe(0);
    expect(Buffer.from(bytes.subarray(38, 84)).toString()).toBe('application/vnd.oasis.opendocument.spreadsheet');

    const entries = unzipSync(bytes);
    expect(Object.keys(entries)).toContain('content.xml');
    const content = strFromU8(entries['content.xml']!);
    expect(content).toContain('<table:table ');
    expect(content).toContain('office:value-type="float"'); // the traced point, as a number

    fs.unlinkSync(odsPath);
  });
});

describe('spider charts', () => {
  // Centre of the canvas-local coordinates used throughout, with rays at 110px.
  // ⚑ Kept well clear of the LEFT of the canvas: the fold-out calibration card
  // overlays it, so a click at a small x lands on the card and silently places
  // nothing (the long-standing trap that moved this suite's other seeds to
  // x > 350). At CX 520 / R 110 the leftmost ray reaches x = 410.
  const CX = 520;
  // ⚑ `let`: a walk whose card covers the top spoke pans the figure out from under it, as a user does, and the
  // centre moves with the figure (panClearOfCard)
  let CY = 320;
  const R = 110;
  afterEach(() => {
    CY = 320;
  });
  /** Pan the figure down with the middle button, as a user does when the calibration card covers the top spoke (a
   * five-axis card, with its Data area row, reaches below it); every later click follows the figure. */
  async function panClearOfCard() {
    await refreshCanvasBox();
    const before = await viewOffset();
    await page.mouse.move(canvasBox.x + 900, canvasBox.y + 450);
    await page.mouse.down({ button: 'middle' });
    await page.mouse.move(canvasBox.x + 900, canvasBox.y + 570, { steps: 6 });
    await page.mouse.up({ button: 'middle' });
    await page.waitForTimeout(150);
    CY += (await viewOffset())[1] - before[1];
  }
  const spoke = (i: number, n: number, radius = R): [number, number] => [
    CX + radius * Math.sin((2 * Math.PI * i) / n),
    CY - radius * Math.cos((2 * Math.PI * i) / n),
  ];

  /** Walk the whole calibration: centre, then one click + value + name per axis. */
  /** Open the spider example's REAL calibration as a project.
   *
   * ⚑ Built in-process rather than driven through seven canvas clicks: the
   * view transform is fitted asynchronously and re-fitted by capture, so a
   * transform read one frame early shifts every click and surfaces seconds
   * later as a value field that never appeared. That cost the trace test three
   * flaky runs. The clicking path is covered thoroughly elsewhere.
   */
  async function openSpiderTruthProject() {
  const fixture = (() => {
    const session = new CalibrationSession(SPIDER_AXES_CONFIG);
    while (session.getRepeatCount() < spiderTruth.axes.length) session.addRepeat();
    const origin = spiderTruth.calibration.anchors['origin']!;
    session.handleCalibrationClick(origin.px, origin.py);
    session.confirmCalibrationValues(['0']);
    for (const axis of spiderTruth.axes) {
      const anchor = spiderTruth.calibration.anchors[`spoke${axis.axis}`]!;
      session.handleCalibrationClick(anchor.px, anchor.py);
      session.confirmCalibrationValues([String(axis.max), axis.name]);
    }
    if (!session.runCalibration()) throw new Error('fixture calibration failed');
    const png = path.join(REPO_ROOT, 'samples/spider-material-profile.png');
    const result = serializeProject(
      session,
      `data:image/png;base64,${fs.readFileSync(png).toString('base64')}`,
      'spider-material-profile.png'
    );
    if ('error' in result) throw new Error(`fixture build failed: ${result.error}`);
    const filePath = path.join(os.tmpdir(), `plottracer-spider-truth-${process.pid}.json`);
    fs.writeFileSync(filePath, JSON.stringify(result), 'utf8');
    return filePath;
  })();

  try {
    await app.evaluate(({ dialog }, p) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
    }, fixture);
    await page.getByTestId('open-project').click();
  } finally {
    // Restore immediately, so a failure here cannot silently re-point every later
    // test's Open dialog at this fixture.
    await app.evaluate(({ dialog }, p) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
    }, SAMPLE_IMAGE);
  }
  await waitForImageFitted();
  }

  async function calibrateSpider(names: string[], values: string[], centre = '0') {
    const n = names.length;
    for (let i = 3; i < n; i++) await page.getByTestId('add-repeat-step').click();
    await markDataArea(CX - 1.4 * R, CY - 1.4 * R, CX + 1.4 * R, CY + 1.4 * R); // the data area first, as the card asks (v2.7, every graph type)
    // The centre's value is asked ON the centre click now, inline beside the chip
    // with the same confirm button as every other value (David, 2026-07-27) --
    // not in a global-field row that only appeared once every point was placed.
    await clickAt(CX, CY);
    await confirmValues([centre]);
    for (let i = 0; i < n; i++) {
      const [px, py] = spoke(i, n);
      await clickAt(px, py);
      await confirmValues([values[i]!, names[i]!]);
    }
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    // ⚑ Calibrate picks no tool since v2.7 (David, 2026-11-01); the callers place points next, so the helper
    // does what that user does next.
    await pickTool('place-point');
  }

  it('prefills the centre value and lets an axis go unnamed', async () => {
    // ⚑ Two things a user hits immediately, neither visible to a unit test.
    // (1) `defaultValue` was declared on the centre's field and read by nothing, so
    // the 0 the config promised never appeared and had to be typed every time.
    // (2) The name field is optional in the model but was labelled just "Name"
    // beside a required value, which reads as required - the same reason Polar's
    // unused theta says "(optional)" in its own label.
    await resetWorkspace('spider');
    await markDataArea(CX - 1.4 * R, CY - 1.4 * R, CX + 1.4 * R, CY + 1.4 * R); // the data area first, as the card asks (v2.7, every graph type)
    await clickAt(CX, CY);
    expect(await page.locator('[data-testid="data-value-input"]').inputValue()).toBe('0');
    await page.locator('[data-testid="confirm-data-value"]').click();

    // Place the first axis with a VALUE but no name, and confirm it is accepted.
    const [px, py] = spoke(0, 3);
    await clickAt(px, py);
    expect(await page.locator('[data-testid="data-value-input-1"]').getAttribute('placeholder')).toContain('optional');
    await page.locator('[data-testid="data-value-input"]').click();
    await page.keyboard.type('120');
    await page.locator('[data-testid="confirm-data-value"]').click();
    await page.waitForTimeout(120);
    // It advanced to the next axis, so the blank name did not block the step.
    expect(await textOf('calibrated-status')).toBe('2/4 set');
  });

  it('is offered in the graph-type dropdown, and starts at three axes', async () => {
    await resetWorkspace('spider');
    // ⚑ The count and the add control are visible BEFORE anything is placed. An
    // affordance that appears only once the third axis is done would be an
    // invisible precondition: you would have to already know it exists.
    expect(await textOf('repeat-count')).toMatch(/3 axes/);
    expect(await page.getByTestId('add-repeat-step').count()).toBe(1);
    // Centre + three axes, not the config's single step.
    expect(await textOf('calibrated-status')).toBe('0/4 set');
    // And the centre's value is asked right there, inline, with 0 prefilled.
    await page.getByTestId('calib-chip-origin').waitFor({ state: 'visible' });
    await page.getByTestId('calib-chip-spoke3').waitFor({ state: 'visible' });
  });

  it('grows and shrinks the calibration with the figure', async () => {
    await resetWorkspace('spider');
    await page.getByTestId('add-repeat-step').click();
    await page.getByTestId('add-repeat-step').click();
    expect(await textOf('repeat-count')).toMatch(/5 axes/);
    expect(await textOf('calibrated-status')).toBe('0/6 set');
    await page.getByTestId('calib-chip-spoke5').waitFor({ state: 'visible' });

    await page.getByTestId('remove-repeat-step').click();
    expect(await textOf('repeat-count')).toMatch(/4 axes/);
    expect(await page.getByTestId('calib-chip-spoke5').count()).toBe(0);
  });

  it('refuses to shrink below the three a spider needs', async () => {
    await resetWorkspace('spider');
    expect(await page.getByTestId('remove-repeat-step').isDisabled()).toBe(true);
  });

  it('undoes and redoes a change to the axis count', async () => {
    // ⚑ Both buttons commit an undo entry, so the count is on the stack like any
    // other action -- but the snapshot did not carry it, so pressing undo left the
    // card reading the NEW count with the entry consumed. The engine test covers
    // the state; this covers what the user sees, which is the only place the count
    // is ever read from.
    await resetWorkspace('spider');
    await page.getByTestId('add-repeat-step').click();
    expect(await textOf('repeat-count')).toMatch(/4 axes/);

    await page.getByTestId('undo').click();
    expect(await textOf('repeat-count')).toMatch(/3 axes/);
    expect(await textOf('calibrated-status')).toBe('0/4 set');
    expect(await page.getByTestId('calib-chip-spoke4').count()).toBe(0);

    await page.getByTestId('redo').click();
    expect(await textOf('repeat-count')).toMatch(/4 axes/);
    await page.getByTestId('calib-chip-spoke4').waitFor({ state: 'visible' });
  });

  it('calibrates, then captures one value per named axis', async () => {
    await resetWorkspace('spider');
    await calibrateSpider(['Strength', 'Weight', 'Cost'], ['100', '100', '100']);
    expect(await textOf('calibrated-status')).toBe('Calibrated ✓');

    // The capture slots are the axes' own names, which no static config could hold.
    expect(await textOf('tips-bar')).toContain('Strength');

    // Halfway out along each ray reads 50 on each axis's own scale.
    for (let i = 0; i < 3; i++) await clickAt(...spoke(i, 3, R / 2));
    // ⚑ One ROW per axis, one COLUMN per series (David, 2026-07-27). The
    // point-group table this replaced showed the ACTIVE series only, so adding a
    // second series made the first one's readings vanish off the screen.
    // ⚑ The axis names live in EDITABLE fields now (they are transcription, and a
    // typo must be fixable), so they are read back as input values rather than as
    // table text - the same way the bar Category column is read.
    expect(await textOf('spider-axis-name-0')).toBe('Strength');
    expect(await textOf('points-table')).toContain('50');
    expect(await textOf('tips-bar')).toMatch(/Strength/);
  });

  it('tells the user WHERE to aim, and calls a tuple by its own name', async () => {
    // ⚑ Two v1.3-gate lessons applied up front rather than found at the gate.
    // (1) On a spider the click's distance along the ray IS the number, exactly as
    // a bar's click height is - the generic point-group tip ("filling Strength")
    // never says that, which is the same silence that let the bar midpoint error
    // through. (2) The shared tuple line falls back to Box Plot's "box" unless the
    // config declares its own noun, which is how Histogram's bins once announced
    // themselves as "new box".
    await resetWorkspace('spider');
    await calibrateSpider(['Strength', 'Weight', 'Cost'], ['100', '100', '100']);

    const tip = await textOf('tips-bar');
    expect(tip).toContain('Strength');
    expect(tip).toMatch(/along that ray/i);
    expect(tip).toContain('profile');
    expect(tip).not.toContain('box');
  });

  it('keeps the calibrated axis rays drawn on the figure after calibrating', async () => {
    // The overlay is what you AIM at. It is the same preview drawn during
    // calibration, and it stays because the placed handles stay - a spoke's
    // direction comes from a single click, so seeing the ray you implied is the
    // only way to tell it matches the ray the figure drew.
    await resetWorkspace('spider');
    await calibrateSpider(['Strength', 'Weight', 'Cost'], ['100', '100', '100']);
    expect(await textOf('calibrated-status')).toBe('Calibrated ✓');
    expect(await page.getByTestId('calib-preview-segments').textContent()).toBe('3');
  });

  it('draws the axis the cursor is filling as the live one, and follows it round', async () => {
    // ⚑ Prevention rather than correction. Spoke order is deliberately unenforced
    // at calibration, so the capture cursor walks the spokes in CALIBRATION order,
    // which need not match the visual order round the chart - a user going
    // clockwise by eye can drift out of step and click the wrong vertex, and the
    // click would be projected onto whichever axis the cursor was actually on. At
    // 120 degrees that turns an intended 50 into -25, on the right row, looking
    // entirely deliberate. Showing which ray is live stops the drift happening.
    await resetWorkspace('spider');
    await calibrateSpider(['Strength', 'Weight', 'Cost'], ['100', '100', '100']);
    expect(await textOf('calib-preview-emphasis')).toBe('0');

    await clickAt(...spoke(0, 3, R / 2));
    expect(await textOf('calib-preview-emphasis')).toBe('1');
    await clickAt(...spoke(1, 3, R / 2));
    expect(await textOf('calib-preview-emphasis')).toBe('2');
    // ...and rolls round to the first axis of the next profile.
    await clickAt(...spoke(2, 3, R / 2));
    expect(await textOf('calib-preview-emphasis')).toBe('0');
  });

  it('snaps a captured point onto its axis, and says so when the click was nearer another', async () => {
    await resetWorkspace('spider');
    await calibrateSpider(['Strength', 'Weight', 'Cost'], ['100', '100', '100']);

    // Slot 1 is Strength, but this click lands over on the Weight ray.
    await clickAt(...spoke(1, 3, R / 2));

    // ⚑ The notice is raised AT CAPTURE, from the click before it is snapped -
    // afterwards the stored point is on its ray and there is nothing left to
    // measure. It is shown, never recorded: no other graph type stores such a
    // thing, and once the dot visibly sits on the axis the user stops aiming
    // perpendicular-accurately, so a stored offset would misrepresent them.
    const notice = await textOf('off-axis-warning');
    expect(notice).toContain('Strength');
    expect(notice).toContain('Weight');
    expect(notice).toMatch(/px off/);

    // The value recorded is the projection onto the axis it was captured against -
    // 50 out along a ray 120 degrees away reads -25, not the 50 the Weight ray
    // would have given. Reading the nearest ray would have looked entirely
    // plausible and been off a different axis's scale.
    // Matched loosely: the canvas is fitted/zoomed, so a click lands at the
    // nearest device pixel rather than at exact ideal geometry. What is being
    // asserted is the SIGN and magnitude - a Weight-ray reading would be +50.
    expect(await textOf('points-table')).toMatch(/-2[45]\./);
  });

  it('types a value into a cell and slides that point along its own axis', async () => {
    // David: "I should be able to both edit the number OR move the point on the
    // axis." Dragging already worked (updateDataPointPixel snaps to the point's own
    // spoke); commitDataPointEdit bailed on anything but XY, so the number in the
    // table was read-only with no sign that it was.
    await resetWorkspace('spider');
    await calibrateSpider(['Strength', 'Weight', 'Cost'], ['100', '100', '100']);
    for (let i = 0; i < 3; i++) await clickAt(...spoke(i, 3, R / 2));

    await page.getByTestId('spider-value-0-0').dblclick();
    await page.keyboard.press('Control+a');
    await page.keyboard.type('75');
    await page.keyboard.press('Enter');
    await page.waitForTimeout(150);

    // ⚑ The number read back is derived from the PIXEL, through the same projection
    // that produced the old one - so this passing means the marker actually moved
    // out along the ray, not that the cell is holding typed text.
    // ⚑ IN BRACKETS SINCE v2.3 (A4): the reading is the user's, taken with a
    // better instrument, and the record says which instrument took it. The
    // number is unchanged; the mark travels beside it.
    expect(await textOf('spider-cell-0-0')).toMatch(/^\[75/);
    // ...and the key to the mark is on screen, in the same words every other
    // type shows it in.
    expect(await textOf('supplied-legend')).toContain('user edited value');
    // ...and only that point moved: the other two axes still read what was clicked.
    // (Matched loosely, like the off-axis test above: the canvas is fitted, so the
    // original clicks landed at the nearest device pixel rather than at exact
    // geometry. What is asserted is that they did not MOVE.)
    expect(await textOf('spider-cell-0-1')).toMatch(/^(49|50)/);
    expect(await textOf('spider-cell-0-2')).toMatch(/^(49|50)/);
  });

  it('lets a cell reach a point the canvas keeps inert, and the live ray follows it', async () => {
    // ⚑ Two behaviours that shipped in fc19687 without coverage. Points of an
    // INACTIVE series are deliberately inert on the canvas so a click can never land
    // on the wrong series - which leaves the table as the only route to them. And
    // the live-ray highlight has to follow the SELECTION, or it points at the axis
    // the next capture would fill while the selected point sits on another.
    await resetWorkspace('spider');
    await calibrateSpider(['Strength', 'Weight', 'Cost'], ['100', '100', '100']);
    for (let i = 0; i < 3; i++) await clickAt(...spoke(i, 3, R / 2));

    await addSeries();
    await page.waitForTimeout(150);
    await clickAt(...spoke(0, 3, R / 3));
    // Series 2 is active and its cursor has rolled on to Weight, so THAT is the live
    // ray; series 1's numbers are plain text, not editable.
    expect(await textOf('calib-preview-emphasis')).toBe('1');
    expect(await page.getByTestId('spider-value-0-0').count()).toBe(0);

    // Clicking series 1's Cost cell reaches back into the other series.
    await page.getByTestId('spider-cell-0-2').click();
    await page.waitForTimeout(150);
    // The highlight moved to the PICKED point's axis (Cost, index 2) rather than
    // staying on the capture cursor...
    expect(await textOf('calib-preview-emphasis')).toBe('2');
    // ...and series 1 is active again, so its cells now offer the edit.
    await page.getByTestId('spider-value-0-2').waitFor({ state: 'visible' });
  });

  it('offers Colour trace, the axis-aware mechanism, as the only automatic tool', async () => {
    // ⚑ Spider is the one point-group type auto-extract is offered for, and the
    // exception is a correctness one: its slots ARE the axes the trace searches, so
    // every reading has a home it was measured against. Fill a region and Follow guide
    // points do not apply - they produce ordinary points, which a spider series has no
    // slot for, so they would have run and recorded nothing. Since v2.7 they keep their
    // place in the Data extraction card, greyed (David, 2026-10-31).
    await resetWorkspace('spider');
    await calibrateSpider(['Strength', 'Weight', 'Cost'], ['100', '100', '100']);
    expect(await page.getByTestId('extract-tool-color-trace').isDisabled()).toBe(false);

    await selectAutoExtract('colour');
    expect(await page.getByTestId('extract-tool-segment-fill').isDisabled()).toBe(true);
    expect(await page.getByTestId('extract-tool-interpolate').isDisabled()).toBe(true);
    // Nothing to choose between curve and scatter: the rays decide where to read.
    expect(await page.getByTestId('color-trace-shape').isVisible()).toBe(false);
    // what the tool does is the tips bar's to say (v2.7: the card explains only Auto-extract all series)
    expect(await textOf('tips-bar')).toMatch(/one value per axis/i);
  });

  it('traces the bundled figure and recovers its published values', async () => {
    // ⚑ The whole pipeline against ground truth: the app's OWN sample figure, opened
    // for real, calibrated on the anchors its truth file publishes, traced by the
    // colour its generator drew one series in, compared with the values that series
    // states. Six axes running to 120, 60, 25, 100, 80 and 5 - so a reading taken off
    // a neighbouring ray, or off one shared scale, cannot pass by looking plausible.
    // Every other spider test here calibrates INVENTED geometry over the default XY
    // sample: they prove the app self-consistent and nothing more.
    //
    // ⚑ The calibration arrives as a PROJECT rather than as seven computed clicks.
    // Driving it through the canvas means converting image pixels to click points
    // through a view transform that is fitted asynchronously and re-fitted by the
    // capture step - and a transform read one frame early shifts every click, which
    // surfaces seconds later as a value field that never appeared. That cost this
    // test three flaky runs. The clicking path is thoroughly covered by the tests
    // above; what is under test HERE is the trace, so the calibration is built
    // in-process (the same engine the app runs) and opened through the real
    // Open Project.
    await openSpiderTruthProject();
    expect(await textOf('calibrated-status')).toBe('Calibrated ✓');
    // Its six named axes came back as the capture slots.
    expect(await textOf('spider-axis-name-5')).toBe('Cost index');

    // Chitosan film, the navy series.
    await selectAutoExtract('colour');
    await page.getByTestId('color-trace-color').fill('#1f4e79');
    await page.getByTestId('color-trace-tolerance').fill('60');
    await page.getByTestId('color-trace-run').click();
    await page.waitForTimeout(300);

    expect(await textOf('color-trace-info')).toMatch(/Read 6 of 6 axes/);
    const published = spiderTruth.series[0]!.points.map((p) => p.value);
    for (let i = 0; i < published.length; i++) {
      const read = Number(await textOf(`spider-cell-0-${i}`));
      const range = spiderTruth.axes[i]!.max - spiderTruth.axes[i]!.centre;
      // Within 4% of THAT axis's range. The reading is the outer edge of the ink and
      // the figure draws a 7pt marker at each vertex, so it lands a marker's radius
      // proud of the published value - about 1.5%, the same on every axis. A reading
      // off a neighbouring ray or a shared scale misses by very much more.
      expect(
        Math.abs(read - published[i]!),
        `${spiderTruth.axes[i]!.name}: read ${read}, published ${published[i]}`
      ).toBeLessThan(range * 0.04);
    }
  });

  it('gives the series the colour it was traced from', async () => {
    // ⚑ David, seeing a green-swatched "Series 3" sitting on the RED curve: series
    // are coloured in creation order, so after tracing three films by colour the
    // markers contradicted the picture underneath them. The series colour's whole
    // job is to say which series this is - and after a By-colour trace the figure's
    // own ink is the strongest answer there is. Display only; the record is
    // untouched, and one undo takes it back with the points.
    // ⚑ The REAL spider figure, not invented geometry over the XY sample. This
    // test used to calibrate a made-up spider on samples/xy-stress-strain.png and
    // trace #1f4e79 out of it with tolerance 255 -- an image that does not contain
    // that ink at all, so the trace answered "No pixels matched that colour", no
    // points were added, and the colour could not be adopted. It passed only by
    // luck of timing. A colour-adoption test needs a figure with the colour in it.
    await openSpiderTruthProject();
    await selectAutoExtract('colour');
    await page.getByTestId('color-trace-color').fill('#1f4e79');
    await page.getByTestId('color-trace-tolerance').fill('60');
    await page.getByTestId('color-trace-run').click();
    await page.waitForTimeout(300);
    // ⚑ Assert the PREMISE before the conclusion. The figure's ink is adopted only
    // if the trace actually read something, so without this the test reports a
    // confusing colour mismatch when the real failure was an empty trace.
    expect(await textOf('color-trace-info')).toMatch(/Read [1-9]/);

    await page.getByTestId('series-color-button').click();
    expect(await page.getByTestId('series-color').inputValue()).toBe('#1f4e79');
  });

  it('renames an axis from the spreadsheet, and the whole app follows', async () => {
    // David: "I cannot edit the axis in the spreadsheet. THAT I want to fix." The
    // name is the one thing on that row nobody measured, so a typo should not mean
    // re-walking the calibration - and because it belongs to the AXIS, renaming it
    // has to move the capture slots and the guidance with it, not just the cell.
    await resetWorkspace('spider');
    await calibrateSpider(['Strength', 'Weight', 'Cost'], ['100', '100', '100']);
    await clickAt(...spoke(0, 3, R / 2));

    // Click-to-edit: at rest the cell is text (a dash when unnamed), so it never
    // reads as a field demanding input.
    expect(await textOf('spider-axis-name-1')).toBe('Weight');
    await page.getByTestId('spider-axis-name-1').dblclick();
    await page.getByTestId('spider-axis-name-1').fill('Elongation at break (%)');
    await page.getByTestId('spider-axis-name-1').blur();
    await page.waitForTimeout(150);

    expect(await textOf('spider-axis-name-1')).toBe('Elongation at break (%)');
    // ⚑ And an axis left unnamed reads as a DASH, like a value nobody recorded -
    // the name is optional, and a permanent input box says the opposite.
    await page.getByTestId('spider-axis-name-2').dblclick();
    await page.getByTestId('spider-axis-name-2').fill('');
    await page.getByTestId('spider-axis-name-2').blur();
    await page.waitForTimeout(150);
    expect(await textOf('spider-axis-name-2')).toBe('-');
    // The capture cursor names the axis it is about to fill - from the tips bar's
    // own slotAimNote suffix (v2.0, 2026-07-30), which appends it even here: a point
    // is still selected (the "nudge" branch is active, which never mentions the
    // axis by name on its own), and slotAimNote covers exactly that gap.
    expect(await textOf('tips-bar')).toContain('Elongation at break (%)');
    // ...and once nothing is selected, the tips bar's OWN aim-instruction branch
    // says it directly (no suffix needed -- that's what slotAimNote's own
    // "don't repeat what's already said" check is for).
    await page.keyboard.press('Escape');
    await page.waitForTimeout(120);
    expect(await textOf('tips-bar')).toContain('Elongation at break (%)');
    // ...and the reading already captured on axis 1 did not move.
    expect(await textOf('spider-cell-0-0')).toMatch(/\d/);
  });

  it('says nothing matched instead of recording an empty profile', async () => {
    await resetWorkspace('spider');
    await calibrateSpider(['Strength', 'Weight', 'Cost'], ['100', '100', '100']);
    await selectAutoExtract('colour');
    await page.getByTestId('color-trace-color').fill('#010203');
    await page.getByTestId('color-trace-tolerance').fill('2');
    await page.getByTestId('color-trace-run').click();
    await page.waitForTimeout(250);

    expect(await textOf('color-trace-info')).toMatch(/No pixels matched/);
    // ⚑ And nothing was written: a profile of three empty slots would occupy a
    // column in the table for ever, and the user would have to work out that it
    // came from a trace that found nothing.
    for (const axisIndex of [0, 1, 2]) {
      expect(await textOf(`spider-cell-0-${axisIndex}`)).toBe('-');
    }
  });

  it('says how far through the profile you are, and what you left behind', async () => {
    // ⚑ WHAT THIS LINE IS FOR. It used to read "Next point fills: Axis 1 (new
    // profile)" -- a strict SUBSET of the tips bar two inches below, which already
    // said "Click where the shape crosses the Axis 1 axis … (starting a new profile)".
    // Two surfaces doing one job. v1.6 split it into its own sidebar line (tips bar =
    // instruction, sidebar = STATE); v2.0 (2026-07-30) folded it back into the tips
    // bar a second time -- David, re-finding the exact same "two surfaces, one job"
    // complaint on Pie: "Hint should be in the hint bar, not in other places." It now
    // lives in guidanceTip's own slotAimNote suffix, appended only where the tips
    // bar's own branch doesn't already name the slot (see that comment) -- which is
    // why the exact "(N of M filled)" count only shows up once a point is selected
    // (the "nudge" branch, below, never names the slot on its own); right after
    // calibration, with nothing selected yet, the aim branch already says "Strength"
    // by itself and the count isn't repeated.
    await resetWorkspace('spider');
    await calibrateSpider(['Strength', 'Weight', 'Cost'], ['100', '100', '100']);

    // Nothing recorded: no accusation, because nothing has been abandoned. (No count
    // here -- the aim branch already names the axis on its own, see above.)
    expect(await textOf('tips-bar')).toMatch(/Strength.*new profile/);

    // Part-way through the first profile it counts up, and STILL says nothing about
    // incompleteness -- the profile in hand is unfinished because you are in it. A
    // point is selected after each click, so the suffix fires and the count shows.
    await clickAt(...spoke(0, 3, R / 2));
    expect(await textOf('tips-bar')).toContain('Weight - profile 1 (1 of 3 filled)');
    await clickAt(...spoke(1, 3, R / 2));
    expect(await textOf('tips-bar')).toContain('Cost - profile 1 (2 of 3 filled)');

    // Finish it, and start a second.
    await clickAt(...spoke(2, 3, R / 2));
    expect(await textOf('tips-bar')).toContain('Strength - new profile (0 of 3 filled)');
    await clickAt(...spoke(0, 3, R / 4));
    expect(await textOf('tips-bar')).toContain('Weight - profile 2 (1 of 3 filled)');

    // ⚑ THE SIGNAL. Punch a hole in the FINISHED profile while the second is in hand.
    // A spider's slots are N×1D -- independently meaningful and independently EMPTY --
    // so a profile missing one axis looks exactly like a whole one on the figure, and
    // reads as a single dash in a table you would have to scan row by row. Now it is
    // said out loud, in the place you are already looking. Eraser mode's own branch
    // never mentions the slot at all, so the suffix always fires here.
    await page.getByTestId('mode-eraser').click();
    await clickAt(...spoke(1, 3, R / 2));
    await page.waitForTimeout(150);
    expect(await textOf('tips-bar')).toContain('1 profile incomplete');
  });

  it('erases ONE reading, and the freed slot can be re-aimed from the table', async () => {
    // ⚑ Both halves found by driving the app. The Eraser blanked a whole six-axis
    // series, because a spider inherited the Box Plot rule that a member stands for
    // its tuple - true of a box, false of six independent readings. And once there
    // are two gaps, the cursor only ever offers the first, so the second could not
    // be filled at all (David: "Can I make an empty slot active again?").
    await resetWorkspace('spider');
    await calibrateSpider(['Strength', 'Weight', 'Cost'], ['100', '100', '100']);
    for (let i = 0; i < 3; i++) await clickAt(...spoke(i, 3, R / 2));
    for (const axisIndex of [0, 1, 2]) expect(await textOf(`spider-cell-0-${axisIndex}`)).toMatch(/\d/);

    // Erase the middle reading only.
    await page.getByTestId('mode-eraser').click();
    await clickAt(...spoke(1, 3, R / 2));
    await page.waitForTimeout(150);

    expect(await textOf('spider-cell-0-0')).toMatch(/\d/); // untouched
    expect(await textOf('spider-cell-0-1')).toBe('-'); // the one erased
    expect(await textOf('spider-cell-0-2')).toMatch(/\d/); // untouched
    // ...and the freed slot is what the next click fills. Eraser mode's own tips-bar
    // branch never names a slot on its own, so slotAimNote's suffix always fires here.
    expect(await textOf('tips-bar')).toContain('Weight');

    // Now erase a SECOND reading, leaving two gaps, and aim at the later one.
    await clickAt(...spoke(0, 3, R / 2));
    await page.waitForTimeout(150);
    expect(await textOf('tips-bar')).toContain('Strength'); // the first gap
    await page.getByTestId('spider-cell-0-1').click();
    await page.waitForTimeout(150);
    expect(await textOf('tips-bar')).toContain('Weight'); // the one asked for

    // And a capture lands in the slot that was aimed at, not the first gap.
    await pickTool('place-point');
    await clickAt(...spoke(1, 3, R / 4));
    await page.waitForTimeout(150);
    expect(await textOf('spider-cell-0-1')).toMatch(/\d/);
    expect(await textOf('spider-cell-0-0')).toBe('-');
  });

  it('exports EVERY series, each reading against its own axis', async () => {
    // ⚑ The release audit's finding. Grouped types routed the CSV through the
    // tuple-table section, which is ACTIVE-SERIES-ONLY and reads values off the
    // NEAREST ray - so the screen showed three series and the file carried one,
    // read against whichever spoke each point sat closest to rather than the axis
    // it was captured on. The scope control was hidden for grouped types too, so
    // there was no way to ask for the rest.
    await resetWorkspace('spider');
    await calibrateSpider(['Strength', 'Weight', 'Cost'], ['100', '100', '100']);
    for (let i = 0; i < 3; i++) await clickAt(...spoke(i, 3, R / 2));
    await addSeries();
    await page.waitForTimeout(150);
    for (let i = 0; i < 3; i++) await clickAt(...spoke(i, 3, R / 4));

    // (The save-dialog helpers live inside the project describe block, so the two
    // lines they wrap are inlined here.)
    const csvPath = path.join(os.tmpdir(), `plottracer-spider-export-${process.pid}.csv`);
    await app.evaluate(({ dialog }, p) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: p });
    }, csvPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-csv').click();
    await expect
      .poll(() => (fs.existsSync(csvPath) ? fs.readFileSync(csvPath, 'utf8') : ''))
      .toContain('Strength');
    const csv = fs.readFileSync(csvPath, 'utf8');

    // Every reading is labelled with the axis it was CAPTURED on...
    expect(csv).toContain('Axis,Name,Value');
    for (const axis of ['Strength', 'Weight', 'Cost']) expect(csv).toContain(axis);
    // ...and this is the active series' own values (≈25), not the other one's.
    expect(csv).toMatch(/,(24|25)\./);
    fs.unlinkSync(csvPath);

    // ⚑ And the scope control is now OFFERED here, which was the other half of the
    // defect: the screen showed every series while the file carried one, with no
    // way to ask for the rest. Switching to All puts both in.
    await page.getByTestId('export-scope-all').click();
    await app.evaluate(({ dialog }, p) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: p });
    }, csvPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-csv').click();
    await expect
      .poll(() => (fs.existsSync(csvPath) ? fs.readFileSync(csvPath, 'utf8') : ''))
      .toContain('Series 2');
    const both = fs.readFileSync(csvPath, 'utf8');
    expect(both).toContain('Series 1');
    expect(both).toMatch(/(49|50)\./); // series 1's readings
    expect(both).toMatch(/(24|25)\./); // series 2's

    fs.unlinkSync(csvPath);
  });

  it('walks a five-axis figure end to end, card and canvas both tracking all five', async () => {
    // ⚑ The regression the whole session-owned step list exists to prevent. Four
    // sites in Workspace.tsx used to read `config.steps`, which for a spider holds
    // ONLY the centre - so the card would render a one-step calibration, the
    // progress line would say "1/1", and the canvas would draw a single handle
    // while the user placed six. A unit test cannot see any of that.
    await resetWorkspace('spider');
    await panClearOfCard();
    await calibrateSpider(['A', 'B', 'C', 'D', 'E'], ['10', '20', '30', '40', '50']);
    expect(await textOf('calibrated-status')).toBe('Calibrated ✓');

    // Every axis kept its own name and its own scale: each ray's known point is a
    // different value, so half way out reads half of THAT axis's range.
    expect(await textOf('tips-bar')).toContain('A');
    for (let i = 0; i < 5; i++) await clickAt(...spoke(i, 5, R / 2));
    const table = await textOf('points-table');
    for (const half of ['5', '10', '15', '20', '25']) expect(table).toContain(half);
    // Every axis is a row, named.
    for (let i = 0; i < 5; i++) {
      expect(await textOf(`spider-axis-name-${i}`)).toBe(['A', 'B', 'C', 'D', 'E'][i]);
    }
  });
});


/**
 * Pie / donut (v1.6) - driven against the four bundled figures' OWN ground truth.
 *
 * ⚑ THIS IS THE INSTRUMENT THE SPIDER TAUGHT US TO BUILD. Fifteen green e2e once
 * passed over a trace that read a run's MIDPOINT, because every one of them invented
 * its own geometry and then agreed with itself. Here the app is driven with the
 * anchors the generator wrote down, and checked against the values it rendered from,
 * so agreement means something.
 *
 * Calibration and capture are done ENGINE-SIDE and loaded as a project, mirroring the
 * spider truth test above and for the same reason recorded there: clicking a canvas
 * whose transform may be one frame stale shifts every click and surfaces seconds
 * later as a value that never appeared. The click path has its own coverage - both in
 * engine/__tests__/pieCapture.test.ts and in the calibration test below, which drives
 * the real UI.
 */
describe('pie charts (v1.6)', () => {
  beforeEach(async () => {
    await resetWorkspace('pie');
  });

  it('is offered in the graph-type dropdown and asks for an outline, a total and a sweep', async () => {
    // ⚑ Nothing clicks a centre - a donut has none to click, so the outline IS the
    // calibration and the centre is fitted through it.
    expect(await textOf('repeat-count')).toMatch(/3 outline points/);
    await page.getByTestId('calib-chip-outline1').waitFor({ state: 'visible' });
    await page.getByTestId('calib-chip-outline3').waitFor({ state: 'visible' });
    expect(await page.getByTestId('calib-chip-outline4').count()).toBe(0);

    // ⚑ The total and the sweep are NOT asserted here: they are global fields, and the
    // card shows them only once every outline point is placed - they belong to the
    // whole figure, so asking for them mid-walk would be asking about a shape that
    // does not exist yet. Their defaults and their effect are covered by the four
    // figure tests below and by engine/__tests__/pieCalibration.test.ts.

    // The outline grows, because some figures leave little clean rim to click.
    await page.getByTestId('add-repeat-step').click();
    expect(await textOf('repeat-count')).toMatch(/4 outline points/);
  });

  for (const { name, truth } of PIE_TRUTHS) {
    it(`reads ${name} back to the values it was drawn from`, async () => {
      const fixture = (() => {
        const session = new CalibrationSession(PIE_AXES_CONFIG);
        const outline = truth.calibration.anchors.outline;
        while (session.getRepeatCount() < outline.length) session.addRepeat();
        for (const p of outline) session.handleCalibrationClick(p.px, p.py);
        session.setGlobalFieldValue('total', String(truth.total));
        session.setGlobalFieldValue('sweep', String(truth.sweep));
        if (truth.tilted) session.setOption('isTilted', 'true');
        if (!session.runCalibration()) throw new Error(`${name}: fixture calibration failed`);

        // ⚑ CAPTURE AS A USER WOULD: one click per boundary. Ordinary slices SHARE
        // their edges, so the closing click of one opens the next -- clicking both
        // edges of every slice would measure each shared line twice and put two
        // pixels on it. An exploded slice shares nothing, so it is armed first, takes
        // its own apex, and its two edges are clicked as a pair.
        let chained = false; // does the next slice already have its opening edge?
        truth.calibration.slices.forEach((sl) => {
          if (sl.exploded) {
            session.setNextSectorExploded(true);
            session.addDataPoint(sl.apex.px, sl.apex.py);
            session.addDataPoint(sl.startEdge.px, sl.startEdge.py);
            session.addDataPoint(sl.endEdge.px, sl.endEdge.py);
            chained = false; // the gap after it breaks the chain on this side too
            return;
          }
          if (!chained) session.addDataPoint(sl.startEdge.px, sl.startEdge.py);
          session.addDataPoint(sl.endEdge.px, sl.endEdge.py);
          chained = true;
        });
        // Name each completed sector, in capture order.
        session
          .getDataset()
          .getAllTuples()
          .forEach((t, i) => {
            if (t.every((v) => v !== null) && truth.series[0]!.points[i]) {
              session.setTupleLabel(i, truth.series[0]!.points[i]!.category);
            }
          });

        const png = path.join(REPO_ROOT, `samples/${name}.png`);
        const result = serializeProject(
          session,
          `data:image/png;base64,${fs.readFileSync(png).toString('base64')}`,
          `${name}.png`
        );
        if ('error' in result) throw new Error(`${name}: fixture build failed: ${result.error}`);
        const filePath = path.join(os.tmpdir(), `plottracer-${name}-${process.pid}.json`);
        fs.writeFileSync(filePath, JSON.stringify(result), 'utf8');
        return filePath;
      })();

      try {
        await app.evaluate(({ dialog }, p) => {
          dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
        }, fixture);
        await page.getByTestId('open-project').click();
      } finally {
        await app.evaluate(({ dialog }, p) => {
          dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
        }, SAMPLE_IMAGE);
      }

      // The app opened it as a PIE, not as something that merely looked plausible.
      await expect.poll(async () => textOf('calibrated-status'), { timeout: 10000 }).toBe('Calibrated ✓');
      expect(await page.getByTestId('axes-type-trigger').textContent()).toContain('Pie');

      // ⚑ Every slice, read off the spreadsheet the user actually sees.
      const expected = truth.series[0]!.points;
      // ⚑ At least one row per slice, and possibly ONE more: the closing click of the
      // last sector opens the next, because nothing here infers "you must be finished"
      // -- a half pie genuinely is not. That trailing row shows a dash until it is
      // either completed or deleted.
      await expect
        .poll(() => page.getByTestId('points-table').locator('tbody tr').count(), { timeout: 10000 })
        .toBeGreaterThanOrEqual(expected.length);
      for (let i = 0; i < expected.length; i++) {
        // ⚑ The CATEGORY is a click-to-edit field (v2.0, 2026-07-30) -- dash-at-rest
        // text, an input only while focused, the same field a Box Plot's tuples have
        // carried since checkpoint 23 (now click-to-edit there too), which pie
        // inherits rather than reinventing. Reading it back is plain text, not
        // inputValue() -- nothing here needs to enter edit mode.
        expect(await textOf(`tuple-label-${i}`), `${name} row ${i} category`).toBe(expected[i]!.category);
        // ⚑ ...and the VALUE is one derived column, not the two boundary angles.
        // Before this existed the table showed "270" and "61.2" for a slice worth 42.
        const shown = Number((await textOf(`tuple-derived-${i}`)).replace(/[^0-9.eE+-]/g, ''));
        const want = expected[i]!.value;
        expect(Math.abs(shown - want) / Math.abs(want), `${name} row ${i}: shown ${shown}, want ${want}`).toBeLessThan(
          0.001
        );
      }
    }, 60000);
  }

  describe('closing the ring', () => {
    async function calibratePieByHand() {
      // ⚑ Middle right of the figure since v2.7: the calibration card, a row taller with the Data area chip, reached
      // over the second outline point at some window widths (the click landed on its Total row), and the Data
      // extraction card, open after Calibrate, covers the lower left
      await markDataArea(560, 360, 840, 640); // the data area first, as the card asks (v2.7, every graph type)
      for (const [x, y] of [[700, 380], [820, 500], [700, 620]] as const) await clickAt(x, y);
      await page.getByTestId('global-field-total').fill('100');
      await page.getByTestId('run-calibration').click();
      await expect.poll(async () => textOf('calibrated-status'), { timeout: 10000 }).toBe('Calibrated ✓');
      // ⚑ Calibrate picks no tool since v2.7 (David, 2026-11-01); the callers place points next, so the helper
      // does what that user does next.
      await pickTool('place-point');
    }

    it('offers the closing click ON THE FIGURE, and only once it is possible', async () => {
      // ⚑ The keystone test, not a nicety. Recognising a click on the first boundary
      // is worth nothing if only its author knows it can be done -- that is precisely
      // the "shortcut-only path" the rule names as a failure. So the offer has to be
      // visible on screen, and has to be ABSENT while it would be wrong.
      await calibratePieByHand();
      const marker = () => page.getByTestId('marker-labels');

      await clickAt(760, 400); // first boundary
      await clickAt(840, 520);
      expect(await marker().textContent()).not.toContain('close the ring');

      // Two sectors recorded and a third open: now it is real.
      await clickAt(760, 640);
      await expect
        .poll(async () => marker().textContent(), { timeout: 5000 })
        .toContain('click to close the ring');
    });

    it('completes the last sector without opening another', async () => {
      await calibratePieByHand();
      for (const [x, y] of [[760, 400], [840, 520], [760, 640], [680, 520]] as const) await clickAt(x, y);
      const rows = () => page.getByTestId('points-table').locator('tbody tr').count();
      // Four boundaries: three complete sectors plus the one chaining pre-opened.
      await expect.poll(rows, { timeout: 5000 }).toBe(4);

      // Click the first boundary again -- the far edge of the last sector.
      await clickAt(760, 400);
      // ⚑ Still four. The ring is closed, so there is no next sector to open, and the
      // capture does not end on a permanently half-filled row.
      await expect.poll(rows, { timeout: 5000 }).toBe(4);
      for (let i = 0; i < 4; i++) {
        expect(await textOf(`tuple-derived-${i}`), `sector ${i}`).not.toBe('-');
      }
      // ...and the four now account for the whole figure.
      const total = await Promise.all(
        [0, 1, 2, 3].map(async (i) => Number((await textOf(`tuple-derived-${i}`)).replace(/[^0-9.eE+-]/g, '')))
      );
      expect(total.reduce((a, b) => a + b, 0)).toBeCloseTo(100, 1);
    });
  });

  /**
   * The "Exploded slice" control, driven as a user drives it.
   *
   * ⚑ WHY THIS EXISTS. The control shipped as an 11px chip in the right-hand sidebar
   * and failed the keystone test in the most direct way there is: the person who asked
   * for it went looking and could not find it. The four figure tests above prove an
   * exploded slice READS correctly -- they call the session directly and would go on
   * passing with no button on screen at all. This is the test that says a user can
   * reach it, and that it tells the truth in every state it is shown in.
   */
  describe('the exploded-slice control', () => {
    /** Calibrate a pie by clicking three points on the canvas -- any three that are
     * not collinear describe a circle, which is all this needs. */
    async function calibratePieByHand() {
      // ⚑ Middle right of the figure since v2.7: the calibration card, a row taller with the Data area chip, reached
      // over the second outline point at some window widths (the click landed on its Total row), and the Data
      // extraction card, open after Calibrate, covers the lower left
      await markDataArea(560, 360, 840, 640); // the data area first, as the card asks (v2.7, every graph type)
      for (const [x, y] of [[700, 380], [820, 500], [700, 620]] as const) await clickAt(x, y);
      await page.getByTestId('global-field-total').fill('100');
      await page.getByTestId('run-calibration').click();
      await expect.poll(async () => textOf('calibrated-status'), { timeout: 10000 }).toBe('Calibrated ✓');
      // ⚑ Calibrate picks no tool since v2.7 (David, 2026-11-01); the callers place points next, so the helper
      // does what that user does next.
      await pickTool('place-point');
    }

    it('is not offered before there is a pie to have slices of', async () => {
      // ⚑ An affordance that does nothing is worse than none: it invites the click
      // that teaches the user the app is unpredictable. Before calibration there is
      // no sector to call exploded.
      expect(await page.getByTestId('pie-exploded-slice').count()).toBe(0);
    });

    it('is on the FIGURE, in reach of the boundary being clicked', async () => {
      await calibratePieByHand();
      const button = page.getByTestId('pie-exploded-slice');
      await button.waitFor({ state: 'visible' });
      // ⚑ Asserted by GEOMETRY, not by existence. The chip it replaced was present and
      // visible too -- and unfindable. It has to be over the figure and in its
      // lower-right, where the eye already is while clicking boundaries round the rim.
      const btn = (await button.boundingBox())!;
      const canvas = (await page.locator('canvas').first().boundingBox())!;
      expect(btn.x).toBeGreaterThan(canvas.x + canvas.width / 2);
      expect(btn.y).toBeGreaterThan(canvas.y + canvas.height / 2);
      expect(btn.x + btn.width).toBeLessThanOrEqual(canvas.x + canvas.width + 1);
      // And big enough to read as a control rather than as a label.
      expect(btn.height).toBeGreaterThan(28);
      expect(await button.textContent()).toMatch(/Exploded slice/i);
    });

    it('folds out instructions that follow the three clicks', async () => {
      await calibratePieByHand();
      // Nothing is explained until it is asked for -- the guidance is not permanent
      // furniture over the figure.
      expect(await page.getByTestId('exploded-slice-guide').count()).toBe(0);

      await page.getByTestId('pie-exploded-slice').click();
      const guide = page.getByTestId('exploded-slice-guide');
      await guide.waitFor({ state: 'visible' });
      // ⚑ It opens UP AND TO THE LEFT of a bottom-right button, so it stays on screen.
      const g = (await guide.boundingBox())!;
      const btn = (await page.getByTestId('pie-exploded-slice').boundingBox())!;
      const canvas = (await page.locator('canvas').first().boundingBox())!;
      expect(g.y + g.height).toBeLessThanOrEqual(btn.y + 1);
      expect(g.x).toBeGreaterThanOrEqual(canvas.x - 1);

      // The tip is what is being asked for FIRST, and the panel says so.
      expect(await page.getByTestId('exploded-step-1').getAttribute('data-state')).toBe('now');
      expect(await page.getByTestId('exploded-step-2').getAttribute('data-state')).toBe('todo');

      // Place the tip: step 1 is done and the ask moves on, WITHOUT the panel closing.
      // ⚑ This is the state the old chip could not express -- it read from
      // `isAwaitingExplodedApex()`, which goes false the instant the tip lands, so the
      // screen said "nothing armed" through both edge clicks.
      await clickAt(760, 500);
      await expect
        .poll(async () => page.getByTestId('exploded-step-1').getAttribute('data-state'), { timeout: 5000 })
        .toBe('done');
      expect(await page.getByTestId('exploded-step-2').getAttribute('data-state')).toBe('now');
    });

    it('cancels mid-capture, and puts the discarded edge back on undo', async () => {
      await calibratePieByHand();
      await page.getByTestId('pie-exploded-slice').click();
      await clickAt(760, 500); // the tip
      await clickAt(800, 440); // one edge of two
      await expect
        .poll(() => page.getByTestId('points-table').locator('tbody tr').count(), { timeout: 5000 })
        .toBe(1);

      // ⚑ The button offers "cancel" through all three clicks, so it must WORK through
      // all three. Past the tip the arming flag is already down, and a cancel that
      // silently did nothing there would be worse than no cancel at all.
      await page.getByTestId('pie-exploded-slice').click();
      await expect
        .poll(() => page.getByTestId('points-table').locator('tbody tr').count(), { timeout: 5000 })
        .toBe(0);
      await expect.poll(() => page.getByTestId('exploded-slice-guide').count(), { timeout: 5000 }).toBe(0);

      // It discards real clicks, so it goes through history like every other removal.
      await page.keyboard.press('Control+z');
      await expect
        .poll(() => page.getByTestId('points-table').locator('tbody tr').count(), { timeout: 5000 })
        .toBe(1);
    });
  });
});

/**
 * The F1 "How to use PlotTracer" card (v2.0).
 *
 * ⚑⚑ WHY THIS EXISTS SEPARATELY FROM helpOverlayKeys.test.ts. That file asserts
 * the card's key table against Workspace.tsx's own source - it proves the two
 * agree, and nothing more. It cannot tell whether pressing F1 opens anything,
 * whether the button is wired, or whether the card can be dismissed. Source
 * agreeing with source is the failure mode this project keeps getting caught
 * by, so the key actually gets pressed here.
 */
describe('Workspace: the F1 help card', () => {
  /** Present-and-visible, in this suite's own idiom (vitest expect, not
   *  Playwright's - the locator matchers are not available here). */
  const cardCount = () => page.getByTestId('help-overlay').count();

  it('opens on F1 and closes on Escape', async () => {
    await resetWorkspace('xy');
    expect(await cardCount()).toBe(0);

    await page.keyboard.press('F1');
    await expect.poll(cardCount, { timeout: 5000 }).toBe(1);
    expect(await page.getByTestId('help-overlay').isVisible()).toBe(true);

    await page.keyboard.press('Escape');
    await expect.poll(cardCount, { timeout: 5000 }).toBe(0);
  });

  it('opens from the Help card too - the route a first-time user can SEE', async () => {
    // ⚑ The button is the load-bearing half. A key nobody has been told about
    // is a capability that does not exist for a first-time user; F1 is the
    // shortcut for the second time onwards.
    await resetWorkspace('xy');
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('open-help-overlay').click();
    await expect.poll(cardCount, { timeout: 5000 }).toBe(1);

    await page.getByTestId('help-overlay-close').click();
    await expect.poll(cardCount, { timeout: 5000 }).toBe(0);
  });

  it('closes on a backdrop click but NOT on a click inside the card', async () => {
    await resetWorkspace('xy');
    await page.keyboard.press('F1');
    await expect.poll(cardCount, { timeout: 5000 }).toBe(1);

    // Inside first: a card that dismissed on its own content would be unusable.
    await page.getByTestId('help-overlay').click({ position: { x: 20, y: 20 } });
    expect(await cardCount()).toBe(1);

    // The backdrop is the full-screen parent; click its far corner.
    await page.getByTestId('help-overlay-backdrop').click({ position: { x: 4, y: 4 } });
    await expect.poll(cardCount, { timeout: 5000 }).toBe(0);
  });

  it('shows the workflow, the tools and their rail icons', async () => {
    await resetWorkspace('xy');
    await page.keyboard.press('F1');
    await expect.poll(cardCount, { timeout: 5000 }).toBe(1);
    const card = page.getByTestId('help-overlay');

    const text = (await card.textContent()) ?? '';
    expect(text).toContain('The workflow');
    // v2.7: Place point, Auto-extract and Cut are one tool, Data extraction (David, 2026-10-31)
    expect(text).toContain('Data extraction');
    expect(text).not.toContain('Auto-extract');
    expect(text).toContain('Geometry');
    // ⚑ The icons are the POINT of the tools list, not decoration: the rail is
    // icons with NO labels, so a text-only card names something the user still
    // cannot find. Nine numbered tools (3 waits for Legend), nine glyphs.
    expect(await card.locator('svg').count()).toBeGreaterThanOrEqual(9);
  });

  it('offers the manual without navigating the app away', async () => {
    // ⚑ electron-main.cjs's window-open handler routes http(s) to the system
    // browser and DENIES the window. Had that regressed to an in-app
    // navigation, the whole renderer would be replaced by GitHub -- so the
    // assertion is that the app is still here afterwards.
    await resetWorkspace('xy');
    await page.keyboard.press('F1');
    await expect.poll(cardCount, { timeout: 5000 }).toBe(1);
    await page.getByTestId('help-overlay-manual').click();
    expect(await cardCount()).toBe(1);
    expect(await page.getByTestId('mode-pan').count()).toBe(1);
  });
});

/**
 * HEATMAPS (v2.2) - the whole feature, driven through the real app.
 *
 * ⚑ THE ONE INSTRUMENT THE UNIT TESTS CANNOT BE. Everything under `engine/` is
 * measured against this same figure already; what is unproven until here is that
 * a person can actually get to it - that the type is in the picker, that eight
 * clicks land where the calibration expects them, that the buttons are reachable
 * and that the numbers arrive on screen. Six of this project's defects were found
 * by David USING the app and none of them by a green unit test.
 *
 * ⚑ The figure ships its own truth, so this checks the app's answer against the
 * VALUES THE FIGURE WAS DRAWN FROM - not against the app's own arithmetic.
 */
describe('heatmap capture (v2.2)', () => {
  interface HeatmapTruth {
    key: { from: { x: number; y: number }; to: { x: number; y: number }; ticks: Array<{ x: number; y: number; value: number }> };
    frame: Record<'x1' | 'x2' | 'y1' | 'y2', { x: number; y: number; value: number }>;
    grid: { x: number[]; y: number[] };
    cells: Array<{ x: number; y: number; value: number; x_min: number; x_max: number; y_min: number; y_max: number }>;
  }
  const truth = (
    JSON.parse(fs.readFileSync(HEATMAP_TRUTH, 'utf8')) as { figures: Array<{ file: string } & HeatmapTruth> }
  ).figures.find((f) => f.file === 'heatmap-viridis.png')!;

  /** Image pixel -> canvas-local, through the view the app reports. The fit is
   * asynchronous and window-size dependent, so it is READ rather than assumed. */
  async function imageToLocal(x: number, y: number): Promise<{ lx: number; ly: number }> {
    const text = (await page.getByTestId('view-state').textContent()) ?? '';
    const m = /scale: ([\d.]+), offset: \(([-\d.]+), ([-\d.]+)\)/.exec(text);
    if (!m) throw new Error(`could not read the view state: ${text}`);
    const scale = Number(m[1]);
    return { lx: Number(m[2]) + x * scale, ly: Number(m[3]) + y * scale };
  }

  async function clickImagePixel(x: number, y: number) {
    const { lx, ly } = await imageToLocal(x, y);
    await clickAt(lx, ly);
  }

  /**
   * The corner the card is asking for, in the card's own words.
   *
   * ⚑⚑ GATE 4 - A WALK MAY ONLY CLICK WHAT A PROMPT ON SCREEN NAMES. Every
   * calibration walk in this file clicked coordinates the author already knew
   * and never read the step text at all, which is exactly how v2.2's
   * shared-corner defect survived: the prompt was present, non-blank and
   * distinct from its siblings - the generic checks in `axesConfigTable` all
   * pass - it simply named a corner no test ever looked at. Reading it here
   * binds the words on screen to the pixel about to be clicked, so a prompt
   * that sends the user somewhere else fails AT the step rather than eight
   * steps later as a parallel-axes refusal.
   *
   * ⚑ THE TIPS BAR IS WHERE THE USER READS IT (checkpoint 57 moved it there),
   * so that is what this asserts - not the config's string, which a unit test
   * can check without proving anything reached the screen. `calib-prompt`
   * sounds like the right target and is NOT: it labels the "Reuse a placed
   * pixel" widget, and is now named `calib-reuse-pixel` so the next person
   * does not lose the same half-hour.
   *
   * ⚑ THE MATCH IS CASE-SENSITIVE ON PURPOSE. The step's LABEL says "First
   * column × first row" in title case while the PROMPT shouts "the outer EDGE
   * of the FIRST column"; matching upper case pins the sentence the user is
   * told to act on rather than the heading above it.
   */
  async function expectPromptNames(column: 'FIRST' | 'LAST', row: 'FIRST' | 'LAST') {
    const prompt = (await page.getByTestId('tips-bar').textContent()) ?? '';
    expect(prompt, `prompt should name the ${column} column`).toContain(`${column} column`);
    expect(prompt, `prompt should name the ${row} row`).toContain(`${row} row`);
  }

  /**
   * ⚑ AND THE WORDS ARE BOUND TO THE GEOMETRY, not merely to each other. The
   * assertions above would sit happily on a prompt that named the corners
   * consistently and WRONGLY, so the figure's own truth is asked which pixel
   * each name belongs to: the LAST column is to the right of the FIRST, and the
   * LAST row is higher up the page than the FIRST - screen y grows downward.
   */
  function expectCornersAgreeWithTheirNames() {
    expect(truth.frame.x2.x).toBeGreaterThan(truth.frame.x1.x);
    expect(truth.frame.y2.y).toBeLessThan(truth.frame.x1.y);
  }

  /**
   * How far a boundary's grab handle stands off its axis, on screen.
   *
   * ⚑ It sits at the OUTER END of its tick mark (`TICK_LENGTH` in
   * `categoryTickOverlay.ts`), which is what keeps it visibly BOUND to the axis
   * - the mark joins them - and what stops an x boundary and a y boundary at the
   * plot's corner landing on the same pixel. Almost exactly where the retired
   * `dividerHandles` put its floating dot, but attached to something now.
   */
  const HANDLE_STANDOFF = 14;

  /** The eight clicks of a heatmap calibration, at the figure's own pixels. */
  /** The Cells panel opens as a MATRIX (David: a matrix presented as a table
   * "is just a mess"), so a test that counts one-row-per-cell has to say so. */
  async function showHeatmapTable() {
    await page.getByTestId('heatmap-view-table').click();
    await page.waitForTimeout(150);
  }

  /** Open the grid fold-down on the calibration card - the inputs live there
   * now, beside the calibration that defines them. */
  /**
   * Make the grid section visible.
   *
   * ⚑⚑ THE CARD HAS ONE FOLD NOW (v2.3, E2). The grid used to be a fold-out
   * INSIDE the calibration card, so this clicked its own triangle; the whole
   * two-stage card now folds as one, so the way to see stage 2 is to unfold the
   * card. A user opening two things to see what one card recorded is exactly how
   * the bulk name boxes ended up hidden behind a fold nobody opened.
   */
  async function openHeatmapGrid() {
    if ((await page.getByTestId('heatmap-detect').count()) === 0) {
      await page.getByTestId('calib-fold').click();
      await page.waitForTimeout(200);
    }
  }

  /** The same walk with Y declared CATEGORICAL: the row edge takes no value and
   * the far edge carries the COUNT, so no coordinate is ever typed for it. */
  async function calibrateHeatmapCategorical() {
    await page.getByTestId('calib-choice-yIsCategory-true').check();
    await page.waitForTimeout(150);
    expectCornersAgreeWithTheirNames();
    await markDataAreaImage(truth.frame.x1.x, truth.frame.y2.y, truth.frame.x2.x, truth.frame.x1.y); // the card asks for the data area first (v2.7)
    for (const step of ['x1', 'x2'] as const) {
      await expectPromptNames(step === 'x1' ? 'FIRST' : 'LAST', 'FIRST');
      const p = truth.frame[step];
      await clickImagePixel(p.x, p.y);
      await confirmValues(
        step === 'x2' ? [String(p.value), String(truth.grid.x.length - 1)] : [String(p.value)]
      );
    }
    await expectPromptNames('FIRST', 'LAST');
    // ⚑ B12 - NO Y1 CLICK. The lower-left corner is shared, and on a NAMED axis
    // it takes no typed value either, so the walk places it and moves straight
    // on. Three clicks describe the frame; this is the second and third.
    await clickImagePixel(truth.frame.y2.x, truth.frame.y2.y);
    await confirmValue('4'); // four rows on this figure - a named axis types only the count
    await clickImagePixel(truth.key.from.x, truth.key.from.y);
    await clickImagePixel(truth.key.to.x, truth.key.to.y);
    for (const tick of truth.key.ticks) {
      await clickImagePixel(tick.x, tick.y);
      await confirmValue(String(tick.value));
    }
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(250);
    await openHeatmapGrid();
  }

  /**
   * Both axes NAMED - gene x sample, the commonest published heatmap there is,
   * and the only shape on which both a column and a row can carry a name.
   *
   * ⚑ A named axis types a COUNT and no coordinate, on both ends of both axes,
   * so the walk is three clicks and two numbers.
   */
  async function calibrateHeatmapBothCategorical() {
    await page.getByTestId('calib-choice-xIsCategory-true').check();
    await page.getByTestId('calib-choice-yIsCategory-true').check();
    await page.waitForTimeout(150);
    await markDataAreaImage(truth.frame.x1.x, truth.frame.y2.y, truth.frame.x2.x, truth.frame.x1.y); // the card asks for the data area first (v2.7)
    await clickImagePixel(truth.frame.x1.x, truth.frame.x1.y);
    await clickImagePixel(truth.frame.x2.x, truth.frame.x2.y);
    await confirmValue(String(truth.grid.x.length - 1));
    await clickImagePixel(truth.frame.y2.x, truth.frame.y2.y);
    await confirmValue('4');
    await clickImagePixel(truth.key.from.x, truth.key.from.y);
    await clickImagePixel(truth.key.to.x, truth.key.to.y);
    for (const tick of truth.key.ticks) {
      await clickImagePixel(tick.x, tick.y);
      await confirmValue(String(tick.value));
    }
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(250);
    await openHeatmapGrid();
  }

  /** The walk, declaring the given band counts rather than the figure's own. */
  async function calibrateHeatmapDeclaring(columns: string, rows: string) {
    const bands: Record<string, string> = { x2: columns, y2: rows };
    await markDataAreaImage(truth.frame.x1.x, truth.frame.y2.y, truth.frame.x2.x, truth.frame.x1.y); // the card asks for the data area first (v2.7)
    for (const step of ['x1', 'x2'] as const) {
      const p = truth.frame[step];
      await clickImagePixel(p.x, p.y);
      await confirmValues(step === 'x2' ? [String(p.value), bands[step]!] : [String(p.value)]);
    }
    // ⚑ B12 - the shared corner arrives placed, with its value prefilled.
    await confirmValue(String(truth.frame.y1.value));
    await clickImagePixel(truth.frame.y2.x, truth.frame.y2.y);
    await confirmValues([String(truth.frame.y2.value), bands['y2']!]);
    await clickImagePixel(truth.key.from.x, truth.key.from.y);
    await clickImagePixel(truth.key.to.x, truth.key.to.y);
    for (const tick of truth.key.ticks) {
      await clickImagePixel(tick.x, tick.y);
      await confirmValue(String(tick.value));
    }
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(200);
    await openHeatmapGrid();
  }

  async function calibrateHeatmap() {
    // ⚑ Each axis's SECOND click now declares how many bands the figure has, on
    // a measured axis exactly as on a named one - a heatmap is a matrix either
    // way. The bundled figure is 5 columns × 4 rows, read off its own truth.
    const bands = { x2: String(truth.grid.x.length - 1), y2: String(truth.grid.y.length - 1) };
    // ⚑⚑ B12 - THREE CLICKS, not four. The figure's own truth says x1 and y1 are
    // the SAME pixel (70.4, 281.32), which is what three-point calibration
    // relies on and what every rectangular heatmap has: the two axes span one
    // rectangle, so three of its corners carry the whole transform.
    expectCornersAgreeWithTheirNames();
    await markDataAreaImage(truth.frame.x1.x, truth.frame.y2.y, truth.frame.x2.x, truth.frame.x1.y); // the card asks for the data area first (v2.7)
    for (const step of ['x1', 'x2'] as const) {
      await expectPromptNames(step === 'x1' ? 'FIRST' : 'LAST', 'FIRST');
      const p = truth.frame[step];
      await clickImagePixel(p.x, p.y);
      await confirmValues(step === 'x2' ? [String(p.value), bands[step]] : [String(p.value)]);
    }
    // ⚑⚑ NOT ASSERTED AT THE SHARED CORNER, AND THAT IS A FINDING, NOT AN
    // OMISSION. y1 arrives PRE-PLACED, so `hasPendingPixel` is true the moment
    // the step opens - and `guidanceTip` drops the prompt entirely in that
    // state, showing only "Enter the <label> value, then press Confirm". So the
    // sentence written for the walk's most confusing step ("The same corner
    // again - enter the Y value where …") never reaches the screen at all.
    // Gate 4 governs CLICKS and this step has none, so the walk asserts the
    // three clicks below; the dead prompt is logged for v2.3 rather than
    // papered over with an assertion of what is merely there.
    await confirmValue(String(truth.frame.y1.value));
    await expectPromptNames('FIRST', 'LAST');
    await clickImagePixel(truth.frame.y2.x, truth.frame.y2.y);
    await confirmValues([String(truth.frame.y2.value), bands['y2']]);
    await clickImagePixel(truth.key.from.x, truth.key.from.y);
    await clickImagePixel(truth.key.to.x, truth.key.to.y);
    for (const tick of truth.key.ticks) {
      await clickImagePixel(tick.x, tick.y);
      await confirmValue(String(tick.value));
    }
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(200);
    await openHeatmapGrid();
  }

  // ⚑ The walk notes, "The Categories stage laid out in rows": the heatmap's stage mirrors the Categories stage.
  it('the heatmap Grid stage in rows: the size and Read cells on the Calibration heading, then Grid, Boundaries and Names', async () => {
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await page.getByTestId('heatmap-detect').click();
    await page.waitForTimeout(250);
    // ⚑ The size and Read cells on the Calibration heading, beside Calibrated ✓ (2026-11-07, both cards).
    const middle = (b: { y: number; height: number } | null) => b!.y + b!.height / 2;
    const status = await page.getByTestId('calibrated-status').boundingBox();
    const ending = await page.getByTestId('heatmap-read').boundingBox();
    const reset = await page.getByTestId('reset-calibration').boundingBox();
    expect(Math.abs(middle(ending) - middle(status))).toBeLessThanOrEqual(4);
    expect(ending!.x).toBeLessThan(reset!.x);
    expect(await textOf('heatmap-grid-summary')).toBe('5 × 4 cells');
    expect(await textOf('heatmap-grid-row')).toMatch(/^Grid\s*Detect grid\s*Overlay even grid$/);
    expect(await textOf('heatmap-boundaries-row')).toMatch(/^Boundaries\s*\+ Column boundary\s*\+ Row boundary$/);
    expect(await textOf('heatmap-names-row')).toMatch(/^Names\s*Read column names\s*Read row names$/);
  });

  // ⚑⚑ The walk notes, "The calibration card in one layout, three states": the heatmap's card mirrors the bar card's
  // (David, 2026-11-07: "Both").
  it('⚑⚑ the heatmap card in three states: Calibrate opens the Grid step, Read cells folds it to one line', async () => {
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    expect(await page.getByTestId('calib-fold').getAttribute('title')).toBe('Fold calibration');
    expect(await textOf('calibrated-status')).toBe('Calibrated ✓');
    expect(await textOf('heatmap-grid-summary')).toBe('5 × 4 cells');
    expect(await textOf('heatmap-read')).toBe('Read cells');
    expect(await page.getByTestId('heatmap-grid-row').count()).toBe(1);
    for (const gone of ['calib-chip-x1', 'axes-options', 'next-stage-line', 'heatmap-declared-grid']) {
      expect(await page.getByTestId(gone).count(), gone).toBe(0);
    }
    await page.getByTestId('calib-fold').click();
    await page.waitForTimeout(150);
    expect(await page.getByTestId('heatmap-grid-row').count()).toBe(0);
    expect(await page.getByTestId('heatmap-read').isVisible()).toBe(true);
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(400);
    expect(await textOf('second-stage-status')).toBe('20 cells read ✓');
    expect(await page.getByTestId('heatmap-grid-summary').count()).toBe(0);
    expect(await page.getByTestId('heatmap-read').count()).toBe(0);
    expect(await page.getByTestId('mode-calibrate').getAttribute('aria-pressed')).toBe('false');
  });

  /** Local copies: the export helpers live inside another describe's scope. */
  function heatmapTempFile(extension: string): string {
    return path.join(os.tmpdir(), `plottracer-hm-${Date.now()}-${Math.random().toString(36).slice(2)}.${extension}`);
  }
  async function stubHeatmapSaveDialog(targetPath: string) {
    await app.evaluate(({ dialog }, p) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: p });
    }, targetPath);
  }

  beforeEach(async () => {
    await app.evaluate(({ dialog }, samplePath) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [samplePath] });
    }, HEATMAP_IMAGE);
    // ⚑⚑ A BIGGER WINDOW, because that is what a user does. A heatmap has the
    // tallest calibration card in the app - eight steps plus the grid fold-down
    // plus the per-axis options - and at the harness's default size it floats
    // over the pixels the walk asks you to click. David, when I mistook that for
    // a regression: *"We make the window bigger to see the full figure! Up to
    // the user! Not a regression! We have ALSO talked about this before!"* A
    // fixed display size is authoritative about CONTENT and only suggestive
    // about LAYOUT, so the harness resizes rather than the product changing.
    await app.evaluate(({ BrowserWindow }) => {
      BrowserWindow.getAllWindows()[0]?.setSize(1800, 1200);
    });
    await page.waitForTimeout(300);
  });

  afterEach(async () => {
    await app.evaluate(({ dialog }, samplePath) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [samplePath] });
    }, SAMPLE_IMAGE);
  });

  it('is offered in the graph-type picker, and starts its own eight-step walk', async () => {
    // ⚑ This used to assert the sidebar Heatmap CARD was visible. The card is
    // now a fold-down on the calibration card and appears only once the axes
    // are calibrated - because the calibration card floats over the figure, and
    // an open fold-down covered the very pixels the walk asks you to click. So
    // the assertion moves to what picking the type actually does: it starts the
    // heatmap's own walk, whose first step is the colour key's business rather
    // than an XY chart's four points.
    await resetWorkspace('heatmap');
    // The grid stage is named from the start, last and grey, with what it needs - the feature is
    // discoverable before it exists, without growing the card over the figure (2026-11-07).
    expect(await textOf('next-stage-line')).toBe('Grid: next, after Calibrate. It needs a rectangular grid of cells.');
    expect(await page.getByTestId('heatmap-detect').count()).toBe(0);
    // Eight steps, not four, and the extra ones are the colour key's - which is
    // what makes this the heatmap's walk rather than an XY chart's.
    const walk = await textOf('calibration-bar');
    expect(walk).toMatch(/0\/8/);
    // ⚑ The key is two OPPOSITE CORNERS of the bar now, not two points along a
    // centreline nothing is drawn on - a corner is printed and can be aimed at.
    expect(walk).toMatch(/Key corner/);
    expect(walk).toMatch(/Opposite corner/);
    expect(walk).toMatch(/Key value 1/);
  });

  it('⚑⚑ DETECT re-reads, so the table never describes a grid that is gone', async () => {
    // David, on the built package: a card reporting "Grid - 5 × 4 cells" beside a
    // matrix of 12. The grid had changed AFTER the read, and the table went on
    // describing the grid it was read from.
    //
    // ⚑ THE RULE ALREADY EXISTED, on the path that gets it right.
    // `applyHeatmapGridEdit` - every boundary edit - clears the report and
    // re-reads, and says why: *"A report of a measurement that no longer
    // describes the grid is not stale wording, it is a wrong statement."*
    // Detect called the RAW `applyHeatmapGrid` and skipped it. One rule, two
    // callers, one of them not using it - the shape this whole release keeps
    // finding.
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await page.getByTestId('heatmap-detect').click();
    await page.waitForTimeout(250);
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(400);
    expect(await textOf('heatmap-cells-summary')).toMatch(/20 cells read/);

    // Change the grid: a boundary edit re-reads, so the table follows it.
    await page.getByTestId('heatmap-matrix-cell-2-1').click();
    await expect.poll(() => textOf('heatmap-selected-cell')).toBe('2,1');
    await openHeatmapGrid();
    await page.getByTestId('heatmap-add-column').click();
    await page.waitForTimeout(400);
    // ⚑ The GRID's own count is on the summary; the line beneath it now states
    // the DECLARATION, because a grid the user has added to did not come from
    // the calibration and must stop saying it did (E6).
    expect(await textOf('heatmap-grid-summary')).toMatch(/6 × 4 cells/);
    expect(await textOf('heatmap-declared-grid')).toBe('Calibration declares 5 columns × 4 rows');
    expect(await textOf('heatmap-cells-summary')).toMatch(/24 cells read/);
    // "2,1" may be another patch of the figure now, so nothing is picked: a value typed next would have gone there
    expect(await textOf('heatmap-selected-cell')).toBe('');

    // …and DETECT is a grid change too. Before this fix the table stayed at 24
    // while the card said 5 × 4 - a measurement of a grid that no longer existed.
    await page.getByTestId('heatmap-detect').click();
    await page.waitForTimeout(500);
    expect(await textOf('heatmap-grid-summary')).toMatch(/5 × 4 cells/);
    expect(await textOf('heatmap-cells-summary')).toMatch(/20 cells read/);
  });

  it("⚑⚑ the series entry does not count POINTS on a type whose record is CELLS", async () => {
    // `Series 1 (0)` sat directly above `20 cells read, all clean.` - two lines
    // counting different things, one of them zero, with nothing saying they were
    // different questions. Nothing was wrong with the data; a first-time reader
    // had to work that out.
    // ⚑ The count is DROPPED, not replaced by the cell count: a heatmap's cells
    // do not belong to a series, and filing them under one would be the
    // clearer-looking lie. The line beneath already counts what there is.
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await page.getByTestId('heatmap-detect').click();
    await page.waitForTimeout(250);
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(400);
    expect(await textOf('heatmap-cells-summary')).toMatch(/20 cells read/);
    expect(await textOf('series-option-0')).toBe('Series 1');
  });

  it('a heatmap export is rounded as it says: positions by the axes, values and key by the colour key (role-play 2026-10-12)', async () => {
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await page.getByTestId('heatmap-detect').click();
    await page.waitForTimeout(250);
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(400);
    expect(await textOf('heatmap-cells-summary')).toMatch(/cells read/);
    const csvPath = path.join(os.tmpdir(), `plottracer-e2e-heat-${Date.now()}.csv`);
    await app.evaluate(({ dialog }, p) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: p });
    }, csvPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-csv').click();
    await expect.poll(() => (fs.existsSync(csvPath) ? fs.readFileSync(csvPath, 'utf8') : '')).toContain('Colour key');
    const csv = fs.readFileSync(csvPath, 'utf8');
    // 162.09912536443147 was what the file said; nothing measured off 900 px
    // has eight decimals
    const long = csv.match(/\d+\.\d{5,}/g) ?? [];
    expect(long, long.slice(0, 3).join(' ')).toEqual([]);
    fs.unlinkSync(csvPath);
  });

  it('⚑ while every type whose record IS points still counts them', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('place-point');
    await clickAt(200, 200);
    await clickAt(300, 150);
    expect(await textOf('series-option-0')).toBe('Series 1 (2)');
  });

  it('⚚⚚ a saved heatmap REOPENS with its grid and its cells (audit F7)', async () => {
    // ⚠️⚠️ THE WHOLE RECORD WAS DISCARDED ON REOPEN. `loadCalibratedFigure`
    // takes a `heatmapLayer` and hands it to `loadCalibrated`; the MULTI-figure
    // open passed it and the SINGLE-figure open - the default path - did not, so
    // `heatmapLayer ?? null` set it to null. The grid, the axis labels and every
    // cell a person had read by eye were dropped, while the file on disk still
    // held all of them.
    //
    // ⚚ `calibrationSession.ts` says above that door: *"it rides the same door
    // so SAVE, LOAD and UNDO are one mechanism."* Undo and multi-figure did.
    //
    // ⚚⚚ AND NO TEST COULD SEE IT. The engine test hands `opened.heatmapLayer`
    // to `loadCalibrated` itself - it makes the very call the UI omits - and this
    // suite had no heatmap save-and-reopen walk at all. The gap in the FIXTURE
    // and the gap in the CODE were the same gap.
    const projectPath = path.join(os.tmpdir(), `plottracer-heatmap-reopen-${process.pid}.zip`);
    // ⚑ The save dialog only. `openImage` and `openProject` SHARE
    // `showOpenDialog`, so pointing it at the project up front makes
    // `resetWorkspace` load the .zip as an image - it is re-stubbed below, at
    // the moment the project is actually opened.
    await app.evaluate(({ dialog }, p) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: p });
    }, projectPath);

    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await page.getByTestId('heatmap-detect').click();
    await page.waitForTimeout(250);
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(400);
    expect(await textOf('heatmap-cells-summary')).toMatch(/20 cells read/);
    await openHeatmapGrid();
    const gridBefore = await textOf('heatmap-grid-summary');

    await page.getByTestId('save-project').click();
    await page.waitForTimeout(800);
    expect(fs.existsSync(projectPath)).toBe(true);

    // A fresh, uncalibrated heatmap workspace: no grid, no cells, nothing
    // left over for the assertions below to pass on.
    await resetWorkspace('heatmap');
    expect(await page.getByTestId('heatmap-cells-summary').count()).toBe(0);

    await app.evaluate(({ dialog }, p) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
    }, projectPath);
    await page.getByTestId('open-project').click();
    await page.waitForTimeout(1200);

    // ⚚ The GRID comes back...
    await openHeatmapGrid();
    expect(await textOf('heatmap-grid-summary')).toBe(gridBefore);
    // ...and so do the CELLS. Before the fix the matrix was empty and the user
    // had to detect and read again, on a project that had already been read.
    expect(await textOf('heatmap-cells-summary')).toMatch(/20 cells read/);
  }, 60000);

  it('detects the grid and reads the matrix, matching the figure’s own values', async () => {
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);

    // The user says how many cells the figure has - a CHECK on detection.
    await page.getByTestId('heatmap-detect').click();
    await page.waitForTimeout(200);
    expect(await textOf('heatmap-detect-message')).toMatch(/5 columns/);
    // ⚑ The size is said once, on the heading (2026-11-07); the line under it speaks only when the grid differs.
    expect(await textOf('heatmap-grid-summary')).toBe('5 × 4 cells');
    expect(await page.getByTestId('heatmap-declared-grid').count()).toBe(0);

    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(300);
    // ⚑⚑ READ CELLS IS THE ENDING, so it closes the card it finished - David's
    // *"there is nothing intuitive here to press to say 'done!'"*, answered by
    // the button that already did the job rather than by a second one beside
    // it. The card's folded line still names the grid, so nothing is lost.
    expect(await page.getByTestId('heatmap-card').count()).toBe(0);
    // ⚑ And the count now lives with the RECORD, which is the only place it
    // could survive that fold.
    expect(await textOf('heatmap-cells-summary')).toBe('20 cells read, all clean.');
    // ⚑⚑ E1 - AND DETECTION'S REPORT RETIRES WITH IT. "5 columns, matching the 4
    // boundaries found" describes a step the user is now two steps past, and the
    // summary beside it says the same figure better. It is the SAME rule adding
    // a boundary already follows ("the user overruled the proposal; the proposal
    // stops describing the grid") applied one step later: a read supersedes the
    // proposal it was read through.
    // ⚑ It matters more than tidiness. Both fold-outs are collapsed by now and
    // the message still sits ON the figure, over the plot's top-left corner -
    // there is no fold for it to hide in, so it cannot be dismissed at all.
    expect(await page.getByTestId('heatmap-detect-message').count()).toBe(0);
    // The matrix is what opens, and it is the figure's own shape: five columns
    // across, four rows down, so a reader can see which cell is which.
    expect(await page.getByTestId('heatmap-matrix-row').count()).toBe(4);
    await showHeatmapTable();
    expect(await page.getByTestId('heatmap-row').count()).toBe(20);

    // ⚑ Against the figure's OWN truth, not the app's arithmetic: the first row
    // is the cell at the origin corner.
    const first = truth.cells.find((c) => c.x_min === 0 && c.y_min === 0)!;
    const cells = await page.getByTestId('heatmap-row').first().locator('td').allTextContents();
    // ⚑ Two decimals, not four, and the difference is CLICK QUANTISATION rather
    // than slack: every calibration point here was placed by a real mouse click
    // at a fitted zoom, so it lands on a screen pixel and the frame it defines is
    // off by a fraction of an image pixel. Measured: 0.003 of a data unit on a
    // 9-unit axis, 0.04% - which is the precision a person clicking gets, and
    // the unit tests already pin the arithmetic exactly.
    // ⚑ The long view leads with IDENTITY (`column`, `row`) and then the
    // coordinates - asserted here rather than silently skipped, so a shift in
    // the column order fails with a reason instead of a NaN.
    expect(cells.slice(0, 2)).toEqual(['C1', 'R1']);
    expect(Number(cells[2])).toBeCloseTo(0.5, 2); // x centre of a 0..1 column
    expect(Number(cells[3])).toBeCloseTo(1, 2); // y centre of a 0..2 row
    // ⚑ The VALUE column, which is index 4 now that identity leads:
    // column, row, x, y, value, note.
    // ⚠️ The `range` column that used to sit between value and note is GONE with
    // the estimator - a lookup reports a value or none, so there is no interval
    // to print. The note moved from 6 to 5 with it.
    expect(Math.abs(Number(cells[4]) - first.value)).toBeLessThan(1.5);
    expect(cells[5]).toBe(''); // the NOTE column: no warning, the cell vouches for itself
  });

  it('lets a divider be DRAGGED, and re-reads the cells it moved', async () => {
    // ⚑⚑ ADJUSTABILITY IS LOAD-BEARING (David): a published heatmap's rows and
    // columns are not equally sized, and a grid that can only be generated is a
    // grid that is wrong on exactly the figures that need it most. Detection
    // proposes; this is the half where the user decides.
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await page.getByTestId('heatmap-detect').click();
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(300);
    await showHeatmapTable();
    const before = await page.getByTestId('heatmap-row').first().locator('td').allTextContents();

    // The first column's far boundary, at data x = 1 on a 0..9 axis. Its handle
    // sits just below the plot; drag it right to widen the column.
    const axisY = truth.frame.x1.y;
    const from = await imageToLocal(
      truth.frame.x1.x + ((truth.frame.x2.x - truth.frame.x1.x) * 1) / 9,
      axisY
    );
    const to = await imageToLocal(
      truth.frame.x1.x + ((truth.frame.x2.x - truth.frame.x1.x) * 2.5) / 9,
      axisY
    );
    await refreshCanvasBox();
    // ⚑ ON the axis. The grab dot used to float 16px below it, because the
    // retired `dividerHandles` had no tick mark to stand off from; a boundary is
    // drawn as a TICK now, by the same overlay a bar chart's category axis uses,
    // so the handle sits where the mark is.
    await page.mouse.move(canvasBox.x + from.lx, canvasBox.y + from.ly + HANDLE_STANDOFF);
    await page.mouse.down();
    await page.mouse.move(canvasBox.x + to.lx, canvasBox.y + to.ly + HANDLE_STANDOFF, { steps: 8 });
    await page.mouse.up();
    await page.waitForTimeout(400);

    // The cell got wider, and its value was re-read rather than left describing
    // the grid it used to have.
    const after = await page.getByTestId('heatmap-row').first().locator('td').allTextContents();
    // ⚑ Columns 0 and 1 are the cell's identity, which must NOT move - it is the
    // same cell, wider. That it stays `C1 R1` is half the assertion.
    expect(after.slice(0, 2)).toEqual(['C1', 'R1']);
    expect(Number(after[2])).toBeGreaterThan(Number(before[2])); // x centre moved right
    expect(after[4]).not.toBe(before[4]); // …and the value with it
    expect(await page.getByTestId('heatmap-row').count()).toBe(20); // no cell gained or lost

    // ⚑⚑ C1 - AND THE CALIBRATION DID NOT MOVE. Calibration points ARE the axis;
    // the grid DERIVES from them, and nothing a grid gesture does may reach the
    // layer underneath. It matters because every marker on the figure arrives at
    // ONE drag handler, which falls through to `updateCalibPointPixel` for
    // anything it does not recognise - so a divider read as a calibration handle
    // would silently recalibrate the whole figure, and every exported value
    // would be wrong with nothing on screen saying so.
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);
    // ⚑ UNFOLDED to read them: Calibrate auto-folds its card (checkpoint 86),
    // so the values are not in the DOM until the card is opened again. Asserting
    // them blind timed out - the test asking for something the screen genuinely
    // was not showing, which is the right way round for that to fail.
    await page.getByTestId('calib-fold').click();
    await page.waitForTimeout(200);
    expect(await textOf('calib-value-x1-0')).toBe(String(truth.frame.x1.value));
    expect(await textOf('calib-value-x2-0')).toBe(String(truth.frame.x2.value));
    expect(await textOf('calib-value-y2-0')).toBe(String(truth.frame.y2.value));
    // ⚑ LEFT OPEN. The Grid fold-out lives INSIDE this card, so folding it again
    // takes the grid summary - and the Read cells button - off screen with it.
    // Re-folding here is what made the rest of this walk hang: the test went
    // looking for controls it had just put away.

    // ⚑ AND IT IS UNDOABLE, which had never been verified for a boundary. An
    // adjustment you cannot take back is one users make cautiously or not at
    // all - and the grid rides in axes metadata, so undo only works because the
    // snapshot serialises the axes rather than through any grid-specific path.
    await page.getByTestId('undo').click();
    await page.waitForTimeout(400);
    // ⚑⚑ UNDO RE-READS THE TABLE AGAINST THE RESTORED GRID, matching the forward
    // path (David, 2026-08-16: *"Re-read, matching the forward path"*).
    //
    // ⚠️⚠️ THIS ASSERTION USED TO READ `.toBe(0)` - "undo clears the results
    // table" - and its own comment said it was "recorded as the behaviour, not
    // endorsed". It was worse than that: it PASSED FOR THE WRONG REASON. The
    // table was empty because the undo was LOSING THE GRID, so there was nothing
    // to re-read from - which is exactly the defect David hit on the built
    // package (*"undo removed the whole grid. :-O"*). The test had written that
    // defect down as expected behaviour, and went green on it for a release.
    // ⚑ It only surfaced once detection started taking its own snapshot, so undo
    // had a grid to land on. A test that asserts an absence will happily agree
    // with the wrong cause.
    expect(await page.getByTestId('heatmap-row').count()).toBe(20);
    // And the grid itself survived, which is the half the user actually sees.
    expect(await textOf('heatmap-grid-summary')).toMatch(/cells/i);
  }, 60000);

  it('⚑⚑ theme C: the Colour instrument reads a heatmap cell, and gives its VALUE too', async () => {
    // ⚑ It is an INSTRUMENT, not a heatmap feature - it sits with the ruler and
    // works on every type. What the heatmap adds is a calibrated key, which is
    // what turns a colour into a value: the ruler's own rule (pixels until a
    // scale exists, units after) one dimension over.
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await enterMeasureMode();
    await page.getByTestId('measure-tool-colour').click();
    await page.waitForTimeout(150);

    // ⚑⚑ A CELL'S OWN CENTRE, FROM THE GROUND TRUTH. This used to be
    // `clickAt(300, 300)`, described as "a pixel well inside the plot, so the
    // reading is a cell's fill". It sampled #ffffff - the white paper between
    // the plot and the key - and the test passed anyway, because the old
    // estimator answered that white with a confident number. The truth file
    // names where every cell IS.
    const cell = truth.cells[0]!;
    await clickImagePixel(cell.x, cell.y);
    await page.waitForTimeout(300);

    const row = page.getByTestId('measurements-panel');
    // The colour is always there, and it is a real hex rather than a name.
    expect(await row.textContent()).toMatch(/#[0-9a-f]{6}/i);
    // ...and the swatch beside it, because a hex is not a colour to the eye -
    // which is the whole point of a second opinion you can check by looking.
    expect(await page.locator('[data-testid^="measure-swatch-"]').count()).toBe(1);
    // ⚑ The colour axis IS calibrated here, and the colour is on it, so the row
    // carries the VALUE IN BRACKETS. The brackets mark the number that came
    // through a calibration; the colour beside them is the raw sample.
    const text = (await row.textContent()) ?? '';
    expect(text).toMatch(/#[0-9a-f]{6}\s*·\s*\[-?[\d.]+\]/i);
    // ⚑ AND IT IS THE RIGHT NUMBER - checked against the figure's own published
    // value for that cell, not against our own output.
    const shown = Number(/\[(-?[\d.]+)\]/.exec(text)?.[1]);
    expect(shown).toBeCloseTo(cell.value, 0);
    // ⚑ AND THE PANEL SAYS WHAT THE READING IS AGAINST. This line is shared with
    // the ruler, and its fallback branch was ANGLE - so a colour measurement
    // arrived announcing "Measured in degrees", which is what a catch-all branch
    // always does the first time a case is added past it.
    expect(await textOf('measure-ref')).toContain('colour key');
  }, 60000);

  it('⚑⚑ theme C: the same instrument on a chart with NO key reports the colour, and says so', async () => {
    // The half that makes it a general tool rather than a heatmap feature: an XY
    // figure has no colour key, so there is no value to give - and the panel
    // says which of the two readings you are getting instead of leaving the
    // missing number to be noticed.
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await enterMeasureMode();
    await page.getByTestId('measure-tool-colour').click();
    await clickAt(250, 175);
    await page.waitForTimeout(300);

    const panel = await textOf('measurements-panel');
    expect(panel).toMatch(/#[0-9a-f]{6}/i);
    // ⚑ No calibrated colour axis, so there is no value and nothing is claimed -
    // not even that the colour is "out of range", which would be a statement
    // about an axis that does not exist.
    expect(panel).not.toMatch(/\[/);
    expect(await textOf('measure-ref')).toContain('no colour key');
  }, 60000);

  it('⚑⚑ picking a cell does not MOVE the cell you picked', async () => {
    // David, driving the built app: *"The cell jumps around when you try to
    // select it."* The picked-cell line renders nothing until something is
    // picked, and it sat ABOVE the matrix - so the first click inserted a row
    // and pushed the grid down 27px. The second click of a double-click then
    // landed on the row below, which is the gesture that opens the editor.
    //
    // ⚑ MEASURED, not eyeballed: the matrix's own box before and after the
    // click. An assertion about "does it look stable" would have passed all
    // release, because nothing about it looks wrong in a still.
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await page.getByTestId('heatmap-detect').click();
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(400);

    const matrix = page.getByTestId('heatmap-matrix');
    const before = await matrix.boundingBox();
    await page.getByTestId('heatmap-matrix-cell-0-0').click();
    await page.waitForTimeout(250);
    const after = await matrix.boundingBox();
    expect(await page.getByTestId('heatmap-picked-cell').count()).toBe(1);
    expect(after!.y).toBeCloseTo(before!.y, 0);
    expect(after!.x).toBeCloseTo(before!.x, 0);
  }, 60000);

  it('⚑⚑ a grid you LAID does not stop saying so when you read it', async () => {
    // ⚠️ E1's retire-on-read cleared the line whatever it said. An even grid's
    // own sentence - "these boundaries are CHOSEN, not measured from the figure"
    // - went with detection's report, so a generated grid became
    // indistinguishable from a measured one at the exact moment its numbers
    // entered the record. A report describes the RUN and is over; provenance
    // describes the GRID and is not.
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await openHeatmapGrid();
    await page.getByTestId('heatmap-overlay-even').click();
    await page.waitForTimeout(300);
    expect(await textOf('heatmap-detect-message')).toContain('CHOSEN');

    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(500);
    // ⚑ REOPENED, because Read cells is the card's ENDING and folds it - the
    // same step this file's sibling test spells out. Everything stage 2 holds
    // goes behind that fold, so the question here is whether the sentence
    // SURVIVED the read, not whether it is still on screen beside the button.
    await openHeatmapGrid();
    expect(await textOf('heatmap-detect-message')).toContain('CHOSEN');
    // ⚑ The heatmap walk is long - its siblings carry the same explicit budget.
  }, 60000);

  it('ADDS a boundary the detector missed, and removes one it invented', async () => {
    // ⚑⚑ THE GESTURE THE APP HAS BEEN TELLING USERS TO USE. `detectGrid` refuses
    // to fill a miss in and says "place the missing ones by hand" - a sentence
    // that named an action the interface did not offer until this test's feature
    // existed. Both halves are driven here, through the card the user sees.
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await page.getByTestId('heatmap-detect').click();
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(300);
    await showHeatmapTable();
    // ⚑ REOPENED: Read cells is the card's ENDING and folds it (David, 2026-08-15).
    // The bulk name boxes and the boundary buttons live in that card, so a test
    // that uses them after reading says so. ⚑ A user is not stuck - a column's
    // name is click-to-edit on the matrix header itself.
    await openHeatmapGrid();
    // ⚑ The size is said once, on the heading (2026-11-07); the line under it speaks only when the grid differs.
    expect(await textOf('heatmap-grid-summary')).toBe('5 × 4 cells');
    expect(await page.getByTestId('heatmap-declared-grid').count()).toBe(0);
    // ⚑⚑ THE MESSAGE IS THERE FIRST, asserted so its DISAPPEARANCE below means
    // something. Without this the `.toBe(0)` at the end of this test would pass
    // just as happily if detection had stopped reporting at all - an absence
    // with no positive counterpart agrees with the wrong cause, which is how a
    // sibling test spent a release asserting a defect (see the undo note in
    // "lets a divider be DRAGGED").
    // ⚑⚑ RE-DETECTED HERE ON PURPOSE (E1, v2.3). The read above now retires
    // detection's report, so by this point it is already gone - and an absence
    // that was true before the gesture proves nothing ABOUT the gesture. Running
    // detection again restores the message, so the assertion below is once more
    // about ADDING A BOUNDARY rather than about the read that preceded it.
    await page.getByTestId('heatmap-detect').click();
    await page.waitForTimeout(200);
    expect(await textOf('heatmap-detect-message')).toMatch(/columns/i);

    await page.getByTestId('heatmap-add-column').click();
    await page.waitForTimeout(300);
    // Same rule as the sibling above: 6 placed against 5 declared, so the line
    // says what was DECLARED and the summary carries what is there.
    expect(await textOf('heatmap-grid-summary')).toMatch(/6 × 4 cells/);
    expect(await textOf('heatmap-declared-grid')).toBe('Calibration declares 5 columns × 4 rows');
    // The new boundary announces WHERE it went, in the figure's own units - a
    // cell that silently split somewhere in a six-column grid is a change the
    // user has to hunt for.
    expect(await textOf('heatmap-selected-boundary')).toMatch(/^Column boundary at x = /);
    // And the cells were re-read, not left describing the grid they had.
    expect(await page.getByTestId('heatmap-row').count()).toBe(24);
    // ⚑⚑ AND DETECTION'S REPORT IS STILL THERE - REVERSED 2026-08-25, by
    // David, on the built package. This used to assert the report was GONE, on
    // the reasoning that "5 columns, matching the 4 boundaries found" beside
    // "Grid: 6 × 4 cells" is a card contradicting itself.
    //
    // He overruled it, and the reason is the stronger one: *"You are treating
    // the users like idiots, which they are not otherwise. They can see clearly
    // that something is amiss here, but the text should just stay until they
    // click [Read cells]."* Adjusting boundaries IS the adjust-then-look loop,
    // and the report is what the user is adjusting AGAINST - taking it away at
    // the first edit removes the reference exactly when it is being used, and
    // treats one unfinished adjustment as a decision.
    //
    // ▶ `Read cells` is the gesture that means "I am done defining this grid",
    // and that is where the card's guidance retires. Nothing else does it.
    expect(await page.getByTestId('heatmap-detect-message').count()).toBe(1);

    await page.getByTestId('heatmap-remove-boundary').click();
    await page.waitForTimeout(300);
    // ⚑ The size is said once, on the heading (2026-11-07); the line under it speaks only when the grid differs.
    expect(await textOf('heatmap-grid-summary')).toBe('5 × 4 cells');
    expect(await page.getByTestId('heatmap-declared-grid').count()).toBe(0);
    expect(await page.getByTestId('heatmap-row').count()).toBe(20);

    // A row boundary is the same gesture on the other axis, and the card says so.
    await page.getByTestId('heatmap-add-row').click();
    await page.waitForTimeout(300);
    // ⚑ The grid is 5 × 5 now and the calibration still declares 4 rows, so the
    // summary carries what is there and the line beneath states the
    // declaration - the same split as the column case above (E6).
    expect(await textOf('heatmap-grid-summary')).toMatch(/5 × 5 cells/);
    expect(await textOf('heatmap-declared-grid')).toBe('Calibration declares 5 columns × 4 rows');
    expect(await textOf('heatmap-selected-boundary')).toMatch(/^Row boundary at y = /);
  });

  it('Calibrate on a heatmap is one step, and a turned picture takes the grid with it', async () => {
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await expect.poll(() => textOf('heatmap-grid-summary')).toBe('5 × 4 cells');
    await page.getByTestId('mode-image-edit').click();
    await page.getByTestId('image-edit-flip-h').click();
    await page.waitForTimeout(500);
    await page.getByTestId('mode-calibrate').click();
    expect(await textOf('heatmap-grid-summary')).toBe('5 × 4 cells');
    expect(await page.getByTestId('heatmap-axis-moved').count()).toBe(0);
    await page.getByTestId('undo').click(); // the flip
    await page.waitForTimeout(500);
    expect(await page.getByTestId('heatmap-axis-moved').count()).toBe(0);
    await page.getByTestId('undo').click(); // Calibrate, and the grid it found
    await expect.poll(() => page.getByTestId('run-calibration').isEnabled()).toBe(true);
    expect(await textOf('tips-bar')).toMatch(/Calibrate/);
  });

  it('gives a calibrated heatmap its grid straight away, and picks the handle that is CLICKED', async () => {
    // ⚑⚑ NO INVISIBLE PRECONDITION. The grid, its handles and the boundary
    // buttons are on screen the moment the calibration finishes - they used to
    // appear only after pressing Detect or Read, which nothing on screen said.
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await page.waitForTimeout(300);
    // ⚑⚑ CASE A1. This asserted `Grid: 1 × 1 cells` - the defect as its own
    // premise. A value×value heatmap got ONE cell spanning the whole figure,
    // because the grid was gated on an axis being categorical. The figure has
    // 5 columns and 4 rows and says so in the walk, whichever way it is indexed.
    // ⚑ The size is said once, on the heading (2026-11-07); the line under it speaks only when the grid differs.
    expect(await textOf('heatmap-grid-summary')).toBe('5 × 4 cells');
    expect(await page.getByTestId('heatmap-declared-grid').count()).toBe(0);

    // Click the x-divider handle at the calibrated left edge (data x = 0).
    const left = await imageToLocal(truth.frame.x1.x, truth.frame.x1.y);
    await refreshCanvasBox();
    await clickAt(left.lx, left.ly + HANDLE_STANDOFF); // the handle at the tick's end
    await page.waitForTimeout(200);
    expect(await textOf('heatmap-selected-boundary')).toMatch(/^Column boundary at x = 0\.0/);

    // ⚑ Removable, because a five-column axis has six boundaries to spare. This
    // used to assert the opposite - the axis was down to the two boundaries that
    // ARE the grid - which was only ever true because a measured axis got no
    // bands at all (case A1). The refusal at the real floor is covered by
    // `removeDividerHandle`'s own unit tests, where the floor can be reached
    // without twelve clicks.
    const remove = page.getByTestId('heatmap-remove-boundary');
    expect(await remove.isDisabled()).toBe(false);
  });

  /**
   * ⚑⚑ THE READER REACHES A HEATMAP'S OWN BANDS.
   *
   * David, 2026-09-13: *"asking for an order name list and NOT offering an OCR
   * functionality is wrong"*, and *"the order list input should go completely -
   * we do not use it for the other category graphs"*. A bar chart's names are
   * read off the figure; the heatmap asked you to type them into a comma box,
   * and the reason the reader never reached it is that the box WAS a second
   * naming mechanism, so there were no categories for names to land on.
   *
   * ⚑ The geometry is the grid's own: its boundaries are the dividers the words
   * are filed against, so `wordsToTicks` is reused unchanged. This walk proves
   * the wiring end to end - armed, dragged, one row per column, applied onto
   * the bands - rather than what any particular figure's text says.
   */
  it('⚑⚑ reads a heatmap\'s column names off the figure, onto its columns', async () => {
    await resetWorkspace('heatmap');
    await calibrateHeatmapBothCategorical();
    await page.getByTestId('heatmap-detect').click();
    await page.waitForTimeout(300);

    await page.getByTestId('heatmap-read-x-names').click();
    await page.waitForTimeout(150);
    expect(
      await page.getByTestId('heatmap-read-x-names').innerText(),
      'the button says what it is waiting for'
    ).toMatch(/Drag a box/i);

    // The row of labels under the plot, in image pixels through the live view.
    // ⚑ Started well BELOW the axis line: the grid's own boundary handles sit
    // on it, and a Konva handle takes the press before the stage's marquee ever
    // sees it - which is why the first version of this walk read nothing at all.
    const from = await imageToLocal(truth.frame.x1.x - 10, truth.frame.x1.y + 22);
    const to = await imageToLocal(truth.frame.x2.x + 10, truth.frame.x1.y + 52);
    await refreshCanvasBox();
    await page.mouse.move(canvasBox.x + from.lx, canvasBox.y + from.ly);
    await page.mouse.down();
    await page.mouse.move(canvasBox.x + to.lx, canvasBox.y + to.ly, { steps: 8 });
    await page.mouse.up();
    await page.waitForTimeout(2500);

    await page.getByTestId('ocr-review-card').waitFor({ state: 'visible', timeout: 20000 });
    const rows = await page.locator('[data-testid^="ocr-row-"]').count();
    expect(rows, 'a row per column the box covered').toBeGreaterThan(0);

    // ⚑ Corrected by hand, which is what the card is for. Whichever band the
    // reader filed its first word under is the band this name belongs to - the
    // walk is about the wiring, not about what this figure's text happens to
    // say, so it follows the card rather than asserting an index.
    const firstField = page.locator('[data-testid^="ocr-text-"]').first();
    const band = (await firstField.getAttribute('data-testid'))!.split('-').pop()!;
    await firstField.fill('BRCA1');
    await page.getByTestId('ocr-apply').click();
    await page.waitForTimeout(400);
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(400);
    await showHeatmapTable();
    const names = await page.locator('[data-testid="heatmap-row"] td:nth-child(3)').allTextContents();
    expect(names, `the name landed on column ${Number(band) + 1}`).toContain('BRCA1');
  }, 60000);

  /**
   * ⚑⚑ THE CARD SAYS ONE THING: A MEASURED AXIS IS IDENTIFIED BY ITS
   * COORDINATES.
   *
   * David, shown a mixed figure whose columns had no name editor while the
   * button to read column names sat there live: *"this has to be the only
   * option, no?"* It is. If a band's identity is its measured coordinate, then
   * offering to read a name for it is offering to record something the figure
   * did not use to identify it, and the reader would have nowhere to put what
   * it read - a control whose outcome is already decided, which is the shape
   * the tick convention row was in until this morning.
   */
  it('⚑⚑ offers the reader only for the axis that can hold names', async () => {
    await resetWorkspace('heatmap');
    await calibrateHeatmapCategorical(); // Y named, X measured
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(400);
    await showHeatmapTable();
    await openHeatmapGrid();

    expect(await page.getByTestId('heatmap-read-y-names').isDisabled()).toBe(false);
    expect(
      await page.getByTestId('heatmap-read-x-names').isDisabled(),
      'the X axis is measured, so its columns take no names'
    ).toBe(true);
    // …and the table agrees: rows can be named, columns show their coordinate.
    expect(await page.locator('[data-testid^="heatmap-y-name-"]').count()).toBeGreaterThan(0);
    expect(await page.locator('[data-testid^="heatmap-x-name-"]').count()).toBe(0);
  }, 60000);

  it('NAMES the columns, and the names travel into the export beside the bounds', async () => {
    // ⚑⚑ "The label is the coordinate." The most common published heatmap is
    // category × category - gene × sample, confusion matrix, correlation matrix
    // - and an export reading `1, 2, 3` where the figure prints `BRCA1` cannot
    // be rejoined to anything the reader has. Driven through the card and out to
    // a real file, because that file is the product.
    //
    // ⚑⚑ A CATEGORICAL calibration now, and that is the point rather than a
    // convenience. This used to name the bands of a value × value figure
    // through the bulk comma boxes, which were the only way to do it - the
    // table has always gated its per-band name editor on the band being a
    // CATEGORY. With the boxes gone (2026-09-13) that gate is the whole rule,
    // and it is the right one: on a named axis the printed name is what
    // identifies the cell, while on a continuous one the coordinate already
    // does and a name would be invented rather than read.
    await resetWorkspace('heatmap');
    await calibrateHeatmapBothCategorical();
    await page.getByTestId('heatmap-detect').click();
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(400);
    await showHeatmapTable();
    // ⚑ REOPENED: Read cells is the card's ENDING and folds it (David, 2026-08-15).
    // The bulk name boxes and the boundary buttons live in that card, so a test
    // that uses them after reading says so. ⚑ A user is not stuck - a column's
    // name is click-to-edit on the matrix header itself.
    await openHeatmapGrid();

    // ⚑ Named one band at a time, the way the card now offers - see
    // `nameHeatmapBand`. Columns left to right are bands 0..n; rows are bands
    // counted from the BOTTOM, which is what the order case below turns on.
    await nameHeatmapBand('x', 0, 'BRCA1');
    await nameHeatmapBand('x', 1, 'TP53');
    await nameHeatmapBand('x', 2, 'EGFR, mut');
    await nameHeatmapBand('x', 3, 'KRAS');
    await nameHeatmapBand('y', 3, 'top');
    await nameHeatmapBand('y', 2, 'upper');
    await nameHeatmapBand('y', 1, 'lower');
    await nameHeatmapBand('y', 0, 'bottom');
    // The card counts rather than refuses - four names on a five-column figure
    // is someone part-way through, not an error.
    expect(await textOf('heatmap-label-coverage')).toMatch(/Columns: 4 of 5 named/);
    // The table shows the name the moment it is typed, without re-reading.
    const first = await page.getByTestId('heatmap-row').first().locator('td').allTextContents();
    // ⚑ Identity leads; the NAME is the x coordinate's column, two along.
    expect(first.slice(0, 2)).toEqual(['C1', 'R1']);
    expect(first[2]).toBe('BRCA1');

    // ⚑⚑ THE ROW ORDER, which the v2.2 audit caught: the table is ordered by
    // cell index and cell row 0 is yMin - the BOTTOM of the figure - while a
    // person copies names off a heatmap TOP-DOWN. So the first row name typed
    // must land on the LAST table row, and the last name on the first. Before
    // the fix every row name was filed one-for-one against the wrong row, with
    // every value correct and nothing on screen saying so.
    const rowCount = await page.getByTestId('heatmap-row').count();
    expect(first[3]).toBe('bottom');
    const lastRow = await page.getByTestId('heatmap-row').nth(rowCount - 1).locator('td').allTextContents();
    expect(lastRow[3]).toBe('top');
    // ⚑⚑ And the OTHER way in is offered, per axis. The bulk boxes carried the
    // reading-order convention in their placeholders; naming a band in the
    // table needs no convention at all, because you name the one you are
    // looking at.
    expect(await page.getByTestId('heatmap-read-x-names').isVisible()).toBe(true);
    expect(await page.getByTestId('heatmap-read-y-names').isVisible()).toBe(true);

    const csvPath = heatmapTempFile('csv');
    await stubHeatmapSaveDialog(csvPath);
    await page.getByTestId('export-csv').click();
    await page.getByTestId('export-format-csv').click();
    const csv = await expect
      .poll(() => (fs.existsSync(csvPath) ? fs.readFileSync(csvPath, 'utf8') : ''), { timeout: 8000 })
      .not.toBe('')
      .then(() => fs.readFileSync(csvPath, 'utf8'));

    // ⚑ The name is BESIDE the measured bounds, never instead of them: the
    // bounds are read off the pixels and stay true whatever the axis is called.
    // ⚑ A named axis exports no centre or width for its bands - there is no
    // coordinate to take a midpoint of - so the header is asserted on the part
    // that both kinds share: identity, then the names, then the measured
    // bounds.
    // ⚑ A NAMED axis says so in its own column headings - "x min (category
    // index)" - because a band index is not a millimetre and a reader joining
    // this file to anything needs to know which it has.
    expect(csv).toMatch(
      /x label,y label,x min[^,]*,x max[^,]*,y min[^,]*,y max[^,]*,x centre[^,]*,y centre[^,]*,x width[^,]*,y height[^,]*,value/
    );
    // ⚑ The first cell is col 0 / row 0 - the figure's BOTTOM-left - so it
    // carries the LAST row name typed. The order survives into the file.
    // ⚑ IDENTITY LEADS THE EXPORTED ROW TOO, unconditionally - David: *"whatever
    // we export needs to be usable as a basis for reconstructing the same
    // graph."* The names follow it where the figure prints them.
    expect(csv).toMatch(/^C1,R1,BRCA1,bottom,/m);
    // A quoted name keeps its comma through the record AND through the CSV.
    expect(csv).toMatch(/"EGFR, mut"/);
    // The matrix's header row takes the names, where there is only one slot.
    expect(csv).toMatch(/BRCA1,TP53,"EGFR, mut",KRAS/);
    fs.unlinkSync(csvPath);
  });

  it('puts the CELLS where every other type puts its record, not in the card', async () => {
    // ⚑⚑ THE INVARIANT A LINT RULE COULD NOT EXPRESS. The rail fold-out redesign
    // settled it and marked it LOCKED - a fold-out takes INPUTS, a type's record
    // goes to the Data-points panel - and v2.2 shipped a Heatmap card holding
    // both, so a heatmap's output sat where no other type's does while the panel
    // users actually read said "No points yet". David: *"we DO want the output
    // in the same place as for the other graphs… Else it becomes very confusing
    // for the users, and extremely inconsistent."*
    //
    // ⚑ A first attempt to catch this with a lint rule ("no <table> in a Card")
    // was WITHDRAWN: it fired on GeometryCard, which is a legitimate
    // series-bound output card under the same LOCKED note. The real invariant is
    // about the PRIMARY RECORD, not about tables, and it is checkable only by
    // asking where the record actually rendered.
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await page.getByTestId('heatmap-detect').click();
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(400);
    await showHeatmapTable();

    expect(await page.getByTestId('heatmap-row').count()).toBeGreaterThan(0);
    // The record is INSIDE the data-points panel…
    const inPanel = await page
      .locator('[data-testid="data-points-panel"] [data-testid="heatmap-row"]')
      .count();
    expect(inPanel).toBeGreaterThan(0);
    // …and NOT inside the calibration card's grid fold-down, which is inputs.
    expect(
      await page.locator('[data-testid="heatmap-grid-panel"] [data-testid="heatmap-row"]').count()
    ).toBe(0);
    // The panel names what it holds, as it already does for a histogram's bins.
    expect(await textOf('data-points-heading')).toBe('Cells');
  });

  it('⚑⚑ UNDO takes back the READ, not the whole grid - the two are separate steps', async () => {
    // ⚠️ DAVID, 2026-08-16, on the built package: *"undo removed the whole grid.
    // :-O"* - and he was right. Neither `Detect grid` nor `Read cells` took an
    // undo snapshot, so the two actions that produce the ENTIRE heatmap record
    // were invisible to undo. One Ctrl+Z jumped back past both of them, to the
    // last calibration step, and the grid went with it.
    //
    // ⚑ Only EDITING a divider and CORRECTING a cell ever committed. The
    // asymmetry is the tell: adjusting the record was undoable, CREATING it was
    // not.
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await openHeatmapGrid();
    await page.getByTestId('heatmap-detect').click();
    await page.waitForTimeout(300);
    const detected = await textOf('heatmap-grid-summary');
    expect(detected).toMatch(/cells/i);

    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(400);
    // ⚑ The MATRIX is the default view, so that is what a read produces.
    expect(await page.getByTestId('heatmap-matrix-row').count()).toBeGreaterThan(0);

    // ONE undo takes back the READ, and only the read. The grid is still there,
    // because detecting it was its own step.
    await page.getByTestId('undo').click();
    await page.waitForTimeout(400);
    // ⚑ OPENED TO LOOK (v2.3, E2). Reading the cells folds the card to its one
    // line - "Calibration · Calibrated ✓ · 20 cells read ✓" - and undo re-reads
    // them, so the card is still FINISHED and still folded. The grid's own
    // summary lives inside the card now, not beside it, so inspecting it means
    // opening the card. That is the design, not a regression: a finished card
    // reports what it recorded, and the detail is one click away.
    await openHeatmapGrid();
    expect(await textOf('heatmap-grid-summary'), 'the grid must survive an undo').toBe(detected);

    // ⚑ THE CELLS COME BACK WITH IT, and that is the OTHER rule working, not a
    // failure: restoring a grid RE-READS its cells rather than emptying the
    // table (David, 2026-08-16: *"Re-read, matching the forward path"*). So
    // undoing a read is visually a no-op - what the snapshot buys is that undo
    // has somewhere to LAND between "grid detected" and "calibration finished",
    // instead of stepping over both.
    expect(await page.getByTestId('heatmap-matrix-row').count()).toBeGreaterThan(0);

    // And the grid is still readable afterwards - the dead end David hit, where
    // the grid was gone and Read cells was therefore disabled.
    expect(await page.getByTestId('heatmap-read').isEnabled()).toBe(true);
  });

  it('lets a CATEGORY name be edited in the table, on the band it belongs to', async () => {
    // ⚑ A name is the one thing in that table the figure does not measure - it
    // is transcribed by a person, and a person mistypes. Same click-to-edit the
    // bar chart's Category column has had since v2.0.
    //
    // ⚑⚑ AND IT MUST LAND ON THE RIGHT BAND. The table works in CELL indices
    // (row 0 = yMin, the bottom) while the name boxes work in READING order
    // (first name = the top). An edit that wrote the cell index straight into
    // the typed text would put the name on the mirror-image row - the exact
    // defect the audit found this morning, re-entered from the other end.
    await resetWorkspace('heatmap');
    await calibrateHeatmapCategorical();
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(500);
    await showHeatmapTable();
    // ⚑ REOPENED: Read cells is the card's ENDING and folds it (David, 2026-08-15).
    // The bulk name boxes and the boundary buttons live in that card, so a test
    // that uses them after reading says so. ⚑ A user is not stuck - a column's
    // name is click-to-edit on the matrix header itself.
    await openHeatmapGrid();

    // Name the rows top-down, then correct the TOP one from the table.
    await nameHeatmapBand('y', 3, 'top');
    await nameHeatmapBand('y', 2, 'upper');
    await nameHeatmapBand('y', 1, 'lower');
    await nameHeatmapBand('y', 0, 'bottom');
    const rows = await page.getByTestId('heatmap-row').count();
    // The LAST table row is the top of the figure - that is where "top" went.
    const last = page.getByTestId('heatmap-row').nth(rows - 1);
    expect((await last.locator('td').allTextContents())[3]).toBe('top');

    // ⚑ The band index, not the table row: the last table row is the TOP of the
    // figure, which is the highest cell index. `EditableName` reuses one testid
    // for the resting span and the open input, so it has to be the exact band.
    const topBand = 3; // four rows on this figure
    // ⚑ SCOPED TO ONE TABLE ROW. The long form repeats a band's name once per
    // cell - five copies now that a measured x axis has bands of its own (case
    // A1), where it used to have exactly one. And `EditableName` reuses one
    // testid for the resting span and the open input, so the row is the only
    // thing that makes either unambiguous.
    // ⚑⚑ THE MULTI-COPY CASE IS THE POINT, so it is asserted rather than assumed.
    // Keying the editor on the BAND mounted one autoFocus input per copy, each
    // blurring the last, and onBlur closes the editor - the name could not be
    // opened at all. Invisible until a measured x axis had bands of its own
    // (case A1); before that every band appeared in exactly one row.
    expect(await page.getByTestId(`heatmap-y-name-${topBand}`).count()).toBeGreaterThan(1);
    const nameCell = last.getByTestId(`heatmap-y-name-${topBand}`);
    await nameCell.scrollIntoViewIfNeeded();
    // ⚑ DOUBLE click (v2.3, A3): a single click selects, editing needs two.
    // ⚠️ THIS WALK IS WHY `EditableName` STOPS ITS OWN CLICK. The long form's
    // row picks its cell on click, so a name cell inside it answered to two
    // gestures at once and the double click could not land. A name is not a
    // value: naming a band and picking a cell are different acts that happen to
    // share a row.
    await nameCell.dblclick();
    await page.waitForTimeout(200);
    expect(await page.locator(`input[data-testid="heatmap-y-name-${topBand}"]`).count()).toBe(1);
    const editor = last.locator(`input[data-testid="heatmap-y-name-${topBand}"]`);
    await editor.fill('RENAMED');
    await editor.press('Enter');
    await page.waitForTimeout(300);

    // It landed on the band that was clicked…
    expect((await page.getByTestId('heatmap-row').nth(rows - 1).locator('td').allTextContents())[3]).toBe('RENAMED');
    // …and the rows BELOW it are untouched, which is the proof the edit went
    // through the reading-order mapping rather than around it: a cell index
    // written straight into the stored list would have moved a different row.
    // The long form lists one row per CELL, so the bands repeat; the first and
    // last rows are the two ends of the figure and are what the order turns on.
    const firstRowName = (await page.getByTestId('heatmap-row').first().locator('td').allTextContents())[3];
    expect(firstRowName, 'the bottom band is untouched').toBe('bottom');
  });

  it('links the picked CELL between the figure and the results, both ways', async () => {
    // ⚑⚑ David: *"I do not think that I can select something on the heatmap, and
    // that is selected in the matrix or table… if you are on a square in the
    // matrix, it is highlighted in the heatmap?"* Correct - a heatmap's cells
    // have no markers, so none of the selection machinery reached them. Every
    // other type ties its table to its canvas; this is that, for a matrix.
    //
    // ⚑ AND IT CLOSES A REAL FALLTHROUGH. A bare click on a heatmap used to
    // reach `add-point` and drop a raw datum into the active series - invisible
    // until export, on a type whose own tips bar says values come from the grid.
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await page.getByTestId('heatmap-detect').click();
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(400);

    // From the matrix: clicking a square picks that cell.
    await page.getByTestId('heatmap-matrix-cell-2-1').click();
    await page.waitForTimeout(200);
    expect(await textOf('heatmap-selected-cell')).toBe('2,1');

    // From the figure: a click inside a different cell moves the pick, and adds
    // NOTHING to the series. ⚑ With the Select tool: since v2.7 Calibrate leaves the user on Pan (David,
    // 2026-11-01), where a click is inert, and Place points is greyed on a heatmap; this click used to reach the
    // cell pick through Place point's fallthrough.
    await page.getByTestId('mode-select').click();
    const middle = await imageToLocal(
      truth.frame.x1.x + (truth.frame.x2.x - truth.frame.x1.x) * 0.75,
      (truth.frame.x1.y + truth.frame.y2.y) / 2
    );
    await refreshCanvasBox();
    await clickAt(middle.lx, middle.ly);
    await page.waitForTimeout(300);
    expect(await textOf('heatmap-selected-cell')).not.toBe('2,1');
    expect(await textOf('heatmap-selected-cell')).not.toBe('');
    // The click identified a cell; it did not record one.
    // ⚑⚑ ASKED OF THE RECORD, NOT OF THE SERIES LABEL (v2.3). This used to read
    // the `(0)` beside `Series 1`, and that count is gone on a heatmap: its
    // record is CELLS, and a series counter reading 0 directly above
    // "20 cells read, all clean." was two lines counting different things with
    // nothing saying so. The cells summary is what counts a heatmap's readings,
    // so it is what this asks.
    expect(await page.getByTestId('series-select').textContent()).toBe('Series 1');
    expect(await textOf('heatmap-cells-summary')).toMatch(/20 cells read/);

    // Clicking the picked square again clears it.
    const picked = (await textOf('heatmap-selected-cell')).split(',');
    await page.getByTestId(`heatmap-matrix-cell-${picked[0]}-${picked[1]}`).click();
    await page.waitForTimeout(200);
    expect(await textOf('heatmap-selected-cell')).toBe('');
  });

  // ⚑ The name says what THIS test does. That an edited cell MOVES with the key
  // is the design's own proof and it lives in `heatmapRun.test.ts`, where a
  // recalibration is two lines instead of a second walk through the UI.
  it('lets a person correct a cell, and hands it back to the key on demand', async () => {
    // ⚑⚑ B7 + B16. David: *"there might be something in the color/patern/shape
    // that a user can see and we can't"* - a hatched cell, an asterisk over the
    // fill, a label bleeding into the colour. Their eye is the better instrument
    // for those, so their number is a MEASUREMENT and goes into the record the
    // way ours does: as a position on the third axis.
    //
    // ⚑ EVERY CLICK HERE IS ONE THE SCREEN OFFERS (gate 4). The value carries
    // the same dashed click-to-edit underline every other typed value in the app
    // has had since v1.3, and the cell SHOWS its source - so the right-click menu
    // changes something already visible rather than revealing it.
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await page.getByTestId('heatmap-detect').click();
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(400);

    const fromKey = await textOf('heatmap-matrix-cell-2-1');
    expect(fromKey).not.toBe('');
    expect(fromKey).not.toMatch(/\[/); // read from the colour: no brackets

    // ⚑⚑ CLICKING A MATRIX CELL SELECTS IT AND NOTHING ELSE. In this view the
    // cell IS the value, so an editor opening here would eat the selection
    // click - and, seeded with the current number, would commit it on blur and
    // stamp a cell as user-read that nobody typed into. The picked-cell line is
    // where the value can be corrected, and it appears BECAUSE of this click.
    await page.getByTestId('heatmap-matrix-cell-2-1').click();
    await page.waitForTimeout(200);
    expect(await page.locator('input[data-testid="heatmap-value-edit-2-1"]').count()).toBe(0);
    // ⚑ ALL THREE COORDINATES - a heatmap is 2.5D, and where the cell sits on
    // the colour key is a coordinate exactly as its column and row are.
    const picked = await textOf('heatmap-picked-cell');
    expect(picked).toMatch(/C3/);
    expect(picked).toMatch(/R2/);
    expect(picked).toMatch(/value/);

    await page.getByTestId('heatmap-picked-cell').getByTestId('heatmap-value-2-1').dblclick();
    await page.waitForTimeout(200);
    const editor = page.locator('input[data-testid="heatmap-value-edit-2-1"]');
    expect(await editor.count()).toBe(1);
    await editor.fill('59');
    await editor.press('Enter');
    await page.waitForTimeout(400);

    // ⚑⚑ SQUARE brackets - the scholarly "editorially supplied", and the one
    // channel that survives a paste into a spreadsheet. NOT round: `(59)` is
    // accounting notation for MINUS 59, which Excel applies silently.
    // ⚑ `59.000`, not `59`: what is stored is a POSITION on the key, so the
    // number shown is read back through the scale at the table's own precision
    // like every other cell. It is not the string that was typed, and after a
    // recalibration it will not be the number that was typed either.
    expect(await textOf('heatmap-matrix-cell-2-1')).toBe('[59.000]');
    // …and nothing else moved.
    expect(await textOf('heatmap-matrix-cell-1-1')).not.toMatch(/\[/);

    // The right-click menu names both instruments, and offers the one this cell
    // is NOT using.
    await page.getByTestId('heatmap-matrix-cell-2-1').click({ button: 'right' });
    await page.waitForTimeout(200);
    expect(await page.getByTestId('ctx-heatmap-use-mine').textContent()).toMatch(/Edit my value/);
    await page.getByTestId('ctx-heatmap-use-key').click();
    await page.waitForTimeout(400);

    // Back to the key's own reading, brackets and all gone.
    expect(await textOf('heatmap-matrix-cell-2-1')).toBe(fromKey);
  });

  it('P1 - drags the cell along the COLOUR KEY, the third axis’s own handle', async () => {
    // ⚑⚑ THE OTHER HALF OF THE PAIR. Every value in this app has both - drag the
    // marker or type the number - and since B7 the third axis had only the typed
    // one. David: *"make that marker DRAGGABLE, with instant color update of the
    // background of the cell? and if you change the value, the marker also
    // moves."*
    //
    // ⚑ The drag is the PRIMITIVE: the record stores a POSITION on the key, so
    // dragging writes it outright while typing has to be converted first.
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await page.getByTestId('heatmap-detect').click();
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(400);

    // No cell picked, no cursor: a range has no single position on the key.
    await page.getByTestId('heatmap-matrix-cell-2-1').click();
    await page.waitForTimeout(200);
    const before = await textOf('heatmap-matrix-cell-2-1');
    expect(before).not.toMatch(/\[/);

    // Drag the cursor along the key - from where this cell sits to a clearly
    // different place on the strip.
    // ⚑⚑ THE GRAB POINT IS READ, NOT ASSUMED. The cursor sits wherever this
    // cell's own reading puts it on the key - a number no test can know in
    // advance - so it is taken from the mirrored readout, the same way every
    // other Konva-only fact in this file is asserted. Guessing a position and
    // pressing there is how a drag test passes while touching nothing.
    const cursorAt = Number(await textOf('heatmap-key-cursor'));
    expect(Number.isFinite(cursorAt)).toBe(true);
    const onKey = (t: number) => ({
      x: truth.key.from.x + (truth.key.to.x - truth.key.from.x) * t,
      y: truth.key.from.y + (truth.key.to.y - truth.key.from.y) * t,
    });
    const grab = onKey(cursorAt);
    const drop = onKey(cursorAt > 0.5 ? cursorAt - 0.3 : cursorAt + 0.3);
    const from = await imageToLocal(grab.x, grab.y);
    const to = await imageToLocal(drop.x, drop.y);
    await refreshCanvasBox();
    await page.mouse.move(canvasBox.x + from.lx, canvasBox.y + from.ly);
    await page.mouse.down();
    await page.mouse.move(canvasBox.x + to.lx, canvasBox.y + to.ly, { steps: 10 });
    await page.mouse.up();
    await page.waitForTimeout(500);

    // ⚑ Whatever the exact number, the cell is now a PERSON's reading - square
    // brackets, no tint - and it changed.
    const after = await textOf('heatmap-matrix-cell-2-1');
    expect(after).toMatch(/^\[.*\]$/);
    expect(after).not.toBe(before);

    // ⚑⚑ AND THERE IS A WAY BACK, on the line itself rather than behind a
    // right-click nobody would find (B16's own warning about itself).
    expect(await page.getByTestId('heatmap-reset-cell').count()).toBe(1);
    await page.getByTestId('heatmap-reset-cell').click();
    await page.waitForTimeout(400);
    expect(await textOf('heatmap-matrix-cell-2-1')).toBe(before);
    // …and the button goes with it, because there is nothing left to reset.
    expect(await page.getByTestId('heatmap-reset-cell').count()).toBe(0);
  });

  it('records NOTHING when an editor is opened and closed without typing', async () => {
    // ⚑⚑ A GLANCE IS NOT A MEASUREMENT. The editor opens seeded with the number
    // already there, so committing on blur wrote that number back as the user's
    // own reading - a cell stamped user-read that nobody typed into, and in the
    // file indistinguishable from one they did. Found by the suite, not by
    // reasoning: it surfaced as a multi-select test losing its second cell.
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await page.getByTestId('heatmap-detect').click();
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(400);

    await page.getByTestId('heatmap-matrix-cell-2-1').click();
    await page.waitForTimeout(150);
    const before = await textOf('heatmap-matrix-cell-2-1');
    await page.getByTestId('heatmap-picked-cell').getByTestId('heatmap-value-2-1').dblclick();
    await page.waitForTimeout(150);
    await page.locator('input[data-testid="heatmap-value-edit-2-1"]').press('Enter');
    await page.waitForTimeout(300);

    expect(await textOf('heatmap-matrix-cell-2-1')).toBe(before);
    expect(before).not.toMatch(/\[/);
  });

  it('B12 - calibrates from THREE corners, with no checkbox to find and tick', async () => {
    // ⚑⚑ THREE POINTS ARE THE AFFINE MINIMUM, so on a heatmap they are simply
    // THE WALK. Two can never define a 2-D transform - which is what killed the
    // share-both-corners feature - and four can be placed inconsistently, which
    // is what the parallel-axes guard is for. The checkbox existed to fold a
    // fourth click away; where three is the only sensible walk, unticking it
    // could only ask for a worse one.
    //
    // ⚑ David saw the old version from the other side on day one: *"the text for
    // shared origin is misleading or incorrect"* and *"we are missing a data
    // point out."* A data point WAS missing. Now none is, and nothing is asked.
    await resetWorkspace('heatmap');
    await page.getByTestId('calib-choice-xIsCategory-true').check();
    await page.getByTestId('calib-choice-yIsCategory-true').check();
    await page.waitForTimeout(200);
    // Gone - an option nobody should choose is an option that should not be there.
    expect(await page.getByTestId('common-origin').count()).toBe(0);

    // ⚑ THE PROMPT NAMES BOTH BANDS, so every click is fully described before it
    // is made - the gate that a walkthrough test may only click what the screen
    // tells it to. It must NOT say "where the axes meet": on `heatmap.2` they
    // do not meet where a reader expects.
    await markDataAreaImage(truth.frame.x1.x, truth.frame.y2.y, truth.frame.x2.x, truth.frame.x1.y); // the card asks for the data area first (v2.7)
    const first = await textOf('tips-bar');
    expect(first).toMatch(/FIRST column/);
    expect(first).toMatch(/FIRST row/);
    expect(first).not.toMatch(/axes meet/i);

    await clickImagePixel(truth.frame.x1.x, truth.frame.x1.y); // first column × first row
    await clickImagePixel(truth.frame.x2.x, truth.frame.x2.y); // last column × first row
    await confirmValue('5'); // five columns
    await page.waitForTimeout(200);

    // The shared corner arrived without a click AND without a tick-box, so the
    // walk is already asking for the third and last corner.
    expect(await textOf('calibration-bar')).toMatch(/3\/8/);
    expect(await textOf('tips-bar')).toMatch(/LAST row/);

    // ⚑⚑ AND IT CALIBRATES - the assertion the feature this replaces never made.
    // Both of its tests stopped at a step count and never called Calibrate, so
    // they proved a walk could be performed and nothing about the result.
    await clickImagePixel(truth.frame.y2.x, truth.frame.y2.y);
    await confirmValue('4'); // four rows
    await clickImagePixel(truth.key.from.x, truth.key.from.y);
    await clickImagePixel(truth.key.to.x, truth.key.to.y);
    for (const tick of truth.key.ticks) {
      await clickImagePixel(tick.x, tick.y);
      await confirmValue(String(tick.value));
    }
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(250);
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);
  });

  it('says WHY Remove is unavailable at the floor, before it is pressed', async () => {
    // ⚑ The model's refusal is unit-tested (`removeDividerHandle`); this is the
    // half only the screen can show - a disabled button carrying its reason,
    // because a button that fails on click teaches nothing. Declaring one
    // column and one row is the cheapest way to stand on the floor.
    await resetWorkspace('heatmap');
    await calibrateHeatmapDeclaring('1', '1');
    await page.waitForTimeout(300);
    const left = await imageToLocal(truth.frame.x1.x, truth.frame.x1.y);
    await refreshCanvasBox();
    await clickAt(left.lx, left.ly + HANDLE_STANDOFF); // the handle at the tick's end
    await page.waitForTimeout(200);
    const remove = page.getByTestId('heatmap-remove-boundary');
    expect(await remove.isDisabled()).toBe(true);
    expect(await remove.getAttribute('title')).toMatch(/last two boundaries/);
  });

  it('a refused extraction tool says WHY on the button, not "Not available for this graph type"', async () => {
    // ⚑⚑ REFUSE WITH THE REQUIREMENT. Heatmap and Pie declare `autoExtractKind:
    // 'none'` and used to fall through a `config.id === …` cascade to the
    // contentless generic sentence -- so the two types where the reason is the
    // most interesting thing about them were the two that withheld it.
    //
    // The registry test (engine/__tests__/axesConfigTable.test.ts) proves every
    // refusing type DECLARES a reason; this proves the declaration reaches the
    // real button in the built app, which no unit test can see.
    await resetWorkspace('heatmap');
    await calibrateHeatmapDeclaring('1', '1');
    await page.waitForTimeout(200);
    // ⚑ Since v2.7 the refusal sits on the tools inside the Data extraction card, each greyed in its place (David,
    // 2026-10-31), and on a heatmap every one of them is greyed: its cells are read at the end of the calibration
    // card (David, 2026-11-01). A disabled <button> suppresses its own tooltip in Chromium, so the card puts the
    // reason on the WRAPPING SPAN.
    await page.getByTestId('mode-data-extraction').click();
    for (const tool of ['find-lines', 'color-trace', 'segment-fill', 'interpolate', 'place-point', 'cut']) {
      const button = page.getByTestId(`extract-tool-${tool}`);
      expect(await button.isDisabled(), tool).toBe(true);
      const reason = await button.locator('xpath=..').getAttribute('title');
      expect(reason, `${tool}: the reason reaches the tooltip at all`).toBeTruthy();
      expect(reason).not.toMatch(/not available for this graph type|not for this graph type/i);
      expect(reason).toMatch(/Read cells/); // it names what to do instead
    }
  });

  it('P4 - a dragged boundary STAYS ON ITS AXIS, not where the mouse let go', async () => {
    // ⚑⚑ David: *"Why are the tick marks not bound to the axis???"* Dragging
    // mutates the Konva node's position, but React re-applies only a prop whose
    // VALUE CHANGED - and the model CONSTRAINS the drag (an x-divider keeps only
    // the drop's x). So the perpendicular coordinate never changes in state, is
    // never re-applied, and the handle stays wherever the mouse let go, off the
    // axis, while the model is perfectly correct. The picture lies and the data
    // does not.
    //
    // ⚑ The same defect is on the bar chart's category ticks and has been since
    // v2.1 - it just reads as sloppiness on a horizontal axis instead of as
    // obviously wrong against a grid. The fix is in the renderer, so this covers
    // every constrained handle in the app.
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await page.waitForTimeout(400);

    const axisY = truth.frame.x1.y;
    // ⚑ truth.grid.x is in DATA units; imageToLocal takes IMAGE pixels. Convert
    // through the frame the figure was calibrated on, as the drag test above does.
    const px = (dataX: number) =>
      truth.frame.x1.x +
      ((truth.frame.x2.x - truth.frame.x1.x) * (dataX - truth.frame.x1.value)) /
        (truth.frame.x2.value - truth.frame.x1.value);
    const before = await imageToLocal(px(truth.grid.x[1]!), axisY);
    await refreshCanvasBox();
    // ⚑⚑ NOTHING IS SELECTED FIRST. An earlier version clicked a handle before
    // dragging, and selection PERSISTS - so the "is anything selected?" check
    // was answered by that first click no matter where the later one landed.
    // The assertion measured its own setup.
    //
    // A move the model ACCEPTS re-renders, and the new x drags the node back
    // into place by accident. A move it REFUSES changes no state at all, so
    // nothing re-renders and the handle simply stays where the mouse let go.
    // Dragging past a neighbour is refused - `moveDivider` will not let a
    // boundary cross another.
    const past = await imageToLocal(px(truth.grid.x[3]! + 1), axisY);
    await refreshCanvasBox();
    await page.mouse.move(canvasBox.x + before.lx, canvasBox.y + before.ly + HANDLE_STANDOFF);
    await page.mouse.down();
    await page.mouse.move(canvasBox.x + past.lx, canvasBox.y + past.ly + 60, { steps: 8 });
    await page.mouse.up();
    await page.waitForTimeout(400);

    // THE DECISIVE ASSERTION: click where the mouse let go. If the handle stayed
    // there - 60px off its own axis - that click selects it.
    await refreshCanvasBox();
    await clickAt(past.lx, past.ly + 60);
    await page.waitForTimeout(250);
    expect(await page.getByTestId('heatmap-selected-boundary').count()).toBe(0);

    // …and it is back on the axis, where a click still finds it. That also
    // covers the other half: the handle sits ON the tick, not 16px below it.
    await refreshCanvasBox();
    await clickAt(before.lx, before.ly + HANDLE_STANDOFF);
    await page.waitForTimeout(250);
    expect(await textOf('heatmap-selected-boundary')).toMatch(/^Column boundary/);
    // The refusal held, so the grid is unchanged.
    expect(await page.getByTestId('heatmap-grid-summary').textContent()).toMatch(/5 × 4 cells/);
  });

  it('lets a MISTYPED calibration value be corrected without redoing the walk', async () => {
    // ⚑⚑ David, looking at a log colour key that refused his 0 and told him to
    // enter a positive value: *"And I don't see how I can edit the points at
    // this point during the calibration even?"* There was no way. A placed
    // calibration value was plain text, so the only route was Reset calibration
    // - discarding eight clicks and six numbers to change one digit.
    //
    // ⚑ Not a heatmap defect: no type could edit one. It bites hardest here
    // because the walk is twice as long and the colour key's two labelled ticks
    // are the easiest numbers in the app to get wrong.
    // ⚑ DURING the walk, which is where David was: all eight placed, nothing
    // calibrated yet, and the app asking for a value he could not change.
    await resetWorkspace('heatmap');
    const bands = { x2: '5', y2: '4' } as Record<string, string>;
    // ⚑⚑ THREE CLICKS, NOT FOUR - corrected 2026-08-17 (v2.2 audit pass 5).
    // This walked x1, x2, y1, y2 with a click each, which is the walk B12
    // REPLACED: y1 is the shared corner and arrives PRE-PLACED, so no prompt
    // ever asks for that click. It passed anyway, because x1 and y1 are the
    // same pixel in this figure - so the stray click landed on the point that
    // was already there and changed nothing.
    // ⚑ That is gate 4 exactly: *a walkthrough test may only click what a prompt
    // on screen tells it to click.* A test clicking a step the user never
    // clicks is not testing the user's walk, and it would keep passing on a
    // figure where the two corners were NOT the same pixel - right up until it
    // silently stopped meaning anything.
    await markDataAreaImage(truth.frame.x1.x, truth.frame.y2.y, truth.frame.x2.x, truth.frame.x1.y); // the card asks for the data area first (v2.7)
    for (const step of ['x1', 'x2'] as const) {
      const p = truth.frame[step];
      await clickImagePixel(p.x, p.y);
      await confirmValues(step === 'x2' ? [String(p.value), bands[step]!] : [String(p.value)]);
    }
    // The shared corner: placed already, value prefilled, confirm only.
    await confirmValue(String(truth.frame.y1.value));
    await clickImagePixel(truth.frame.y2.x, truth.frame.y2.y);
    await confirmValues([String(truth.frame.y2.value), bands['y2']!]);
    await page.waitForTimeout(200);

    // The last column's declared count, as typed.
    expect(await textOf('calib-value-x2-1')).toBe('5');
    await page.getByTestId('calib-value-x2-1').dblclick();
    await page.waitForTimeout(150);
    const box = page.getByTestId('calib-edit-x2-1');
    await box.fill('6');
    await box.press('Enter');
    await page.waitForTimeout(400);

    // Corrected in place, with the walk untouched - no Reset, no re-clicking.
    expect(await textOf('calib-value-x2-1')).toBe('6');
    // …and the correction is what the calibration then uses.
    await clickImagePixel(truth.key.from.x, truth.key.from.y);
    await clickImagePixel(truth.key.to.x, truth.key.to.y);
    for (const tick of truth.key.ticks) {
      await clickImagePixel(tick.x, tick.y);
      await confirmValue(String(tick.value));
    }
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(700);
    // ⚑ The GRID is 5 × 4, because detection measured the figure - which has
    // five columns - and a declaration does not override a measurement. What
    // the corrected value changed is what detection was CHECKED against, and
    // the shortfall it reports names the new number.
    expect(await textOf('heatmap-detect-message')).toMatch(/6 columns/);
  });

  it('B6 - selects a RANGE, a COLUMN and a ROW, the way the app selects points', async () => {
    // ⚑⚑ David, three times: *"I have no ability to edit or select multiple
    // cells"*, *"I cannot select a range of cells, or click cells on the heatmap
    // to select them"*, *"I cannot select a whole column for example."* The
    // heatmap had its own single-cell pick while the app has had Shift-click and
    // marquee multi-select for DATA POINTS since v1.2 - a parallel mechanism
    // doing less, which is this release's recurring shape.
    await resetWorkspace('heatmap');
    await calibrateHeatmap();
    await page.getByTestId('heatmap-read').click();
    await page.waitForTimeout(500);

    // One cell, as before.
    await page.getByTestId('heatmap-matrix-cell-1-1').click();
    await page.waitForTimeout(150);
    expect(await textOf('heatmap-selected-cell')).toBe('1,1');

    // Shift ADDS rather than replacing.
    await page.getByTestId('heatmap-matrix-cell-2-1').click({ modifiers: ['Shift'] });
    await page.waitForTimeout(150);
    // Two picked, so "which cell?" has no single answer and the readout says so.
    expect(await textOf('heatmap-selected-cell')).toBe('');
    expect(await textOf('heatmap-selected-count')).toMatch(/2 cells/);

    // A COLUMN header takes the whole column.
    await page.getByTestId('heatmap-col-select-3').click();
    await page.waitForTimeout(200);
    expect(await textOf('heatmap-selected-count')).toMatch(/4 cells/); // 4 rows

    // …and a ROW header the whole row.
    await page.getByTestId('heatmap-row-select-2').click();
    await page.waitForTimeout(200);
    expect(await textOf('heatmap-selected-count')).toMatch(/5 cells/); // 5 columns

    // Shift on a band that is already fully picked REMOVES it, so a second
    // Shift-click is not a no-op for half of it.
    await page.getByTestId('heatmap-row-select-2').click({ modifiers: ['Shift'] });
    await page.waitForTimeout(200);
    expect(await textOf('heatmap-selected-count')).toBe('');
  });

  it('lets ENTER walk a two-field step, without reaching for Tab', async () => {
    // ⚑⚑ David: *"when I just pressed enter, I want it to jump to the box...
    // I can press tab (do not remove that capability) but it is not as
    // intuitive."* A heatmap axis's second click asks for TWO numbers - the
    // coordinate and the band count - and Enter used to be swallowed: confirm
    // refuses while a required field is blank, so the key did nothing and the
    // only way on was Tab or the mouse.
    await resetWorkspace('heatmap');
    await markDataAreaImage(truth.frame.x1.x, truth.frame.y2.y, truth.frame.x2.x, truth.frame.x1.y); // the card asks for the data area first (v2.7)
    await clickImagePixel(truth.frame.x1.x, truth.frame.x1.y);
    await page.keyboard.type(String(truth.frame.x1.value));
    await page.keyboard.press('Enter'); // one field: Enter CONFIRMS
    await page.waitForTimeout(200);
    expect(await textOf('calibration-bar')).toMatch(/1\/8/);

    await clickImagePixel(truth.frame.x2.x, truth.frame.x2.y);
    await page.keyboard.type(String(truth.frame.x2.value));
    await page.keyboard.press('Enter'); // two fields: Enter ADVANCES
    await page.waitForTimeout(150);
    // …to the count box, which now has the focus and takes what is typed next.
    await page.keyboard.type(String(truth.grid.x.length - 1));
    expect(await page.getByTestId('data-value-input-1').inputValue()).toBe(
      String(truth.grid.x.length - 1)
    );
    await page.keyboard.press('Enter'); // last field: Enter CONFIRMS
    await page.waitForTimeout(200);
    expect(await textOf('calibration-bar')).toMatch(/2\/8/);
  });

  it('still walks the same step with TAB, which was never the problem', async () => {
    // ⚑ The companion assertion: Enter gained a job, Tab did not lose one.
    await resetWorkspace('heatmap');
    await markDataAreaImage(truth.frame.x1.x, truth.frame.y2.y, truth.frame.x2.x, truth.frame.x1.y); // the card asks for the data area first (v2.7)
    await clickImagePixel(truth.frame.x1.x, truth.frame.x1.y);
    await page.keyboard.type(String(truth.frame.x1.value));
    await page.getByTestId('confirm-data-value').click();
    await clickImagePixel(truth.frame.x2.x, truth.frame.x2.y);
    await page.keyboard.type(String(truth.frame.x2.value));
    await page.keyboard.press('Tab');
    await page.keyboard.type('5');
    expect(await page.getByTestId('data-value-input-1').inputValue()).toBe('5');
  });

  it('reports a miss instead of inventing boundaries', async () => {
    // ⚑ The DECLARATION is what detection is measured against, and it is made in
    // the walk now rather than in a box on the panel. Declaring nine columns on
    // a five-column figure is how the mismatch is reached: detection must say it
    // fell short, never relax until the count is satisfied.
    await resetWorkspace('heatmap');
    await calibrateHeatmapDeclaring('9', '4');
    await page.getByTestId('heatmap-detect').click();
    await page.waitForTimeout(200);
    expect(await textOf('heatmap-detect-message')).toMatch(/Found 4 of the 8 boundaries/);
    expect(await textOf('heatmap-detect-message')).toMatch(/by hand/);
  });
});

/**
 * ⚑⚑ HIDING EVERY MARK AT ONCE (v2.5, David 2026-09-02).
 *
 * It began as defect #4 - the heatmap divider grips sit over the figure's own
 * ticks - which David closed as a NON-defect: our mark REPLACES the figure's,
 * and the slight overlap onto the label costs nothing because OCR still reads
 * it. What he asked for instead was *"a separate button ... that can turn off/on
 * ALL marks on there at once"*, so the figure underneath can be seen whole.
 *
 * ⚑ Named for the CASES, not the mechanism (gate 2). Each `it` below is one
 * "given X, the screen shows Y" from that conversation: the marks come off, the
 * tools that cannot act SAY so (David: *"and non active buttons"*), a click
 * places nothing, panning still works, and everything comes back.
 *
 * ⚑ Gate 4 holds: every click here is on a control the screen shows, and the
 * greyed tools carry their own hover sentence naming the way out.
 */
describe('hiding every mark on the figure', () => {
  /**
   * A SMALL PATCH OF THE FIGURE, not the whole canvas - and the reason is a test
   * that would otherwise pass for the wrong reason.
   *
   * ⚠️ The canvas container has the RAIL and the calibration card sitting on top
   * of it, and the rail GREYS when the marks go. So a whole-container shot
   * differs between shown and hidden even if every mark stayed exactly where it
   * was: the assertion would be satisfied by the side effect instead of by the
   * thing it claims to test. Clipping to a patch that holds the two data points
   * and nothing else (the rail ends at x~54; the card sits far to the right)
   * makes "the marks came off" the only thing that can move these pixels.
   *
   * ⚑ The mouse is parked off the canvas first: the cursor readout renders only
   * while the pointer is over the figure, so a shot taken after a canvas click
   * carries it and one taken after a top-bar press does not.
   */
  async function figurePatch(): Promise<Buffer> {
    await page.mouse.move(4, 4);
    await page.waitForTimeout(120);
    await refreshCanvasBox();
    return await page.screenshot({
      clip: { x: canvasBox.x + 150, y: canvasBox.y + 120, width: 180, height: 130 },
    });
  }

  async function placeTwoPoints() {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await pickTool('place-point');
    await clickAt(200, 200);
    await clickAt(260, 170);
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBeGreaterThan(0);
  }

  it('takes every mark off the figure, and puts them all back', async () => {
    await placeTwoPoints();
    const withMarks = await figurePatch();

    await page.getByTestId('toggle-marks').click();
    const bare = await figurePatch();
    // The figure's own ink is untouched, so the only thing that can have changed
    // in this patch is ours.
    expect(bare.equals(withMarks)).toBe(false);

    await page.getByTestId('toggle-marks').click();
    // ⚑⚑ AND BACK EXACTLY - not merely "something is drawn again". A toggle that
    // restores an APPROXIMATION of what it removed is the drift this catches.
    expect((await figurePatch()).equals(withMarks)).toBe(true);
  });

  it('says which state it is in, on the button itself', async () => {
    await placeTwoPoints();
    const btn = page.getByTestId('toggle-marks');
    expect(await btn.getAttribute('aria-pressed')).toBe('false');
    await btn.click();
    expect(await btn.getAttribute('aria-pressed')).toBe('true');
    // The way OUT is on the control, not in anyone's head.
    expect(await btn.getAttribute('title')).toMatch(/show/i);
  });

  /**
   * ⚠️ DAVID'S OWN ADDITION, and the reason it matters: a tool that silently
   * ignores you is the invisible-precondition failure. It looks armed, you press
   * it, nothing happens, and you conclude the app ignored you.
   */
  it('greys the tools that cannot act, and each says why', async () => {
    await placeTwoPoints();
    await page.getByTestId('toggle-marks').click();
    for (const tool of ['mode-calibrate', 'mode-data-extraction', 'mode-select', 'mode-eraser', 'mode-measure']) {
      expect(await page.getByTestId(tool).isDisabled()).toBe(true);
    }
    // The sentence naming the way out rides on the wrapping span (a disabled
    // <button> suppresses its own title in Chromium - IconButton's own memo).
    const reason = await page.getByTestId('mode-data-extraction').locator('xpath=..').getAttribute('title');
    expect(reason).toMatch(/marks are hidden/i);
    expect(reason).toMatch(/show/i);

    await page.getByTestId('toggle-marks').click();
    for (const tool of ['mode-calibrate', 'mode-data-extraction', 'mode-select', 'mode-eraser', 'mode-measure']) {
      expect(await page.getByTestId(tool).isDisabled()).toBe(false);
    }
  });

  it('places nothing when the figure is clicked while the marks are hidden', async () => {
    await placeTwoPoints();
    const before = await page.getByTestId('points-table').locator('tbody tr').count();
    await page.getByTestId('toggle-marks').click();
    await clickAt(320, 220);
    await clickAt(340, 240);
    await page.waitForTimeout(150);
    // ⚑⚑ THE HALF THE HIT GRAPH DOES NOT COVER. `listening={false}` stops a
    // hidden mark being GRABBED; a press on bare stage never touches a layer's
    // hit graph at all, so without the gate in onStageMouseDown you could hide
    // every mark and go on stippling invisible points across the figure.
    expect(await page.getByTestId('points-table').locator('tbody tr').count()).toBe(before);
  });

  /**
   * ⚑⚑ THE ONE THING THAT MUST STILL WORK. Hiding the marks is how you LOOK at
   * the figure; a look mode you cannot move around in would be worse than no
   * button at all. Pan places nothing and grabs nothing, so it is not "working
   * on it" in the sense David's "inert" answer excluded.
   */
  it('H hides and shows the marks from the keyboard', async () => {
    await placeTwoPoints();
    const withMarks = await figurePatch();
    await page.keyboard.press('h');
    expect((await figurePatch()).equals(withMarks)).toBe(false);
    await page.keyboard.press('h');
    expect((await figurePatch()).equals(withMarks)).toBe(true);
  });

  /**
   * ⚠️⚑⚑ THE THIRD DOOR. The rail greys and the stage ignores presses, but the
   * key handler is wired straight to the window - so the arrows went on nudging
   * a point nobody can see. Silent data mutation is worse than the visible half.
   */
  it('the arrow keys cannot move a point you cannot see', async () => {
    await placeTwoPoints();
    const before = await textOf('data-value-x-1');
    await page.getByTestId('toggle-marks').click();
    for (let i = 0; i < 8; i++) await page.keyboard.press('ArrowRight');
    await page.waitForTimeout(150);
    await page.getByTestId('toggle-marks').click();
    expect(await textOf('data-value-x-1')).toBe(before);
  });

  it('still lets you pan, because looking is the point', async () => {
    await placeTwoPoints();
    await page.getByTestId('toggle-marks').click();
    const [ox, oy] = await viewOffset();
    await dragMarker(300, 300, 360, 340);
    await page.waitForTimeout(100);
    const [nx, ny] = await viewOffset();
    expect(nx !== ox || ny !== oy).toBe(true);
  });
});


/**
 * ⚑⚑ THE SPAN CHART'S OWN CAPTURE (v2.5).
 *
 * Split out of Bar, it inherited the walk and the record and was left without
 * the two declarations that make the gesture work: `capturesAsBox` (its two
 * points are OPPOSITE CORNERS) and `outputPanel` (its readings are filed under
 * categories). Measured before it was fixed: a corner-to-corner drag on a Span
 * chart recorded NOTHING - zero rows - while the tips bar told the user to make
 * exactly that gesture, and the session was already computing a category table
 * nothing rendered.
 *
 * ⚑ Every click below is one the screen asks for: the calibration steps by name,
 * then the drag the tips bar describes.
 */
describe('Workspace: Span chart capture (v2.5)', () => {
  async function calibrateSpan() {
    await resetWorkspace('span');
    await markDataArea(100, 100, 500, 400);
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    await clickCategoryTicks([100, 400], [500, 400], 4);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    // ⚑ Calibrate picks no tool since v2.7 (David, 2026-11-01); the callers place points next, so the helper
    // does what that user does next.
    await pickTool('place-point');
  }

  it('records a span from ONE drag, corner to opposite corner - the gesture the tips bar names', async () => {
    await calibrateSpan();
    expect(await textOf('tips-bar')).toMatch(/opposite corner/i);
    // Value axis: 0 at y=400, 10 at y=100, so 30 px to the unit. This span runs
    // 3.33 (y=300) to 5.00 (y=250).
    await dragMarker(150, 300, 150, 250);
    // ⚑ Filed under its CATEGORY, in the same table a bar chart uses - one row
    // per category, `Min` and `Max` under the series name.
    expect(await textOf('bar-cell-0-0')).toMatch(/3\.3/);
    expect(await textOf('bar-cell-0-0-max')).toMatch(/5/);
  }, 60000);

  it('⚑ and neither end is a baseline, so nothing is ever unreadable here', async () => {
    await calibrateSpan();
    await dragMarker(150, 300, 150, 250);
    expect(await page.getByTestId('bar-unreadable').count()).toBe(0);
  }, 60000);

  /**
   * ⚑⚑ ERROR ON EACH END, PROVEN AT THE GESTURE.
   *
   * "A span carries error on each end, because error hangs off a VALUE" is the
   * v2.5 headline, and it was proven at the model only: `endColumnOrder` has
   * unit tests, and no e2e had ever dragged an error cap onto anything but an
   * XY datum. The audit's own summary of it - proven at the model, unproven at
   * the gesture - is [[feedback_a_harness_only_tests_me]] in one line, and a
   * capture workflow is exactly where this project's instruments are thinnest.
   *
   * ⚑ Gate 4: every step reads the prompt before it clicks.
   */
  it('⚑⚑ carries error on EACH end, and each end’s error sits with its own value', async () => {
    await calibrateSpan();
    await dragMarker(150, 300, 150, 250); // 3.33 .. 5.00

    await page.getByTestId('mode-error-bars').click();
    // The tool names the gesture before it is made - a drag FROM the reading it
    // belongs to, which is what makes an end's error that end's.
    expect(await textOf('tips-bar')).toMatch(/drag from a .* out to its error cap/i);
    await page.getByTestId('error-base-name').fill('SD');

    // ⚠️ THE UPPER END FIRST, DELIBERATELY. The columns are named for the
    // REPORTED value - `Min` and `Max` - not for the corner that was clicked,
    // so capturing in the other order is what would cross them: `Min` carrying
    // one corner's value beside the other corner's uncertainty, every number
    // plausible and nothing on screen saying which pair belonged together.
    await dragMarker(150, 250, 150, 235); // off the MAX end, 5.00 -> 5.50
    await dragMarker(150, 300, 150, 285); // off the MIN end, 3.33 -> 3.83

    const table = (await textOf('points-table')) ?? '';
    // Each end names its own error columns, so the table says which is which.
    expect(table, `the table does not name both ends' error: ${table}`).toMatch(/Min SD upper/);
    expect(table).toMatch(/Max SD upper/);

    // ⚑⚑ AND THE PAIRING IS THE POINT. Read each error column's value against
    // the end it is named for: half a unit off each, so a crossed pairing shows
    // up as the wrong end's number rather than as a missing one.
    const headings = (await page.getByTestId('points-table').locator('thead th').allInnerTexts()).map(
      (h) => h.trim()
    );
    const cells = (
      await page.getByTestId('points-table').locator('tbody tr').nth(0).locator('td').allInnerTexts()
    ).map((c) => c.replace('✕', '').trim());
    const under = (heading: string): number => {
      const at = headings.findIndex((h) => h === heading);
      expect(at, `no ${heading} column in ${JSON.stringify(headings)}`).toBeGreaterThan(-1);
      return Number(cells[at - (headings.length - cells.length)]);
    };
    expect(under('Min SD upper'), 'the MIN end’s cap').toBeCloseTo(3.83, 1);
    expect(under('Max SD upper'), 'the MAX end’s cap').toBeCloseTo(5.5, 1);
  }, 60000);
});

/**
 * ⚑⚑⚑ A STACKED CHART'S VALUE IS A HEIGHT, AND THE SEGMENTS ARE CONNECTED.
 *
 * David met the alternative driving a stacked figure: typing 7 into a segment's
 * `Value` recorded 5.02, because the editor moved the far corner to the ABSOLUTE
 * 7 while the column showed a height, and then marked the 5.02 as his own
 * reading. That is the defect this type exists to remove.
 *
 * ⚑ Driven through the real table rather than the model, because the model half
 * is covered in engine/__tests__/stackedChart.test.ts and what only an e2e can
 * show is that the CELL a user double-clicks reaches `setStackedHeight` and not
 * the generic "move this point to this axis value" path.
 */
describe('Workspace: a stacked bar chart', () => {
  it('⚑⚑ typing a height records that height, and the segment above keeps its value', async () => {
    await resetWorkspace('stacked');
    await markDataArea(100, 100, 500, 400); // the card asks for the data area first (v2.7)
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    await clickCategoryTicks([100, 400], [500, 400], 2);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);

    // 30px per unit: y=400 is 0, y=100 is 10.
    const yFor = (v: number) => 400 - v * 30;
    // Series 1, standing on the baseline, two tall.
    await pickTool('place-point'); // Calibrate picks no tool (David, 2026-11-01)
    // x 230, inside the first category: at x 150 the clicks land on the Data extraction card's Auto-extract button
    await clickAt(230, yFor(0));
    await clickAt(230, yFor(2));
    // Series 2, on top of it, three tall.
    await addSeries();
    await page.waitForTimeout(120);
    await clickAt(230, yFor(2));
    await clickAt(230, yFor(5));

    // ⚑ Two value columns, so the ids are `...-C` for Base and `...-C-max` for
    // Value - the same pair a Span's two ends use.
    expect(await textOf('bar-cell-1-0'), 'the base is derived from the segment below').toMatch(/2/);
    expect(await textOf('bar-cell-1-0-max'), 'and the height is three').toMatch(/3/);

    // Type a HEIGHT of 6 into series 2's Value - column 1, the second slot.
    await page.getByTestId('bar-value-1-0-1').dblclick();
    await page.getByTestId('bar-edit-1-0-1').fill('6');
    await page.keyboard.press('Enter');
    await page.waitForTimeout(250);

    // ⚑ SIX, not eight. Through the old path this recorded base + typed as an
    // absolute, so a segment based at 2 reported 4.
    await expect.poll(() => textOf('bar-cell-1-0-max'), { timeout: 8000 }).toMatch(/6/);
    // And the one below is untouched.
    expect(await textOf('bar-cell-0-0-max')).toMatch(/2/);
  });
});

describe('Workspace: a contour line carries a level (v2.6)', () => {
  // Gate 4: every step below is one the screen asks for. The calibration walk
  // is XY's, prompt for prompt; the level field is labelled "Level" and says
  // "not set" until something is typed.
  async function levelText(): Promise<string> {
    return page.getByTestId('series-level').inputValue();
  }

  it('C1 a typed level is kept per line, a word is refused at the field, and XY has no level at all', async () => {
    await resetWorkspace('xy');
    expect(await page.getByTestId('series-level').count(), 'an XY series has no level').toBe(0);

    await resetWorkspace('contour');
    await calibrateXYStandard();
    expect(await textOf('calibrated-status')).toMatch(/Calibrated/);
    await clickAt(150, 200);
    await clickAt(250, 180);
    await clickAt(350, 210);

    const field = page.getByTestId('series-level');
    expect(await field.getAttribute('placeholder')).toBe('not set');

    await field.fill('lots');
    await field.press('Enter');
    await expect.poll(() => textOf('series-level-error'), { timeout: 5000 }).toMatch(/not a number/i);

    await page.getByTestId('series-level').fill('0.4');
    await page.getByTestId('series-level').press('Enter');
    await expect.poll(() => page.getByTestId('series-level-error').count(), { timeout: 5000 }).toBe(0);
    expect(await levelText()).toBe('0.4');

    // A second line starts with no level; the first keeps its own.
    await addSeries();
    await page.waitForTimeout(150);
    expect(await levelText(), 'a new line has no level until one is typed').toBe('');
    await page.getByTestId('series-select').selectOption('0');
    await page.waitForTimeout(150);
    expect(await levelText()).toBe('0.4');
  });
});

describe('Workspace: Find lines, first version (v2.6)', () => {
  // Gate 4: every step is one the screen names. The example is in Help; the
  // calibration walk is the one its prompts ask for, aimed through the view at
  // the axis positions the example's own truth file states; Find lines, its
  // colour field, Cut and "Join with" are labelled controls.
  const truth = JSON.parse(fs.readFileSync(path.join(__dirname, '..', '..', 'samples', 'contour-potential-energy.truth.json'), 'utf8')) as {
    calibration: { anchors: Record<'x1' | 'x2' | 'y1' | 'y2', { px: number; py: number; value: number }> };
    series: { points: { x: number; y: number }[] }[];
  };
  async function imageToLocal(x: number, y: number): Promise<{ lx: number; ly: number }> {
    const text = (await page.getByTestId('view-state').textContent()) ?? '';
    const m = /scale: ([\d.]+), offset: \(([-\d.]+), ([-\d.]+)\)/.exec(text);
    if (!m) throw new Error(`could not read the view state: ${text}`);
    const scale = Number(m[1]);
    return { lx: Number(m[2]) + x * scale, ly: Number(m[3]) + y * scale };
  }
  async function clickImagePixel(x: number, y: number) {
    const { lx, ly } = await imageToLocal(x, y);
    await clickAt(lx, ly);
  }
  const seriesCount = () => page.getByTestId('series-select').locator('option').count();

  // v2.7: the vector fixtures (engine/__tests__/fixtures/vector/make_lines.py).
  // The app renders their 288 x 216 pt page at 6x (pdfRender: 3000 px target, capped at 6).
  const VFIX = path.join(__dirname, '..', '..', 'engine', '__tests__', 'fixtures', 'vector');
  const vTruth = (name: string) => JSON.parse(fs.readFileSync(path.join(VFIX, name + '.truth.json'), 'utf8')) as { box: number[]; lines: { points: [number, number][] }[] };
  const vImg = (p: readonly number[]) => [p[0]! * 6, (216 - p[1]!) * 6] as const;
  // ⚑ The text reader is made slow on purpose, in the main process as the file dialog is stubbed: on a fast machine
  // a warm read finishes inside the quarter second the ring waits for, and the test must not depend on the machine.
  // The app's own handler is kept and wrapped, and put back afterwards (ms 0).
  /**
   * Slows an IPC channel by `ms`, or answers it with `answer` instead of running it; `slowChannel(channel, 0)` puts
   * the real handler back. The handler is wrapped where it is registered, because the main process is "electron"
   * and has no `require` to reach the module.
   */
  const slowChannel = async (channel: string, ms: number, answer?: unknown) => app.evaluate(({ ipcMain }, [ch, delay, ans]) => {
    type Handler = (e: unknown, ...args: unknown[]) => Promise<unknown>;
    const keep = globalThis as unknown as { ptRealHandlers?: Map<string, Handler> };
    keep.ptRealHandlers ??= new Map();
    if (!keep.ptRealHandlers.has(ch as string)) {
      keep.ptRealHandlers.set(ch as string, (ipcMain as unknown as { _invokeHandlers: Map<string, Handler> })._invokeHandlers.get(ch as string)!);
    }
    const real = keep.ptRealHandlers.get(ch as string)!;
    ipcMain.removeHandler(ch as string);
    ipcMain.handle(ch as string, delay || ans !== undefined ? async (e, ...args) => {
      if (delay) await new Promise((r) => setTimeout(r, delay as number));
      return ans !== undefined ? ans : real(e, ...args);
    } : real);
  }, [channel, ms, answer] as const);
  /** The bar chart picture (bars-grouped.png, 2 px per point, y down), captured and calibrated as the prompts ask. */
  async function openBarsPicture() {
    const t = vTruth('bars-grouped') as unknown as { box: number[]; value: [number, number][]; category: { from: [number, number]; to: [number, number]; count: number }; legend: { box: number[] } };
    const H = 432, k = 2;
    const px = (p: readonly number[]): [number, number] => [p[0]! * k, H - p[1]! * k];
    try {
      await app.evaluate(({ dialog }, f) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
      }, path.join(VFIX, 'bars-grouped.png'));
      await page.getByTestId('open-image-button').click();
      await waitForImageFitted();
    } finally {
      await app.evaluate(({ dialog }, f) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
      }, SAMPLE_IMAGE);
    }
    await page.getByTestId('axes-type-trigger').click();
    await page.getByTestId('axes-option-bar').click();
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(150);
    const p1 = px([t.box[0]!, t.value[0]![1]]), p2 = px([t.box[0]!, t.value[1]![1]]);
    const tl = px([t.box[0]!, t.box[3]!]), br = px([t.box[2]!, t.box[1]!]);
    await markDataAreaImage(tl[0], tl[1], br[0], br[1]); // the plot box, which the card asks for first (v2.7)
    await clickImagePixel(p1[0], p1[1]);
    await confirmValue('0');
    await clickImagePixel(p2[0], p2[1]);
    await confirmValue(String(t.value[1]![0]));
    // the category axis: its first and last category's tick marks (the generator gives the outer edges), then the count
    const tick = (end: 0 | 1) => {
      const [a, b] = end === 0 ? [t.category.from, t.category.to] : [t.category.to, t.category.from];
      const k = 1 / (2 * t.category.count);
      return px([a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]);
    };
    const c1 = tick(0);
    await clickImagePixel(c1[0], c1[1]);
    const cn = tick(1);
    await clickImagePixel(cn[0], cn[1]);
    await confirmValue(String(t.category.count));
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    // the legend's box in the image's own pixels
    const [lx0, ly0, lx1, ly1] = t.legend.box as [number, number, number, number];
    const [ax, ay] = px([lx0, ly1]);
    const [bx, by] = px([lx1, ly0]);
    return { legend: { x0: ax, y0: ay, x1: bx, y1: by } };
  }
  const recorded = async (): Promise<{ x: number; y: number; width: number; height: number; kind?: string }[]> =>
    JSON.parse((await page.getByTestId('masked-areas').getAttribute('data-rects')) ?? '[]');
  /** Open a fixture PDF, capture it, calibrate on its plot box's corners as the prompts ask, and open Find lines. */
  async function openDrawnFigure(name: string, boxFrom = name) {
    try {
      await app.evaluate(({ dialog }, f) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
      }, path.join(VFIX, name + '.pdf'));
      await page.getByTestId('open-image-button').click();
      await waitForImageFitted();
    } finally {
      await app.evaluate(({ dialog }, f) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
      }, SAMPLE_IMAGE);
    }
    await page.getByTestId('axes-type-trigger').click();
    await page.getByTestId('axes-option-xy').click();
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(150);
    const [bx0, by0, bx1, by1] = vTruth(boxFrom).box as [number, number, number, number];
    const o = vImg([bx0, by0]), xr = vImg([bx1, by0]), yt = vImg([bx0, by1]);
    await markDataAreaImage(yt[0], yt[1], xr[0], xr[1]); // the plot box, which the card asks for first (v2.7)
    await clickImagePixel(o[0], o[1]);
    await confirmValue('0');
    await clickImagePixel(xr[0], xr[1]);
    await confirmValue('10');
    await confirmValue('0');
    await clickImagePixel(yt[0], yt[1]);
    await confirmValue('10');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    await pickTool('find-lines');
  }

  it('V12, V12a, V13: on a drawn PDF figure Find lines reads the drawing and says so; on a picture it reads pixels', async () => {
    const truth = vTruth('lines-cross');
    const img = vImg;
    const openAndCalibrate = (name: string) => openDrawnFigure(name, 'lines-cross');
    const L0 = truth.lines[0]!.points;
    const onLine0 = img(L0[Math.floor(L0.length * 0.3)]!);

    // V12: the drawing, three whole lines, and the summary says where it read them
    await openAndCalibrate('lines-cross');
    await page.getByTestId('color-trace-eyedropper').click();
    await clickImagePixel(onLine0[0], onLine0[1]);
    await page.getByTestId('find-lines-run').click();
    await expect.poll(() => textOf('find-lines-summary').catch(() => ''), { timeout: 30000 }).toMatch(/^Read from the figure’s drawing: 3 lines found, 0 gaps bridged/);
    expect(await seriesCount()).toBe(3);

    // V13: Find this line takes the drawn line under the click, and only it.
    // The summary says Undo removes the whole result; then one line is asked for.
    await page.getByTestId('undo').click();
    await expect.poll(seriesCount, { timeout: 5000 }).toBe(1);
    await page.getByTestId('find-lines-one').click();
    await clickImagePixel(onLine0[0], onLine0[1]);
    await expect.poll(() => textOf('find-lines-summary').catch(() => ''), { timeout: 30000 }).toMatch(/^Read from the figure’s drawing: Found the line you clicked/);
    const firstSeries = (await page.getByTestId('series-select').locator('option').allTextContents()).join(' | ');
    expect(firstSeries).toMatch(/\(80\)/); // the whole clicked line, all 80 of its drawn points

    // V12a: a picture inside a PDF is read from its pixels, as always
    await openAndCalibrate('lines-picture');
    await page.getByTestId('color-trace-eyedropper').click();
    await clickImagePixel(onLine0[0], onLine0[1]);
    await page.getByTestId('find-lines-run').click();
    await expect.poll(() => textOf('find-lines-summary').catch(() => ''), { timeout: 60000 }).not.toBe('');
    expect(await textOf('find-lines-summary')).not.toMatch(/drawing/);
  }, 180000);

  it('V14: a drawn line with markers on it is listed under Places to check, naming the reader that takes the markers', async () => {
    await openDrawnFigure('lines-smoothed');
    const L = vTruth('lines-smoothed').lines[0]!.points;
    const p = vImg(L[25]!); // between two markers, on the line
    await page.getByTestId('color-trace-eyedropper').click();
    await clickImagePixel(p[0], p[1]);
    await page.getByTestId('find-lines-run').click();
    await expect.poll(() => textOf('find-lines-summary').catch(() => ''), { timeout: 30000 }).toMatch(/^Read from the figure’s drawing: 1 line found.*1 place to check/);
    expect(await textOf('places-to-check')).toMatch(/Series 1 has 101 corners and 6 markers on it: the markers may be the data\. To take them as their own series, use Colour trace with Scattered points on their colour\./);
    // the reader it names is right there in the card
    expect(await page.getByTestId('extract-tool-color-trace').count()).toBe(1);
  }, 120000);

  it('V15: By colour, Scattered points, on a drawn figure places one point per marker, read from the drawing', async () => {
    await openDrawnFigure('markers-scatter');
    const red = vTruth('markers-scatter').lines[0]!.points;
    // the middle red marker from left to right: clear of the legend in the upper right, and of the Data extraction
    // card on the left (v2.7), which covers the leftmost one at this window size
    const byX = [...red].sort((a, b) => a[0] - b[0]);
    const p = vImg(byX[Math.floor(byX.length / 2)]!);
    // the card's own Colour trace, its eyedropper, then Trace (points on XY)
    await page.getByTestId('extract-tool-color-trace').click();
    await page.getByTestId('color-trace-eyedropper').click();
    await clickImagePixel(p[0], p[1]);
    await page.getByTestId('color-trace-run').click();
    // 25 red markers drawn, plus the legend's one sample (no mask set): 26
    await expect.poll(() => textOf('color-trace-info').catch(() => ''), { timeout: 10000 }).toBe('Read from the figure’s drawing: placed 26 points (one per marker).');
  }, 120000);

  it('E1, E2: error bars in a series\' colour are not read, never pass as data, and the screen says they are there', async () => {
    await openDrawnFigure('lines-errorbars');
    const L = vTruth('lines-errorbars').lines[0]!.points;
    // half way between the first two points, on the line
    const p = vImg([(L[0]![0] + L[1]![0]) / 2, (L[0]![1] + L[1]![1]) / 2]);
    await page.getByTestId('color-trace-eyedropper').click();
    await clickImagePixel(p[0], p[1]);
    await page.getByTestId('find-lines-run').click();
    // E1: the line and the dashed reference line, no line for any of the 6 bars
    await expect.poll(() => textOf('find-lines-summary').catch(() => ''), { timeout: 30000 }).toMatch(/^Read from the figure’s drawing: 2 lines found/);
    expect(await textOf('places-to-check')).toMatch(/6 error bars in this colour are not read: they are not data\. To capture them, use Error bars \(add to a traced series\)\./);
    // the tool it names is on the rail
    expect(await page.getByTestId('mode-error-bars').count()).toBe(1);

    // E2: Scattered points on the same colour reads the 6 markers, and says the bars are not read
    await page.getByTestId('undo').click();
    const m = vImg(L[0]!);
    await page.getByTestId('extract-tool-color-trace').click();
    await page.getByTestId('color-trace-eyedropper').click();
    await clickImagePixel(m[0], m[1]);
    await page.getByTestId('color-trace-run').click();
    await expect.poll(() => textOf('color-trace-info').catch(() => ''), { timeout: 10000 }).toBe('Read from the figure’s drawing: placed 6 points (one per marker). 6 error bars in this colour are not read: they are not data. To capture them, use Error bars (add to a traced series).');
  }, 120000);

  it('V18: on a drawn bar chart, By colour reads each bar from its drawn rectangle, without asking the detector; a bar off the baseline is said by the bar table', async () => {
    const t = vTruth('bars-floating') as unknown as { box: number[]; value: [number, number][]; category: { from: [number, number]; to: [number, number]; count: number }; series: { colour: number[]; heights: number[] }[] };
    try {
      await app.evaluate(({ dialog }, f) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
      }, path.join(VFIX, 'bars-floating.pdf'));
      await page.getByTestId('open-image-button').click();
      await waitForImageFitted();
    } finally {
      await app.evaluate(({ dialog }, f) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
      }, SAMPLE_IMAGE);
    }
    await page.getByTestId('axes-type-trigger').click();
    await page.getByTestId('axes-option-bar').click();
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(150);
    // the walk as its prompts ask: P1 a known bar value (0, where the bars stand), P2 another
    const bx0 = t.box[0]!;
    const p1 = vImg([bx0, t.value[0]![1]]), p2 = vImg([bx0, t.value[1]![1]]);
    const boxTl = vImg([t.box[0]!, t.box[3]!]), boxBr = vImg([t.box[2]!, t.box[1]!]);
    await markDataAreaImage(boxTl[0], boxTl[1], boxBr[0], boxBr[1]); // the plot box, which the card asks for first (v2.7)
    await clickImagePixel(p1[0], p1[1]);
    await confirmValue('0');
    await clickImagePixel(p2[0], p2[1]);
    await confirmValue(String(t.value[1]![0]));
    // the category axis: its first and last category's tick marks (the generator gives the outer edges), then the count
    const tick = (end: 0 | 1) => {
      const [a, b] = end === 0 ? [t.category.from, t.category.to] : [t.category.to, t.category.from];
      const k = 1 / (2 * t.category.count);
      return vImg([a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]);
    };
    expect(await textOf('tips-bar')).toMatch(/FIRST category's tick mark meets the axis line/);
    const c1 = tick(0);
    await clickImagePixel(c1[0], c1[1]);
    expect(await textOf('tips-bar')).toMatch(/LAST category's tick mark meets the axis line/);
    const cn = tick(1);
    await clickImagePixel(cn[0], cn[1]);
    await confirmValue(String(t.category.count));
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    // By colour, its eyedropper on the first bar, then Trace
    await pickTool('color-trace');
    await page.getByTestId('color-trace-eyedropper').click();
    const span = t.category.to[0] - t.category.from[0];
    const onBar = vImg([t.category.from[0] + span / 6, (t.value[0]![1] + (t.value[0]![1] + (t.value[1]![1] - t.value[0]![1]) * (t.series[0]!.heights[0]! / t.value[1]![0]))) / 2]);
    await clickImagePixel(onBar[0], onBar[1]);
    // ⚑ the detector is not asked on a drawn figure ("Bars seen whole by the detector"; the code review of
    // 2026-11-06): held for a minute here, the drawing's bars still come at once
    await slowChannel('figdet:detect', 60000);
    try {
      await page.getByTestId('color-trace-run').click();
      await expect.poll(() => textOf('color-trace-info').catch(() => ''), { timeout: 10000 }).toBe('Read from the figure’s drawing: placed 3 bars (one per drawn rectangle).');
    } finally {
      await slowChannel('figdet:detect', 0);
    }
    // each bar's value is its far end from the common origin (the bar model's
    // rule): the floating bar, drawn 1.5 to 5.25, reads 5.25 and is said below
    const tops = [t.series[0]!.heights[0]!, 1.5 + t.series[0]!.heights[1]!, t.series[0]!.heights[2]!];
    for (let i = 0; i < 3; i++) {
      // to 0.05 (1% of this axis): the calibration here is clicked to whole
      // screen pixels; with exact calibration the heights are exact to 2 decimals
      // (engine/__tests__/barsFromDrawing.test.ts)
      expect(Number((await textOf(`tuple-derived-${i}`)).replace(/[^0-9.eE+-]/g, ''))).toBeCloseTo(tops[i]!, 1);
    }
    expect(await textOf('bar-off-baseline')).toMatch(/^1 bar .* does not reach the baseline/);
  }, 120000);


  it('Mark legend records the legend as a rectangle over the figure, and its corners move only while the card is open', async () => {
    const { legend } = await openBarsPicture();
    await page.keyboard.press('3');
    await page.getByTestId('legend-card').waitFor({ state: 'visible' });
    expect(await textOf('tips-bar')).toMatch(/^💡Legend - Mark legend/);
    await page.getByTestId('legend-mark').click();
    expect(await textOf('tips-bar')).toMatch(/Mark the legend: drag a box/);
    const from = await imageToLocal(legend.x0 - 6, legend.y0 - 6);
    const to = await imageToLocal(legend.x1 + 6, legend.y1 + 6);
    await dragMarker(from.lx, from.ly, to.lx, to.ly);
    await expect.poll(async () => (await recorded()).filter((r) => r.kind === 'legend').length).toBe(1);
    const marked = (await recorded()).find((r) => r.kind === 'legend')!;
    // nothing read from it is shown: the card is its three buttons and nothing else
    expect(await page.getByTestId('legend-card').locator('button').allInnerTexts()).toEqual(['Auto detect legend', 'Mark legend', 'Mask an area']);
    expect((await textOf('legend-card')).replace('Auto detect legendMark legendMask an area', '')).toBe('Legend');

    // the bottom-right corner, dragged out by 20 image pixels while the card is open
    const corner = await imageToLocal(marked.x + marked.width, marked.y + marked.height);
    await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
    await dragMarker(corner.lx, corner.ly, corner.lx + 20, corner.ly + 20);
    await expect.poll(async () => (await recorded()).find((r) => r.kind === 'legend')!.width).toBeGreaterThan(marked.width + 10);
    const moved = (await recorded()).find((r) => r.kind === 'legend')!;
    expect([moved.x, moved.y]).toEqual([marked.x, marked.y]);

    // with the card folded, the corner is no grip: the same drag leaves the legend as it is
    await page.keyboard.press('3');
    expect(await page.getByTestId('legend-card').count()).toBe(0);
    const corner2 = await imageToLocal(moved.x + moved.width, moved.y + moved.height);
    await dragMarker(corner2.lx, corner2.ly, corner2.lx + 20, corner2.ly + 20);
    expect((await recorded()).find((r) => r.kind === 'legend')).toEqual(moved);
  }, 120000);

  it('Auto detect legend finds the legend of a picture and records it exactly as a marked one', async () => {
    const { legend } = await openBarsPicture();
    await page.getByTestId('mode-legend').click();
    await page.getByTestId('legend-auto-detect').click();
    await expect.poll(async () => (await recorded()).filter((r) => r.kind === 'legend').length, { timeout: 60000 }).toBe(1);
    const found = (await recorded()).find((r) => r.kind === 'legend')!;
    // ⚑ It is the legend: inside the legend's frame (the detector's box is the legend's contents, a few pixels in
    // from the frame line), and covering at least half of it. Recorded as measured, not padded by a guess; the
    // corners are there to adjust it.
    const within = 3;
    expect(found.x, JSON.stringify({ found, legend })).toBeGreaterThanOrEqual(legend.x0 - within);
    expect(found.y).toBeGreaterThanOrEqual(legend.y0 - within);
    expect(found.x + found.width).toBeLessThanOrEqual(legend.x1 + within);
    expect(found.y + found.height).toBeLessThanOrEqual(legend.y1 + within);
    expect(found.width * found.height).toBeGreaterThan(0.5 * (legend.x1 - legend.x0) * (legend.y1 - legend.y0));
    expect(await page.getByTestId('tips-bar-warning').count()).toBe(0);
  }, 120000);

  it('Auto detect legend that finds nothing says so in the bottom bar, with the warning triangle', async () => {
    await openBarsPicture();
    await slowChannel('figdet:detect', 0, { detections: [] });
    try {
      await page.getByTestId('mode-legend').click();
      await page.getByTestId('legend-auto-detect').click();
      await expect.poll(() => textOf('tips-bar'), { timeout: 10000 }).toMatch(/No legend could be found on this figure/);
      expect(await page.getByTestId('tips-bar-warning').count()).toBe(1);
      expect((await recorded()).filter((r) => r.kind === 'legend')).toEqual([]);
    } finally {
      await slowChannel('figdet:detect', 0);
    }
  }, 120000);

  /** A drawn line chart, calibrated as the prompts ask, its legend marked with the Legend card from its truth box,
   * then [Auto-extract all series] on the Data extraction card. Returns what the card says, one line per series. */
  async function autoExtractDrawn(name: string, first?: () => Promise<void>): Promise<string[]> {
    await openDrawnFigure(name);
    if (first) await first();
    const [lx0, ly0, lx1, ly1] = (vTruth(name) as unknown as { legend_box: [number, number, number, number] }).legend_box;
    await page.getByTestId('mode-legend').click();
    await page.getByTestId('legend-mark').click();
    const from = await imageToLocal(...(vImg([lx0 - 3, ly1 + 3]) as [number, number]));
    const to = await imageToLocal(...(vImg([lx1 + 3, ly0 - 3]) as [number, number]));
    await dragMarker(from.lx, from.ly, to.lx, to.ly);
    await page.getByTestId('mode-data-extraction').click();
    await page.getByTestId('auto-extract-all').click();
    await page.getByTestId('auto-extract-said').waitFor({ timeout: 60000 });
    return page.getByTestId('auto-extract-said').locator('[data-testid^="auto-extract-said-"]').allInnerTexts();
  }

  it('Auto-extract all series on a line chart in two colours: each legend line names its series, Find lines reads each into it, one Undo takes it all back', async () => {
    const said = await autoExtractDrawn('lines-legend-colour');
    // one short line per series, then the places and the undo said once (David, 2026-11-02)
    expect(said).toHaveLength(3);
    expect(said[0]).toMatch(/^Control: 1 line, 80 points$/);
    expect(said[1]).toMatch(/^Treated: 1 line, 80 points$/);
    expect(said[2]).toMatch(/^(Places to check are listed on the right\. )?Undo takes the whole read back\.$/);
    const series = await page.getByTestId('series-select').locator('option').allTextContents();
    expect(series).toEqual(['Control (80)', 'Treated (80)']);
    // ⚑ one run, one undo step
    await page.getByTestId('undo').click();
    expect(await page.getByTestId('series-select').locator('option').allTextContents()).toEqual(['Series 1 (0)']);
    // pressed again, each goes back into the series of its name: never a second copy
    await page.getByTestId('redo').click();
    await page.getByTestId('auto-extract-all').click();
    await expect.poll(async () => (await page.getByTestId('series-select').locator('option').allTextContents()).join(' | '), { timeout: 60000 }).toBe('Control (80) | Treated (80)');
  }, 180000);

  // ⚑ The walk notes, "Series told apart by their line style": two SOLID series in one ink cannot be told apart by
  // style either, so the read is as before, and the reason is a place to check, not a sentence on the card.
  it('Auto-extract all series, two solid series in ONE ink: the colour is read once into the first, and the second is not read, with the reason in Places to check', async () => {
    const said = await autoExtractDrawn('lines-legend');
    expect(said[0]).toMatch(/^series 1: 2 lines, 160 points$/);
    expect(said[1]).toBe('series 2: not read, see Places to check');
    expect(await textOf('places-to-check')).toMatch(/series 2: the same colour and the same line style as series 1, so neither can tell them apart/);
    const series = await page.getByTestId('series-select').locator('option').allTextContents();
    // the two drawn lines, once each
    expect(series.filter((t) => /\(80\)/.test(t))).toHaveLength(2);
  }, 180000);

  it('Auto-extract all series pressed twice: a colour read as two lines comes back as the same two series, never a third', async () => {
    await autoExtractDrawn('lines-legend');
    const once = await page.getByTestId('series-select').locator('option').allTextContents();
    expect(once.filter((t) => /\(80\)/.test(t))).toEqual(['series 1 (80)', 'series 1 2 (80)']);
    await page.getByTestId('auto-extract-all').click();
    await page.getByTestId('auto-extract-said').waitFor({ timeout: 60000 });
    await expect.poll(async () => (await page.getByTestId('series-select').locator('option').allTextContents()).join(' | '), { timeout: 60000 }).toBe(once.join(' | '));
  }, 180000);

  it('Auto-extract all series after a Find lines press: the lines found before are replaced, and every line found now is named after its legend entry', async () => {
    await autoExtractDrawn('lines-legend', async () => {
      // the lines found by hand first, as the card's Find lines finds them
      const L0 = vTruth('lines-legend').lines[0]!.points;
      const p = vImg(L0[Math.floor(L0.length * 0.5)]!);
      await page.getByTestId('color-trace-eyedropper').click();
      await clickImagePixel(p[0], p[1]);
      await page.getByTestId('find-lines-run').click();
      // the legend is not marked yet, so its two sample lines are found too
      await expect.poll(() => textOf('find-lines-summary').catch(() => ''), { timeout: 30000 }).toMatch(/4 lines found/);
    });
    const series = await page.getByTestId('series-select').locator('option').allTextContents();
    expect(series.filter((t) => /\(80\)/.test(t))).toEqual(['series 1 (80)', 'series 1 2 (80)']);
  }, 180000);

  it('a series name refused on the Data extraction card is said on the card, where it was typed', async () => {
    await openDrawnFigure('lines-legend');
    await page.getByTestId('add-series').click();
    const field = page.getByTestId('extract-series-name');
    await field.fill('Series 1');
    await field.press('Enter');
    await expect.poll(() => textOf('extract-series-name-error').catch(() => ''), { timeout: 5000 }).toMatch(/Kept the previous name\.$/);
  }, 120000);

  // ⚑ docs/v2.7-workflow-walk.md, "Auto-extract on a bar chart with no legend" (David, 2026-11-06): a single-series
  // bar chart has no legend, and Auto-extract asked for one while Colour trace read all six bars
  it('Auto-extract all series on a bar chart with no legend: its bars are read into Series 1', async () => {
    try {
      await app.evaluate(({ dialog }, f) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
      }, path.join(__dirname, '../../samples/bar-tensile-strength.png'));
      await page.getByTestId('open-image-button').click();
      await waitForImageFitted();
    } finally {
      await app.evaluate(({ dialog }, f) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
      }, SAMPLE_IMAGE);
    }
    await page.getByTestId('axes-type-trigger').click();
    await page.getByTestId('axes-option-bar').click();
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(150);
    await markDataAreaImage(77.53, 39.33, 874.05, 660.28); // the plot box, which the card asks for first (v2.7)
    await clickImagePixel(77.53, 660.28);
    await confirmValue('0');
    await clickImagePixel(77.53, 39.33);
    await confirmValue('450');
    await clickImagePixel(154.0, 660.28); // the first and last category's tick marks
    await clickImagePixel(809.0, 660.28);
    await confirmValue('6');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    await page.getByTestId('mode-data-extraction').click();
    await page.getByTestId('auto-extract-all').click();
    await page.getByTestId('auto-extract-said').waitFor({ timeout: 120000 });
    const said = await page.getByTestId('auto-extract-said').locator('[data-testid^="auto-extract-said-"]').allInnerTexts();
    // six bars, counted as bars (two corners a bar in the record), as get_state counts them
    expect(said[0], JSON.stringify(said)).toBe('Series 1: 6 bars');
    expect(await page.getByTestId('series-select').locator('option').allTextContents()).toEqual(['Series 1']);
    expect(await page.getByTestId('tips-bar-warning').count()).toBe(0);
  }, 240000);

  // ⚑ docs/v2.7-workflow-walk.md, "Auto-extract on a line or scatter chart with no legend" (David, 2026-11-08: "yes,
  // for lines and scatter both"). This test asked for the legend until then.
  it('Auto-extract on a line chart with no legend: the curve is read into Series 1 with Find lines, and nothing is refused', async () => {
    await resetWorkspace('xy');
    try {
      await app.evaluate(({ dialog }, f) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
      }, path.join(__dirname, '../../samples/xy-stress-strain.png'));
      await page.getByTestId('open-image-button').click();
      await waitForImageFitted();
    } finally {
      await app.evaluate(({ dialog }, f) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
      }, SAMPLE_IMAGE);
    }
    await page.getByTestId('capture-figure').click();
    await page.getByTestId('auto-axis-detect').click();
    await expect.poll(() => textOf('calib-chip-y2').then((t) => t.replace(/\s/g, '')), { timeout: 60000 }).toMatch(/^Y2\d/);
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    await page.getByTestId('mode-data-extraction').click();
    await page.getByTestId('auto-extract-all').click();
    await page.getByTestId('auto-extract-said').waitFor({ timeout: 120000 });
    const said = await page.getByTestId('auto-extract-said').locator('[data-testid^="auto-extract-said-"]').allInnerTexts();
    expect(said[0], JSON.stringify(said)).toMatch(/^Series 1: 1 line, \d+ points$/);
    const series = await page.getByTestId('series-select').locator('option').allTextContents();
    expect(series.length, JSON.stringify(series)).toBe(1);
    expect(Number(/\((\d+)\)$/.exec(series[0]!)?.[1] ?? 0), series[0]).toBeGreaterThan(100);
    expect(await page.getByTestId('tips-bar-warning').count()).toBe(0);
  }, 240000);

  // ⚑ David, 2026-12-21: Auto-extract's "press Find error bars" stayed in Places to check after the press had recorded
  // all 14 ends.
  it('Auto-extract on markers with error bars asks for Find error bars, and its entry goes once Find error bars has recorded them', async () => {
    await resetWorkspace('xy');
    try {
      await app.evaluate(({ dialog }, f) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
      }, path.join(__dirname, '../../samples/errorbar-failure-time-asymmetric.png'));
      await page.getByTestId('open-image-button').click();
      await waitForImageFitted();
    } finally {
      await app.evaluate(({ dialog }, f) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
      }, SAMPLE_IMAGE);
    }
    await page.getByTestId('axes-type-trigger').click();
    await page.getByTestId('axes-option-xy').click();
    await page.getByTestId('capture-figure').click();
    await page.getByTestId('auto-axis-detect').click();
    await expect.poll(() => textOf('calib-chip-y2').then((t) => t.replace(/\s/g, '')), { timeout: 60000 }).toMatch(/^Y2\d/);
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    await page.getByTestId('mode-data-extraction').click();
    await page.getByTestId('auto-extract-all').click();
    await page.getByTestId('auto-extract-said').waitFor({ timeout: 120000 });
    await expect.poll(() => textOf('places-to-check'), { timeout: 5000 }).toMatch(/7 of its points have error bars, not read as data/);
    await page.getByTestId('mode-error-bars').click();
    await page.getByTestId('error-base-name').fill('95% CI');
    await page.getByTestId('error-bars-find').click();
    expect(await textOf('error-bars-find-summary')).toMatch(/^Series 1: 14 error bar ends found\.$/);
    await expect
      .poll(async () => ((await page.getByTestId('places-to-check').count()) ? await textOf('places-to-check') : ''), { timeout: 5000 })
      .not.toMatch(/press Find error bars/);
    // ⚑ and a found cap stays a cap you can drag, as one placed by hand (David, 2026-12-21: "Are the errorbars still
    // editable?"). Point 1's upper cap is drawn at 1180 (truth file): x 50 is px 185, 1180 is py 93.7.
    const cell = page.getByTestId('error-cell-0-0-upper');
    expect(Number(await cell.textContent())).toBeCloseTo(1180, -1);
    const from = await imageToLocal(185, 93.7);
    const to = await imageToLocal(185, 140);
    await dragMarker(from.lx, from.ly, to.lx, to.ly);
    await expect.poll(async () => Number(await cell.textContent()), { timeout: 5000 }).toBeLessThan(1120);
    expect(Number(await page.getByTestId('error-cell-0-0-lower').textContent())).toBeCloseTo(610, -1);
  }, 240000);

  it('Find this line armed on one figure is put down when another is opened: no banner, and the card asks for the data area first', async () => {
    await openDrawnFigure('lines-legend-colour');
    await page.getByTestId('find-lines-one').click();
    expect(await page.getByTestId('eyedropper-cancel').count()).toBe(1);
    // the next figure (the open dialog answers with the sample picture)
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
    await page.getByTestId('capture-figure').click();
    expect(await page.getByTestId('eyedropper-cancel').count()).toBe(0);
    expect(await textOf('calib-chip-data-area')).toMatch(/Data area\s*drag on image/);
    expect(await textOf('tips-bar')).toMatch(/Mark the data area/);
  }, 120000);

  // ⚑ docs/v2.7-workflow-walk.md, "Bars seen whole by the detector": the code review of 2026-11-06 found Colour trace on
  // bars made to wait for the detector, so Auto-extract read every series empty and the bars landed in the last one
  // ⚑ the code review of 2026-11-06: a refusal is said at the press, not after the detector has run (pattern 5)
  it('Colour trace on a bar picture with a colour that is not one says so at the press, before the detector answers', async () => {
    await openBarsPicture();
    await slowChannel('figdet:detect', 60000);
    try {
      await pickTool('color-trace');
      await page.getByTestId('color-trace-color').fill('zzz');
      await page.getByTestId('color-trace-run').click();
      await expect.poll(() => textOf('color-trace-info').catch(() => ''), { timeout: 3000 }).toMatch(/"zzz" is not a colour/);
    } finally {
      await slowChannel('figdet:detect', 0);
    }
  }, 120000);

  it('Auto-extract all series on a bar chart: each legend entry’s bars are read into its own series', async () => {
    const { legend } = await openBarsPicture();
    await page.getByTestId('mode-legend').click();
    await page.getByTestId('legend-mark').click();
    const from = await imageToLocal(legend.x0 - 3, legend.y1 + 3);
    const to = await imageToLocal(legend.x1 + 3, legend.y0 - 3);
    await dragMarker(from.lx, from.ly, to.lx, to.ly);
    await page.getByTestId('mode-data-extraction').click();
    await page.getByTestId('auto-extract-all').click();
    await page.getByTestId('auto-extract-said').waitFor({ timeout: 120000 });
    const said = await page.getByTestId('auto-extract-said').locator('[data-testid^="auto-extract-said-"]').allInnerTexts();
    // five bars each, counted as bars, each in the series of its legend entry (the series list names bar series
    // without a count)
    expect(said.slice(0, 2)).toEqual(['A: 5 bars', 'B: 5 bars']);
    expect(await page.getByTestId('series-select').locator('option').allTextContents()).toEqual(['A', 'B']);
  }, 240000);

  // ⚑ David's R barplot (2026-12-21): the sky blue swatch inside its black outline was read as black, so sorgho found
  // no bar. Through the real text reader on purpose: a unit test with hand-measured word boxes passed while the app,
  // whose box for "sorgho" reaches its descenders, still failed.
  it('Auto-extract all series on base R\'s barplot: blue and sky blue bars in black outlines are both read', async () => {
    await resetWorkspace('bar');
    try {
      await app.evaluate(({ dialog }, f) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
      }, path.join(__dirname, '../../engine/__tests__/fixtures/errorbars/r-barplot-skyblue.png'));
      await page.getByTestId('open-image-button').click();
      await waitForImageFitted();
    } finally {
      await app.evaluate(({ dialog }, f) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
      }, SAMPLE_IMAGE);
    }
    await page.getByTestId('axes-type-trigger').click();
    await page.getByTestId('axes-option-bar').click();
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(150);
    await markDataAreaImage(170, 250, 1240, 1148);
    await clickImagePixel(157, 1148); // the 0 tick
    await confirmValue('0');
    await clickImagePixel(157, 282); // the 12 tick
    await confirmValue('12');
    await clickImagePixel(326, 1148); // cond_A, then cond_C: the first and last category, then the count
    await clickImagePixel(1094, 1148);
    await confirmValue('3');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    await page.getByTestId('mode-legend').click();
    await page.getByTestId('legend-mark').click();
    const from = await imageToLocal(1040, 297);
    const to = await imageToLocal(1250, 172);
    await dragMarker(from.lx, from.ly, to.lx, to.ly);
    await page.getByTestId('mode-data-extraction').click();
    await page.getByTestId('auto-extract-all').click();
    await page.getByTestId('auto-extract-said').waitFor({ timeout: 120000 });
    const said = await page.getByTestId('auto-extract-said').locator('[data-testid^="auto-extract-said-"]').allInnerTexts();
    expect(said.slice(0, 2)).toEqual(['poacee: 3 bars', 'sorgho: 3 bars']);
    // ⚑ and Find error bars reads every series in one press, one line each (David, 2026-12-21)
    await page.getByTestId('mode-error-bars').click();
    await page.getByTestId('error-base-name').fill('SD');
    await page.getByTestId('error-bars-find').click();
    expect(await page.getByTestId('error-bars-find-summary').locator('[data-testid^="error-bars-find-summary-"]').allInnerTexts()).toEqual([
      'poacee: 6 error bar ends found.',
      'sorgho: 6 error bar ends found.',
    ]);
  }, 240000);

  it('Auto-extract all series on a picture: detected axes, detected legend, and the four blends read by name', async () => {
    await resetWorkspace('xy');
    try {
      await app.evaluate(({ dialog }, f) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
      }, path.join(__dirname, '../../samples/xy-multiseries-modulus.png'));
      await page.getByTestId('open-image-button').click();
      await waitForImageFitted();
    } finally {
      await app.evaluate(({ dialog }, f) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
      }, SAMPLE_IMAGE);
    }
    await page.getByTestId('capture-figure').click();
    await page.getByTestId('auto-axis-detect').click();
    await expect.poll(() => textOf('calib-chip-y2').then((t) => t.replace(/\s/g, '')), { timeout: 60000 }).toBe('Y23500');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    await page.getByTestId('mode-legend').click();
    await page.getByTestId('legend-auto-detect').click();
    await expect.poll(async () => (await recorded()).filter((r) => r.kind === 'legend').length, { timeout: 60000 }).toBe(1);
    await page.getByTestId('mode-data-extraction').click();
    await page.getByTestId('auto-extract-all').click();
    await page.getByTestId('auto-extract-said').waitFor({ timeout: 120000 });
    const said = await page.getByTestId('auto-extract-said').locator('[data-testid^="auto-extract-said-"]').allInnerTexts();
    const series = await page.getByTestId('series-select').locator('option').allTextContents();
    expect(series.map((t) => t.replace(/ \(\d+\)$/, '')), JSON.stringify(said)).toEqual(['Blend A', 'Blend B', 'Blend C', 'Blend D']);
    // ⚑ and the report names no entry the legend does not have (David's screenshot, 2026-11-08: Blend A's sample read
    // as "二", reported as a fifth entry not read)
    expect(said.filter((t) => /not read/.test(t)), JSON.stringify(said)).toEqual([]);
    for (const t of series) expect(Number(/\((\d+)\)$/.exec(t)?.[1] ?? 0), t).toBeGreaterThan(50);
  }, 240000);

  it('V30: zoomed past 100% on a drawn figure the view is redrawn sharp from the PDF; Find lines still reads the drawing', async () => {
    const sharp = () => page.getByTestId('base-canvas').getAttribute('data-sharp');
    await openDrawnFigure('lines-cross');
    // fitted, the picture is shown smaller than its pixels: nothing to sharpen
    expect(await sharp()).toBe('0');
    // the zoom control in the top bar, as the user zooms
    await page.getByTestId('zoom-controls-button').click();
    await page.getByTestId('zoom-100').click();
    await page.getByTestId('zoom-in').click();
    await page.getByTestId('zoom-in').click();
    await page.keyboard.press('Escape');
    await expect.poll(sharp, { timeout: 10000 }).toBe('1');
    await page.screenshot({ path: path.join(os.tmpdir(), 'plottracer-v30-sharp.png') });
    // every reader keeps reading the drawing, not the sharp render
    const L0 = vTruth('lines-cross').lines[0]!.points;
    const p = vImg(L0[Math.floor(L0.length * 0.5)]!);
    await page.getByTestId('zoom-controls-button').click();
    await page.getByTestId('zoom-fit').click();
    await page.keyboard.press('Escape');
    await expect.poll(sharp, { timeout: 10000 }).toBe('0');
    await page.getByTestId('color-trace-eyedropper').click();
    await clickImagePixel(p[0], p[1]);
    await page.getByTestId('find-lines-run').click();
    await expect.poll(() => textOf('find-lines-summary').catch(() => ''), { timeout: 30000 }).toMatch(/^Read from the figure’s drawing: 3 lines found, 0 gaps bridged/);
  }, 120000);

  it('V30: a PNG zoomed in is never redrawn', async () => {
    await app.evaluate(({ dialog }, f) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
    }, SAMPLE_IMAGE);
    await resetWorkspace('xy');
    await page.getByTestId('zoom-controls-button').click();
    await page.getByTestId('zoom-100').click();
    await page.getByTestId('zoom-in').click();
    await page.keyboard.press('Escape');
    await page.waitForTimeout(800);
    expect(await page.getByTestId('base-canvas').getAttribute('data-sharp')).toBe('0');
  });

  it('V28: a series drawn twice shows under Places to check as lines lying on top of each other', async () => {
    await openDrawnFigure('lines-doubled');
    const L = vTruth('lines-doubled').lines[2]!.points;
    const p = vImg(L[Math.floor(L.length * 0.4)]!);
    await page.getByTestId('color-trace-eyedropper').click();
    await clickImagePixel(p[0], p[1]);
    await page.getByTestId('find-lines-run').click();
    await expect.poll(() => textOf('find-lines-summary').catch(() => ''), { timeout: 30000 }).toMatch(/^Read from the figure’s drawing: 3 lines found.*1 place to check/);
    expect(await textOf('places-to-check')).toMatch(/These lines lie on top of each other \(Series \d, Series \d\): the figure draws both/);
  }, 120000);

  it('L3 a coloured contour plot\'s colour key gives each found line its level', async () => {
    const FIG = path.join(__dirname, '..', '..', 'algorithms', '__tests__', 'fixtures', 'findLines', 'contour-coloured-key');
    const t = JSON.parse(fs.readFileSync(FIG + '.truth.json', 'utf8')) as {
      calibration: { anchors: Record<'x1' | 'x2' | 'y1' | 'y2', { px: number; py: number; value: number }> };
      lines: { level: number; points: [number, number][] }[];
    };
    try {
      await app.evaluate(({ dialog }, p) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
      }, FIG + '.png');
      await page.getByTestId('open-image-button').click();
      await waitForImageFitted();
    } finally {
      await app.evaluate(({ dialog }, p) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
      }, SAMPLE_IMAGE);
    }
    await page.getByTestId('axes-type-trigger').click();
    await page.getByTestId('axes-option-contour').click();
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(150);
    // the option the type offers, then the walk it adds - prompt for prompt
    await page.getByTestId('calib-option-hasColourKey').check();
    await page.waitForTimeout(150);
    const a = t.calibration.anchors;
    await markDataAreaImage(a.x1.px, a.y2.py, a.x2.px, a.x1.py); // the plot box, which the card asks for first (v2.7)

    await clickImagePixel(a.x1.px, a.x1.py);
    await confirmValue(String(a.x1.value));
    await clickImagePixel(a.x2.px, a.x2.py);
    await confirmValue(String(a.x2.value));
    await confirmValue(String(a.y1.value));
    await clickImagePixel(a.y2.px, a.y2.py);
    await confirmValue(String(a.y2.value));
    expect(await textOf('tips-bar')).toMatch(/one corner of the colour key/);
    await clickImagePixel(761, 39.5);
    expect(await textOf('tips-bar')).toMatch(/OPPOSITE corner of the colour key/);
    await clickImagePixel(790.8, 636.7);
    expect(await textOf('tips-bar')).toMatch(/labelled tick on the colour key/);
    await clickImagePixel(775.9, 636.72);
    await confirmValue('14');
    await clickImagePixel(775.9, 93.64);
    await confirmValue('34');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);

    // Find lines on ONE level's colour (F11): its lines take their level off the key
    const L24 = t.lines.filter((l) => l.level === 24).sort((p, q) => q.points.length - p.points.length)[0]!;
    const [mx, my] = L24.points[Math.floor(L24.points.length / 2)]!;
    const sx = (a.x2.px - a.x1.px) / (a.x2.value - a.x1.value), sy = (a.y2.py - a.y1.py) / (a.y2.value - a.y1.value);
    await pickTool('find-lines');
    await page.getByTestId('color-trace-eyedropper').click();
    await clickImagePixel(a.x1.px + (mx - a.x1.value) * sx, a.y1.py + (my - a.y1.value) * sy);
    await page.getByTestId('find-lines-run').click();
    await expect.poll(() => textOf('find-lines-summary').catch(() => ''), { timeout: 60000 }).toMatch(/levels read off the colour key on [1-9]/);
    expect(await page.getByTestId('series-level').inputValue()).toBe('24');
    expect(await textOf('series-level-from-key')).toBe('from colour key');
  }, 120000);

  it('C3 a contour line clicked all the way round by hand closes on its own ink', async () => {
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('example-contour').waitFor({ state: 'visible' });
    await page.getByTestId('example-contour').click();
    await page.getByTestId('help-panel').waitFor({ state: 'detached' });
    await waitForImageFitted();
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(150);
    const a = truth.calibration.anchors;
    await markDataAreaImage(a.x1.px, a.y2.py, a.x2.px, a.x1.py); // the plot box, which the card asks for first (v2.7)

    await clickImagePixel(a.x1.px, a.x1.py);
    await confirmValue(String(a.x1.value));
    await clickImagePixel(a.x2.px, a.x2.py);
    await confirmValue(String(a.x2.value));
    await confirmValue(String(a.y1.value));
    await clickImagePixel(a.y2.px, a.y2.py);
    await confirmValue(String(a.y2.value));
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    const loop = (truth.series as { closed?: boolean; points: { x: number; y: number }[] }[]).find((s) => s.closed)!;
    const sx = (a.x2.px - a.x1.px) / (a.x2.value - a.x1.value);
    const sy = (a.y2.py - a.y1.py) / (a.y2.value - a.y1.value);
    await pickTool('place-point');
    let clicks = 0;
    for (let i = 0; i < loop.points.length - 6; i += 12) {
      const p = loop.points[i]!;
      await clickImagePixel(a.x1.px + (p.x - a.x1.value) * sx, a.y1.py + (p.y - a.y1.value) * sy);
      clicks++;
    }
    // closed: one more point than clicks - the line ends on its first point
    await expect.poll(async () => Number(((await page.getByTestId('series-select').locator('option').first().textContent()) ?? '').match(/\((\d+)\)\s*$/)?.[1]), { timeout: 5000 }).toBe(clicks + 1);
  }, 120000);

  it('N4 a legend marked with the Legend card is left out of the lines found', async () => {
    const t = JSON.parse(fs.readFileSync(path.join(__dirname, '..', '..', 'samples', 'xy-dashed-release.truth.json'), 'utf8')) as {
      calibration: { anchors: Record<'x1' | 'x2' | 'y1' | 'y2', { px: number; py: number; value: number }> };
      series: { points: { x: number; y: number }[] }[];
    };
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('example-dashed').waitFor({ state: 'visible' });
    await page.getByTestId('example-dashed').click();
    await page.getByTestId('help-panel').waitFor({ state: 'detached' });
    await waitForImageFitted();
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(150);
    const a = t.calibration.anchors;
    await markDataAreaImage(a.x1.px, a.y2.py, a.x2.px, a.x1.py); // the plot box, which the card asks for first (v2.7)

    await clickImagePixel(a.x1.px, a.x1.py);
    await confirmValue(String(a.x1.value));
    await clickImagePixel(a.x2.px, a.x2.py);
    await confirmValue(String(a.x2.value));
    await confirmValue(String(a.y1.value));
    await clickImagePixel(a.y2.px, a.y2.py);
    await confirmValue(String(a.y2.value));
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    const toPx = (p: { x: number; y: number }) => [
      a.x1.px + (p.x - a.x1.value) * ((a.x2.px - a.x1.px) / (a.x2.value - a.x1.value)),
      a.y1.py + (p.y - a.y1.value) * ((a.y2.py - a.y1.py) / (a.y2.value - a.y1.value)),
    ] as const;

    await pickTool('find-lines');
    const [cx, cy] = toPx(t.series[0]!.points[Math.floor(t.series[0]!.points.length / 3)]!);
    await page.getByTestId('color-trace-eyedropper').click();
    await clickImagePixel(cx, cy);
    const found = async () => Number(((await textOf('find-lines-summary').catch(() => '')).match(/^(\d+) lines? found/) ?? [])[1] ?? NaN);
    await page.getByTestId('find-lines-run').click();
    await expect.poll(found, { timeout: 60000 }).toBeGreaterThan(0);
    const without = await found();
    // K1: dashed curves leave pieces - the places are listed, BELOW the data they are about
    await expect.poll(() => page.getByTestId('places-to-check').count(), { timeout: 5000 }).toBe(1);
    const dataBox = await page.getByTestId('data-points-panel').boundingBox();
    expect((await page.getByTestId('places-to-check').boundingBox())!.y).toBeGreaterThan(dataBox!.y);
    expect(await textOf('places-to-check')).toMatch(/stops here, inside the plot/);

    // the legend, marked with the Legend card's Mark legend: it is masked by itself (v2.7)
    await page.getByTestId('mode-legend').click();
    await page.getByTestId('legend-mark').click();
    // the legend, measured from an identical re-render of the example (plottracer-ref)
    const p0 = await imageToLocal(716, 538);
    const p1 = await imageToLocal(872, 634);
    await refreshCanvasBox();
    await page.mouse.move(canvasBox.x + p0.lx, canvasBox.y + p0.ly);
    await page.mouse.down();
    await page.mouse.move(canvasBox.x + (p0.lx + p1.lx) / 2, canvasBox.y + (p0.ly + p1.ly) / 2, { steps: 4 });
    await page.mouse.move(canvasBox.x + p1.lx, canvasBox.y + p1.ly, { steps: 4 });
    await page.mouse.up();
    await page.waitForTimeout(200);
    await pickTool('find-lines');

    // a second press says it replaces the first press's lines - and does
    expect(await textOf('find-lines-run')).toBe('Find lines');
    expect(await page.getByTestId('find-lines-run').getAttribute('title')).toMatch(/^Find the lines again - replaces the \d+ found last time/);
    await page.getByTestId('find-lines-run').click();
    await page.waitForTimeout(300);
    await expect.poll(found, { timeout: 60000 }).toBeGreaterThan(0);
    expect(await found(), 'the legend\'s sample lines are no longer found').toBeLessThan(without);
    expect(await page.getByTestId('series-select').locator('option').count(), 'replaced, not stacked').toBe(await found());

    // Picking a line by clicking ON it, with Select - no hunting in the list.
    await page.getByTestId('mode-select').click();
    expect(await textOf('tips-bar')).toMatch(/Click any line to pick it/);
    const before = await page.getByTestId('series-select').inputValue();
    const [lx2, ly2] = toPx(t.series[1]!.points[Math.floor(t.series[1]!.points.length * 0.5)]!);
    await clickImagePixel(lx2, ly2);
    await expect.poll(() => page.getByTestId('series-select').inputValue(), { timeout: 5000 }).not.toBe(before);

    // Erasing wrong bits from EVERY line with one box (the tangle at the origin).
    await page.getByTestId('mode-eraser').click();
    expect(await textOf('tips-bar')).toMatch(/drag a box over wrong bits/);
    const total = async () =>
      (await page.getByTestId('series-select').locator('option').allTextContents())
        .reduce((n, o) => n + Number(o.match(/\((\d+)\)\s*$/)?.[1] ?? 0), 0);
    const pointsBefore = await total();
    const q0 = await imageToLocal(a.x1.px + 3, a.y2.py + (a.y1.py - a.y2.py) * 0.8);
    const q1 = await imageToLocal(a.x1.px + 60, a.y1.py - 3);
    await refreshCanvasBox();
    await page.mouse.move(canvasBox.x + q0.lx, canvasBox.y + q0.ly);
    await page.mouse.down();
    await page.mouse.move(canvasBox.x + (q0.lx + q1.lx) / 2, canvasBox.y + (q0.ly + q1.ly) / 2, { steps: 4 });
    await page.mouse.move(canvasBox.x + q1.lx, canvasBox.y + q1.ly, { steps: 4 });
    await page.mouse.up();
    await expect.poll(total, { timeout: 5000 }).toBeLessThan(pointsBefore);

    // Select: a box over points of SEVERAL lines selects all of them, and Del
    // removes them from every line (it used to take only the active line's).
    await page.getByTestId('mode-select').click();
    const r0 = await imageToLocal(...toPx({ x: 10.5, y: 100 }));
    const r1 = await imageToLocal(...toPx({ x: 11.2, y: 45 }));
    await refreshCanvasBox();
    await page.mouse.move(canvasBox.x + r0.lx, canvasBox.y + r0.ly);
    await page.mouse.down();
    await page.mouse.move(canvasBox.x + (r0.lx + r1.lx) / 2, canvasBox.y + (r0.ly + r1.ly) / 2, { steps: 4 });
    await page.mouse.move(canvasBox.x + r1.lx, canvasBox.y + r1.ly, { steps: 4 });
    await page.mouse.up();
    const sel = Number(((await textOf('tips-bar')).match(/(\d+) points? selected/) ?? [])[1] ?? 0);
    expect(sel, 'points on several lines were selected').toBeGreaterThan(0);
    const beforeDel = await total();
    await page.keyboard.press('Delete');
    await expect.poll(total, { timeout: 5000 }).toBe(beforeDel - sel);
  }, 120000);

  // ⚑⚑ The walk notes, "Series told apart by their line style" (David, 2026-11-04, on this figure: "Very, very close!").
  type DashTruth = {
    calibration: { anchors: Record<'x1' | 'x2' | 'y1' | 'y2', { px: number; py: number; value: number }> };
    series: { name: string; points: { x: number; y: number }[] }[];
  };
  /** Calibrate the figure open on screen, mark its legend, press Auto-extract all series and check what it read:
   * one short line per series, every problem once in Places to check, each series on its own curve. */
  async function autoExtractDashCoded(t: DashTruth, legend: [number, number, number, number]): Promise<void> {
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(150);
    const a = t.calibration.anchors;
    await markDataAreaImage(a.x1.px, a.y2.py, a.x2.px, a.x1.py);
    await clickImagePixel(a.x1.px, a.x1.py);
    await confirmValue(String(a.x1.value));
    await clickImagePixel(a.x2.px, a.x2.py);
    await confirmValue(String(a.x2.value));
    await confirmValue(String(a.y1.value));
    await clickImagePixel(a.y2.px, a.y2.py);
    await confirmValue(String(a.y2.value));
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    // the legend, with the Legend card's Mark legend, round its entries
    await page.getByTestId('mode-legend').click();
    await page.getByTestId('legend-mark').click();
    const p0 = await imageToLocal(legend[0], legend[1]);
    const p1 = await imageToLocal(legend[2], legend[3]);
    await dragMarker(p0.lx, p0.ly, p1.lx, p1.ly);
    await page.getByTestId('mode-data-extraction').click();
    const names = t.series.map((s) => s.name);
    const tableOf = () => page.getByTestId('points-table').evaluate((el) => ({
      heads: [...el.querySelectorAll('thead tr:first-child th')].map((th) => (th as HTMLElement).innerText.trim()).filter((x) => x && x !== '#'),
      rows: [...el.querySelectorAll('tbody tr')].map((tr) => [...tr.querySelectorAll('td')].slice(1).map((td) => (td as HTMLElement).innerText.trim())),
    }));
    let firstHeads: string[] = [];
    // ⚑ pressed twice: the second press replaces what the first found, and leaves nothing of it behind (the code review
    // of 8816f1e..666ea46, 2026-11-05: a line given to no entry was kept and added to on every press)
    for (const press of [1, 2]) {
      // ⚑ The second press must clear the first read before giving its own. Waiting for the line to vanish raced a
      // fast rerun (cleared and back within ~50 ms), so the old line's node is tagged and the line that follows must
      // be a new one.
      if (press === 2) await page.getByTestId('auto-extract-said').evaluate((el) => el.setAttribute('data-previous-read', '1'));
      await page.getByTestId('auto-extract-all').click();
      // a press starts by clearing the last report, and is over when the button is pressable again
      await expect.poll(() => page.getByTestId('auto-extract-all').isEnabled(), { timeout: 120000 }).toBe(true);
      await page.getByTestId('auto-extract-said').waitFor({ timeout: 120000 });
      if (press === 2) await expect.poll(() => page.locator('[data-testid="auto-extract-said"][data-previous-read]').count(), { timeout: 10000 }).toBe(0);
      const said = await page.getByTestId('auto-extract-said').locator('[data-testid^="auto-extract-said-"]').allInnerTexts();
      // one short line per series, and nothing about a colour that cannot tell them apart
      for (const [i, name] of names.entries()) {
        expect(said[i]?.startsWith(`${name}: `), JSON.stringify(said)).toBe(true);
        expect(said[i]?.slice(name.length + 2), JSON.stringify(said)).toMatch(/^1 line, \d+ points$/);
      }
      expect(said.join(' ')).not.toMatch(/Same colour|cannot tell them apart/);
      // a problem is said once, in Places to check: a piece given to no series is one place, not that and its ends
      const places = await page.getByTestId('places-to-check').locator('li').allInnerTexts();
      for (const name of new Set(places.flatMap((p) => /^(Series \d+): its line style matches no legend entry/.exec(p)?.[1] ?? []))) {
        expect(places.filter((p) => p.startsWith(`${name} stops here`)), name).toEqual([]);
      }
      // and each place is its own: Done on one takes that one only
      const ids = await page.getByTestId('places-to-check').locator('li').evaluateAll((els) => els.map((e) => e.getAttribute('data-testid')));
      expect(new Set(ids).size, JSON.stringify(ids)).toBe(ids.length);
      const heads = (await tableOf()).heads;
      for (const name of names) expect(heads.filter((h) => h === name), `${name} in ${JSON.stringify(heads)}`).toHaveLength(1);
      if (press === 1) firstHeads = heads;
      else expect(heads, 'the second press leaves the same series').toEqual(firstHeads);
    }
    // every series lies on its own curve: the table's values against the figure's own truth
    const table = await tableOf();
    for (const s of t.series) {
      const k = table.heads.indexOf(s.name);
      expect(k, `${s.name} in ${JSON.stringify(table.heads)}`).toBeGreaterThanOrEqual(0);
      const pts = table.rows.map((r) => [Number(r[2 * k]), Number(r[2 * k + 1])]).filter(([x, y]) => Number.isFinite(x) && Number.isFinite(y)) as [number, number][];
      expect(pts.length, s.name).toBeGreaterThan(40);
      const yAt = (x: number) => {
        const P = s.points;
        for (let i = 1; i < P.length; i++) if (P[i]!.x >= x) return P[i - 1]!.y + ((x - P[i - 1]!.x) / (P[i]!.x - P[i - 1]!.x)) * (P[i]!.y - P[i - 1]!.y);
        return P[P.length - 1]!.y;
      };
      const on = pts.filter(([x, y]) => Math.abs(y - yAt(x)) < 2.5).length;
      expect(on / pts.length, `${s.name}: ${on} of ${pts.length} on its curve`).toBeGreaterThanOrEqual(0.9);
      // and it runs most of the way across the plot (12 h)
      const xs = pts.map(([x]) => x);
      expect(Math.max(...xs) - Math.min(...xs), s.name).toBeGreaterThan(9);
    }
  }

  it('Auto-extract all series on the dash-coded figure: four series in one ink are told apart by their line style, each read into its own name and lying on its own curve', async () => {
    const t = JSON.parse(fs.readFileSync(path.join(__dirname, '..', '..', 'samples', 'xy-dashed-release.truth.json'), 'utf8')) as DashTruth;
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('example-dashed').waitFor({ state: 'visible' });
    await page.getByTestId('example-dashed').click();
    await page.getByTestId('help-panel').waitFor({ state: 'detached' });
    await waitForImageFitted();
    await autoExtractDashCoded(t, [716, 538, 872, 634]);
  }, 300000);

  it('Auto-extract all series with the dotted line first in the legend: each series still gets its own name (the code review, 2026-11-05)', async () => {
    const dir = path.join(__dirname, 'fixtures', 'autoExtract');
    const t = JSON.parse(fs.readFileSync(path.join(dir, 'dashed-reversed.truth.json'), 'utf8')) as DashTruth & { legend: number[] };
    try {
      await app.evaluate(({ dialog }, p) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
      }, path.join(dir, 'dashed-reversed.png'));
      await page.getByTestId('open-image-button').click();
    } finally {
      await app.evaluate(({ dialog }, p) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
      }, SAMPLE_IMAGE);
    }
    await waitForImageFitted();
    const L = t.legend;
    await autoExtractDashCoded(t, [L[0]! - 4, L[1]! - 4, L[2]! + 4, L[3]! + 4]);
  }, 300000);

  // docs/v2.7-workflow-walk.md, "Series told apart by their markers"
  it('Auto-extract all series on the marker-coded scatter: three series in one ink are told apart by their markers, each read into its own name, on its own markers', async () => {
    const dir = path.join(__dirname, 'fixtures', 'autoExtract');
    const t = JSON.parse(fs.readFileSync(path.join(dir, 'markers-scatter.truth.json'), 'utf8')) as DashTruth & { legend: number[] };
    try {
      await app.evaluate(({ dialog }, p) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
      }, path.join(dir, 'markers-scatter.png'));
      await page.getByTestId('open-image-button').click();
    } finally {
      await app.evaluate(({ dialog }, p) => {
        dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
      }, SAMPLE_IMAGE);
    }
    await waitForImageFitted();
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(150);
    const a = t.calibration.anchors;
    await markDataAreaImage(a.x1.px, a.y2.py, a.x2.px, a.x1.py);
    await clickImagePixel(a.x1.px, a.x1.py);
    await confirmValue(String(a.x1.value));
    await clickImagePixel(a.x2.px, a.x2.py);
    await confirmValue(String(a.x2.value));
    await confirmValue(String(a.y1.value));
    await clickImagePixel(a.y2.px, a.y2.py);
    await confirmValue(String(a.y2.value));
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    await page.getByTestId('mode-legend').click();
    await page.getByTestId('legend-mark').click();
    const L = t.legend;
    const p0 = await imageToLocal(L[0]! - 4, L[1]! - 4);
    const p1 = await imageToLocal(L[2]! + 4, L[3]! + 4);
    await dragMarker(p0.lx, p0.ly, p1.lx, p1.ly);
    await page.getByTestId('mode-data-extraction').click();
    const names = t.series.map((s) => s.name);
    const tableOf = () => page.getByTestId('points-table').evaluate((el) => ({
      heads: [...el.querySelectorAll('thead tr:first-child th')].map((th) => (th as HTMLElement).innerText.trim()).filter((x) => x && x !== '#'),
      rows: [...el.querySelectorAll('tbody tr')].map((tr) => [...tr.querySelectorAll('td')].slice(1).map((td) => (td as HTMLElement).innerText.trim())),
    }));
    let firstHeads: string[] = [];
    // pressed twice: the second press replaces what the first read
    for (const press of [1, 2]) {
      // ⚑ The second press must clear the first read before giving its own. Waiting for the line to vanish raced a
      // fast rerun (cleared and back within ~50 ms), so the old line's node is tagged and the line that follows must
      // be a new one.
      if (press === 2) await page.getByTestId('auto-extract-said').evaluate((el) => el.setAttribute('data-previous-read', '1'));
      await page.getByTestId('auto-extract-all').click();
      await expect.poll(() => page.getByTestId('auto-extract-all').isEnabled(), { timeout: 120000 }).toBe(true);
      await page.getByTestId('auto-extract-said').waitFor({ timeout: 120000 });
      if (press === 2) await expect.poll(() => page.locator('[data-testid="auto-extract-said"][data-previous-read]').count(), { timeout: 10000 }).toBe(0);
      const said = await page.getByTestId('auto-extract-said').locator('[data-testid^="auto-extract-said-"]').allInnerTexts();
      // one short line per series, and nothing about a colour that cannot tell them apart
      for (const [i, name] of names.entries()) {
        expect(said[i]?.startsWith(`${name}: `), JSON.stringify(said)).toBe(true);
        expect(said[i]?.slice(name.length + 2), JSON.stringify(said)).toMatch(/^\d+ points$/);
      }
      expect(said.join(' ')).not.toMatch(/Same colour|cannot tell them apart/);
      const heads = (await tableOf()).heads;
      for (const name of names) expect(heads.filter((h) => h === name), `${name} in ${JSON.stringify(heads)}`).toHaveLength(1);
      if (press === 1) firstHeads = heads;
      else expect(heads, 'the second press leaves the same series').toEqual(firstHeads);
    }
    // every series on its own markers: the table's values against the figure's own truth (3 px is 0.045 h, 0.49 %)
    const table = await tableOf();
    for (const s of t.series) {
      const k = table.heads.indexOf(s.name);
      const pts = table.rows.map((r) => [Number(r[2 * k]), Number(r[2 * k + 1])]).filter(([x, y]) => Number.isFinite(x) && Number.isFinite(y)) as [number, number][];
      const near = (p: [number, number], q: { x: number; y: number }) => Math.abs(p[0] - q.x) <= 0.06 && Math.abs(p[1] - q.y) <= 0.6;
      const found = s.points.filter((q) => pts.some((p) => near(p, q))).length;
      const on = pts.filter((p) => s.points.some((q) => near(p, q))).length;
      expect(found / s.points.length, `${s.name}: ${found} of its ${s.points.length} markers read`).toBeGreaterThanOrEqual(0.9);
      expect(on / pts.length, `${s.name}: ${on} of its ${pts.length} points on its own markers`).toBeGreaterThanOrEqual(0.9);
    }
  }, 300000);

  it('Find this line: a click on a curve adds that one line, a click off a line adds nothing, and the next click adds the next (role-play 2026-10-12)', async () => {
    const t = JSON.parse(fs.readFileSync(path.join(__dirname, '..', '..', 'samples', 'xy-dashed-release.truth.json'), 'utf8')) as {
      calibration: { anchors: Record<'x1' | 'x2' | 'y1' | 'y2', { px: number; py: number; value: number }> };
      series: { points: { x: number; y: number }[] }[];
    };
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('example-dashed').waitFor({ state: 'visible' });
    await page.getByTestId('example-dashed').click();
    await page.getByTestId('help-panel').waitFor({ state: 'detached' });
    await waitForImageFitted();
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(150);
    const a = t.calibration.anchors;
    await markDataAreaImage(a.x1.px, a.y2.py, a.x2.px, a.x1.py); // the plot box, which the card asks for first (v2.7)

    await clickImagePixel(a.x1.px, a.x1.py);
    await confirmValue(String(a.x1.value));
    await clickImagePixel(a.x2.px, a.x2.py);
    await confirmValue(String(a.x2.value));
    await confirmValue(String(a.y1.value));
    await clickImagePixel(a.y2.px, a.y2.py);
    await confirmValue(String(a.y2.value));
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    const toPx = (p: { x: number; y: number }) => [
      a.x1.px + (p.x - a.x1.value) * ((a.x2.px - a.x1.px) / (a.x2.value - a.x1.value)),
      a.y1.py + (p.y - a.y1.value) * ((a.y2.py - a.y1.py) / (a.y2.value - a.y1.value)),
    ] as const;
    const options = () => page.getByTestId('series-select').locator('option').count();
    const pointsIn = async (i: number) => Number(((await textOf(`series-option-${i}`)) ?? '').match(/\((\d+)\)\s*$/)?.[1] ?? 0);
    await pickTool('find-lines');

    // F1/F2: the solid curve, by one click on it - one series, the colour taken from the click
    await page.getByTestId('find-lines-one').click();
    expect(await textOf('eyedropper-hint')).toMatch(/click the line to find/);
    expect(await textOf('tips-bar')).toMatch(/Find this line: click the line on the image/);
    await clickImagePixel(...toPx(t.series[0]!.points[Math.floor(t.series[0]!.points.length * 0.6)]!));
    await expect.poll(() => textOf('find-lines-summary').catch(() => ''), { timeout: 60000 }).toMatch(/^Found the line you clicked/);
    expect(await options()).toBe(1);
    expect(await pointsIn(0)).toBeGreaterThan(50);
    expect(await page.getByTestId('color-trace-color').inputValue()).toMatch(/^#[0-9a-f]{6}$/);

    // F3: a click in empty plot adds nothing and says so
    await page.getByTestId('find-lines-one').click();
    await clickImagePixel(...toPx({ x: 9, y: 10 }));
    await expect.poll(() => textOf('find-lines-summary').catch(() => ''), { timeout: 60000 }).toMatch(/No line runs through where you clicked/);
    expect(await options()).toBe(1);

    // F4: the next curve is added beside the first, which stays
    const first = await pointsIn(0);
    await page.getByTestId('find-lines-one').click();
    await clickImagePixel(...toPx(t.series[2]!.points[Math.floor(t.series[2]!.points.length * 0.6)]!));
    await expect.poll(options, { timeout: 60000 }).toBe(2);
    expect(await pointsIn(0)).toBe(first);
  }, 120000);

  it('a whole found line is picked in one go: Select ▸ Whole series takes any line clicked, and a series name in the table header picks it and picks it off again (role-play 2026-10-12)', async () => {
    const t = JSON.parse(fs.readFileSync(path.join(__dirname, '..', '..', 'samples', 'xy-dashed-release.truth.json'), 'utf8')) as {
      calibration: { anchors: Record<'x1' | 'x2' | 'y1' | 'y2', { px: number; py: number; value: number }> };
      series: { points: { x: number; y: number }[] }[];
    };
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('example-dashed').waitFor({ state: 'visible' });
    await page.getByTestId('example-dashed').click();
    await page.getByTestId('help-panel').waitFor({ state: 'detached' });
    await waitForImageFitted();
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(150);
    const a = t.calibration.anchors;
    await markDataAreaImage(a.x1.px, a.y2.py, a.x2.px, a.x1.py); // the plot box, which the card asks for first (v2.7)

    await clickImagePixel(a.x1.px, a.x1.py);
    await confirmValue(String(a.x1.value));
    await clickImagePixel(a.x2.px, a.x2.py);
    await confirmValue(String(a.x2.value));
    await confirmValue(String(a.y1.value));
    await clickImagePixel(a.y2.px, a.y2.py);
    await confirmValue(String(a.y2.value));
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    const toPx = (p: { x: number; y: number }) => [
      a.x1.px + (p.x - a.x1.value) * ((a.x2.px - a.x1.px) / (a.x2.value - a.x1.value)),
      a.y1.py + (p.y - a.y1.value) * ((a.y2.py - a.y1.py) / (a.y2.value - a.y1.value)),
    ] as const;
    await pickTool('find-lines');
    await page.getByTestId('color-trace-eyedropper').click();
    await clickImagePixel(...toPx(t.series[0]!.points[Math.floor(t.series[0]!.points.length / 3)]!));
    await page.getByTestId('find-lines-run').click();
    await expect.poll(() => textOf('find-lines-summary').catch(() => ''), { timeout: 60000 }).toMatch(/lines? found/);
    const countOf = async (i: number) => Number(((await textOf(`series-option-${i}`)) ?? '').match(/\((\d+)\)\s*$/)?.[1] ?? NaN);

    // Select ▸ Whole series: a click on a line that is NOT the active one takes all of it
    await page.getByTestId('mode-select').click();
    await page.getByTestId('mode-select').click(); // the corner arrow: a second click opens its modes
    await page.getByTestId('select-mode-series').click();
    expect(await page.getByTestId('series-select').inputValue()).toBe('0');
    await clickImagePixel(...toPx(t.series[0]!.points[Math.floor(t.series[0]!.points.length * 0.6)]!));
    await expect.poll(() => page.getByTestId('series-select').inputValue(), { timeout: 5000 }).not.toBe('0');
    const picked = Number(await page.getByTestId('series-select').inputValue());
    const pickedCount = await countOf(picked);
    await expect.poll(async () => (await textOf('tips-bar')).startsWith(`💡${pickedCount} points selected`), { timeout: 5000 }).toBe(true);

    // the series name in the table's header picks its whole line, and a second click picks it off
    await page.getByTestId('mode-pan').click();
    await page.getByTestId('series-col-1').click();
    expect(await page.getByTestId('series-select').inputValue()).toBe('1');
    expect(await page.getByTestId('mode-select').getAttribute('aria-pressed')).toBe('true');
    const count1 = await countOf(1);
    await expect.poll(async () => (await textOf('tips-bar')).startsWith(`💡${count1} points selected`), { timeout: 5000 }).toBe(true);
    await page.getByTestId('series-col-1').click();
    await expect.poll(() => textOf('tips-bar'), { timeout: 5000 }).not.toMatch(/points selected/);

    // a place to check says where Join is, and names lines as they are called NOW:
    // pick a whole line, Delete it, and the names close up - the places follow
    expect(await textOf('places-to-check')).toMatch(/choose the next piece in Join with/);
    const seriesBefore = await page.getByTestId('series-select').locator('option').count();
    await page.getByTestId('series-col-1').click();
    await page.keyboard.press('Delete');
    await expect.poll(() => page.getByTestId('series-select').locator('option').count(), { timeout: 5000 }).toBe(seriesBefore - 1);
    const listed = new Set((await page.getByTestId('series-select').locator('option').allTextContents()).map((o) => o.replace(/\s*\(\d+\)\s*$/, '').trim()));
    const named = (await textOf('places-to-check')).match(/Series \d+/g) ?? [];
    expect(named.length).toBeGreaterThan(0);
    for (const n of named) expect(listed.has(n), `${n} is named by a place but is not in the series list`).toBe(true);

    // several pieces in one go: Shift-click a second name (its header says so), then Del
    expect(await page.getByTestId('series-col-2').getAttribute('title')).toMatch(/Shift-click adds it to what is selected/);
    const twoBefore = await page.getByTestId('series-select').locator('option').count();
    await page.getByTestId('series-col-1').click();
    await page.getByTestId('series-col-2').click({ modifiers: ['Shift'] });
    const both = (await countOf(1)) + (await countOf(2));
    await expect.poll(async () => (await textOf('tips-bar')).startsWith(`💡${both} points selected`), { timeout: 5000 }).toBe(true);
    // the arrow keys move what Delete would take: both lines, not the active one alone
    const firstX = async (i: number) => Number(await textOf(`data-cell-${i}-0-0`));
    const was = [await firstX(1), await firstX(2)];
    for (let k = 0; k < 5; k++) await page.keyboard.press('Shift+ArrowRight');
    await expect.poll(async () => (await firstX(1)) > was[0]! && (await firstX(2)) > was[1]!, { timeout: 5000 }).toBe(true);
    // Shift-click on the active line's own name takes it off again, and Delete then takes the other alone
    await page.getByTestId('series-col-1').click({ modifiers: ['Shift'] });
    const other = await countOf(2);
    await expect.poll(async () => (await textOf('tips-bar')).startsWith(`💡${other} point`), { timeout: 5000 }).toBe(true);
    await page.getByTestId('series-col-1').click({ modifiers: ['Shift'] });
    await expect.poll(async () => (await textOf('tips-bar')).startsWith(`💡${both} points selected`), { timeout: 5000 }).toBe(true);
    await page.keyboard.press('Delete');
    await expect.poll(() => page.getByTestId('series-select').locator('option').count(), { timeout: 5000 }).toBe(twoBefore - 2);
  }, 120000);

  it('the ring in the lower right corner is always there, with no words, and runs only while a long operation does', async () => {
    // David, 2026-10-30: "the ring should be there all the time, but only run when there is a long running operation"
    const ring = page.getByTestId('status-ring');
    const inCorner = async () => {
      const r = (await ring.boundingBox())!;
      const win = await page.evaluate(() => ({ w: window.innerWidth, h: window.innerHeight }));
      expect(win.w - (r.x + r.width), 'ring at the right edge').toBeLessThan(24);
      expect(win.h - (r.y + r.height), 'ring at the bottom edge').toBeLessThan(24);
    };
    expect(await ring.getAttribute('data-state')).toBe('still');
    expect(await ring.textContent()).toBe('');
    await inCorner();

    // the bar chart picture, calibrated as the prompts ask; the long operation is Auto detect legend, slowed
    await openBarsPicture();
    await page.getByTestId('mode-legend').click();
    expect(await ring.getAttribute('data-state'), 'still before the long operation').toBe('still');

    let sawRunning = false;
    await slowChannel('figdet:detect', 1500);
    try {
      await page.getByTestId('legend-auto-detect').click();
      await expect.poll(async () => {
        if ((await ring.getAttribute('data-state')) === 'running') sawRunning = true;
        expect(await ring.textContent()).toBe('');
        return textOf('legend-auto-detect');
      }, { timeout: 60000, interval: 50 }).toBe('Auto detect legend');
    } finally {
      await slowChannel('figdet:detect', 0);
    }
    expect(sawRunning, 'the ring ran while the legend was detected').toBe(true);
    await expect.poll(() => ring.getAttribute('data-state'), { timeout: 2000 }).toBe('still');
    await inCorner();
  }, 120000);

  it('the ring fills as Find lines reads the contour labels, one share per label', async () => {
    const ring = page.getByTestId('status-ring');
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('example-contour').waitFor({ state: 'visible' });
    await page.getByTestId('example-contour').click();
    await page.getByTestId('help-panel').waitFor({ state: 'detached' });
    await waitForImageFitted();
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(150);
    const a = truth.calibration.anchors;
    await markDataAreaImage(a.x1.px, a.y2.py, a.x2.px, a.x1.py); // the plot box, which the card asks for first (v2.7)

    await clickImagePixel(a.x1.px, a.x1.py);
    await confirmValue(String(a.x1.value));
    await clickImagePixel(a.x2.px, a.x2.py);
    await confirmValue(String(a.x2.value));
    await confirmValue(String(a.y1.value));
    await clickImagePixel(a.y2.px, a.y2.py);
    await confirmValue(String(a.y2.value));
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    await pickTool('find-lines');
    const p0 = truth.series[0]!.points[5]!;
    await page.getByTestId('color-trace-eyedropper').click();
    await clickImagePixel(
      a.x1.px + (p0.x - a.x1.value) * ((a.x2.px - a.x1.px) / (a.x2.value - a.x1.value)),
      a.y1.py + (p0.y - a.y1.value) * ((a.y2.py - a.y1.py) / (a.y2.value - a.y1.value))
    );
    const shares = new Set<string>();
    await slowChannel('ocr:readText', 400);
    try {
      await page.getByTestId('find-lines-run').click();
      await expect.poll(async () => {
        const arc = page.getByTestId('status-ring-share');
        if ((await arc.count()) > 0) shares.add((await arc.getAttribute('stroke-dasharray'))!.split(' ')[0]!);
        return page.getByTestId('find-lines-summary').count();
      }, { timeout: 120000, interval: 50 }).toBe(1);
    } finally {
      await slowChannel('ocr:readText', 0);
    }
    expect(await textOf('find-lines-summary')).toMatch(/7 lines found/);
    // the arc grew through several shares as the labels were read
    const lengths = [...shares].map(Number).sort((x, y) => x - y);
    expect(lengths.length, `shares seen: ${lengths.join(', ')}`).toBeGreaterThanOrEqual(3);
    await expect.poll(() => ring.getAttribute('data-state'), { timeout: 2000 }).toBe('still');
  }, 180000);

  it('F1/F9/K1-K3 one press finds every contour line, says what it did, and a found line can be cut and joined again', async () => {
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('example-contour').waitFor({ state: 'visible' });
    await page.getByTestId('example-contour').click();
    await page.getByTestId('help-panel').waitFor({ state: 'detached' });
    await waitForImageFitted();
    expect(await textOf('axes-type-trigger')).toContain('Contour');
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(150);

    // Calibrate where the prompts say: two known X values, then the shared
    // origin's Y (already placed), then a known Y value.
    const a = truth.calibration.anchors;
    await markDataAreaImage(a.x1.px, a.y2.py, a.x2.px, a.x1.py); // the plot box, which the card asks for first (v2.7)

    await clickImagePixel(a.x1.px, a.x1.py);
    await confirmValue(String(a.x1.value));
    await clickImagePixel(a.x2.px, a.x2.py);
    await confirmValue(String(a.x2.value));
    await confirmValue(String(a.y1.value));
    await clickImagePixel(a.y2.px, a.y2.py);
    await confirmValue(String(a.y2.value));
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);

    // The Data extraction card offers Find lines first, tagged as a first version once picked.
    await page.getByTestId('mode-data-extraction').click();
    const tabs = page.getByTestId('data-extraction-card').locator('button[aria-pressed]');
    expect(await tabs.first().textContent()).toBe('Find lines');
    await page.getByTestId('extract-tool-find-lines').click();
    expect(await textOf('tips-bar')).toMatch(/pick the lines’ colour/);
    // no "first version" tag since v2.7 (David, 2026-11-02: the leftovers at the bottom of the card go)
    expect(await page.getByTestId('find-lines-first-version').count()).toBe(0);
    // Pick the colour the way the card says - with the pipette, on a line. The
    // click lands a pixel off the line's centre, where an anti-aliased line is
    // a pale grey edge (David picked #b3b3b3 that way on the built app); the
    // pick must still be the line's ink.
    const a0 = truth.calibration.anchors;
    const p0 = truth.series[0]!.points[5]!;
    const px0 = a0.x1.px + (p0.x - a0.x1.value) * ((a0.x2.px - a0.x1.px) / (a0.x2.value - a0.x1.value));
    const py0 = a0.y1.py + (p0.y - a0.y1.value) * ((a0.y2.py - a0.y1.py) / (a0.y2.value - a0.y1.value));
    await page.getByTestId('color-trace-eyedropper').click();
    await clickImagePixel(px0 + 1, py0 + 1);
    await expect.poll(() => page.getByTestId('color-trace-color').inputValue(), { timeout: 5000 }).toMatch(/^#[0-3][0-9a-f][0-3][0-9a-f][0-3][0-9a-f]$/i);
    await page.getByTestId('find-lines-run').click();
    await expect.poll(() => textOf('find-lines-summary').catch(() => ''), { timeout: 120000 }).toMatch(/7 lines found/);
    expect(await seriesCount()).toBe(7);
    expect(await textOf('find-lines-summary')).toMatch(/Undo removes the whole result/);
    // K6: the screen promises one Undo removes the whole result - it does
    await page.getByTestId('undo').click();
    await expect.poll(seriesCount, { timeout: 5000 }).toBe(1);
    await page.getByTestId('redo').click();
    await expect.poll(seriesCount, { timeout: 5000 }).toBe(7);

    // A read label is OFFERED beside the Level field, and one press uses it.
    let offered = -1;
    for (let i = 0; i < 7 && offered < 0; i++) {
      await page.getByTestId('series-select').selectOption(String(i));
      await page.waitForTimeout(100);
      if ((await page.getByTestId('series-use-label').count()) > 0) offered = i;
    }
    expect(offered, 'at least one label read is offered').toBeGreaterThanOrEqual(0);
    const reads = (await textOf('series-label-read')).match(/reads ([-\d.]+)/)![1]!;
    // F5: what is offered is one of the figure's own levels (its truth file)
    const truthLevels = new Set((truth.series as unknown as { level: number }[]).map((x) => x.level));
    expect(truthLevels.has(Number(reads)), `offered read ${reads}`).toBe(true);
    await page.getByTestId('series-use-label').click();
    await expect.poll(() => page.getByTestId('series-level').inputValue(), { timeout: 5000 }).toBe(reads);
    expect(await textOf('series-level-from-label')).toBe('from label');

    // Cut a line where the tool says: click ON a line. Since v2.7 it is Split a line, in the Data extraction card
    // (David, 2026-10-31).
    await pickTool('cut');
    expect(await textOf('tips-bar')).toMatch(/click a line where it should be cut/);
    const optsBefore = await page.getByTestId('series-select').locator('option').allTextContents();
    const open = truth.series.find((s) => {
      const p = s.points;
      return p[0]!.x !== p[p.length - 1]!.x || p[0]!.y !== p[p.length - 1]!.y;
    })!;
    const mid = open.points[Math.floor(open.points.length / 2)]!;
    const sx = (a.x2.px - a.x1.px) / (a.x2.value - a.x1.value);
    const sy = (a.y2.py - a.y1.py) / (a.y2.value - a.y1.value);
    await clickImagePixel(a.x1.px + (mid.x - a.x1.value) * sx, a.y1.py + (mid.y - a.y1.value) * sy);
    await expect.poll(seriesCount, { timeout: 5000 }).toBe(8);
    // the cut line is the active one; its point count before the cut
    const activeName = ((await page.getByTestId('series-select').locator('option:checked').textContent()) ?? '').replace(/\s*\(\d+\)\s*$/, '');
    const beforeCut = Number((optsBefore.find((o) => o.startsWith(activeName + ' ')) ?? '').match(/\((\d+)\)\s*$/)?.[1]);

    // ...and Join the two parts again from the series panel: the line comes
    // back whole, exactly the points it had before the cut
    const countOf = async (label: string) => Number(label.match(/\((\d+)\)\s*$/)?.[1]);
    const join = page.getByTestId('series-join');
    const lastOption = await join.locator('option').last().getAttribute('value');
    await join.selectOption(lastOption!);
    await expect.poll(seriesCount, { timeout: 5000 }).toBe(7);
    const joined = await countOf((await page.getByTestId('series-select').locator('option:checked').textContent()) ?? '');
    expect(joined, 'the cut point is not doubled').toBe(beforeCut);

    // C2: two lines given the same level sit together under ONE "Level 5"
    // header in the data table.
    for (const i of ['2', '3']) {
      await page.getByTestId('series-select').selectOption(i);
      await page.waitForTimeout(100);
      await page.getByTestId('series-level').fill('5');
      await page.getByTestId('series-level').press('Enter');
      await page.waitForTimeout(100);
    }
    const group = page.getByTestId('series-groups').locator('th', { hasText: 'Level 5' });
    await expect.poll(() => group.count(), { timeout: 5000 }).toBe(1);
    expect(await group.getAttribute('colspan')).toBe('4');
    expect(await page.getByTestId('series-groups').locator('th').last().textContent()).toBe('Level not set');
  }, 180000);
});

describe('Workspace: Settings (v2.7)', () => {
  // docs/v2.7-settings-cases.md. Gate 4: the gear is the only route in, and
  // every value is set the way the card shows it - typed into the field its
  // row names. The profile is shared by the whole run, so every test leaves the
  // file as it found it: absent.
  const SETTINGS_PATH = path.join(E2E_USER_DATA, 'settings.json');
  const storedSettings = (): Record<string, unknown> =>
    fs.existsSync(SETTINGS_PATH) ? (JSON.parse(fs.readFileSync(SETTINGS_PATH, 'utf8')) as Record<string, unknown>) : {};
  afterEach(() => {
    fs.rmSync(SETTINGS_PATH, { force: true });
  });

  async function openSettings() {
    if (await page.getByTestId('settings-panel').isVisible().catch(() => false)) return;
    await page.getByTestId('settings-trigger').click();
    await page.getByTestId('settings-panel').waitFor({ state: 'visible' });
  }
  async function closeSettings() {
    // the way a user leaves a card: a click outside it
    await page.mouse.click(10, 990);
    await page.getByTestId('settings-panel').waitFor({ state: 'detached' });
  }
  async function typeSetting(key: string, value: string) {
    await openSettings();
    await page.getByTestId(`setting-${key}`).fill(value);
    await page.getByTestId(`setting-${key}`).blur();
  }
  async function relaunch() {
    await app.close();
    app = await electron.launch({
      args: [...ozoneArgs(), `--user-data-dir=${E2E_USER_DATA}`, path.join(REPO_ROOT, 'ui/electron-dev.cjs'), '--built'],
      cwd: REPO_ROOT,
      timeout: 30000,
      env: { ...process.env, WPD_E2E: '1' },
    });
    page = await app.firstWindow();
    page.on('dialog', (dialog) => void dialog.accept());
    await app.evaluate(async ({ BrowserWindow }) => {
      BrowserWindow.getAllWindows()[0]?.setContentSize(1780, 1000);
      await new Promise((resolve) => setTimeout(resolve, 200));
    });
    await app.evaluate(({ dialog }, samplePath) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [samplePath] });
    }, SAMPLE_IMAGE);
    await startFailureRecord(app, page);
  }

  it('the Settings gear sits left of Help, so Help is the last thing at the right end of the top bar (David 2026-10-12)', async () => {
    await resetWorkspace('xy');
    const gear = (await page.getByTestId('settings-trigger').boundingBox())!;
    const help = (await page.getByTestId('help-trigger').boundingBox())!;
    expect(gear.x).toBeLessThan(help.x);
  });

  it('S1/S2/S4/S5/S6 the gear lists every setting; a starting value applies at once, survives a restart, and Restore defaults puts it back', async () => {
    await openSettings();
    for (const key of ['colourTolerance', 'floodFillThreshold', 'gridRemovalTolerance', 'pointsPerTrace', 'readContourLabels', 'labelConfidence', 'exportFullPrecision', 'decimalComma']) {
      expect(await page.getByTestId(`setting-row-${key}`).isVisible(), key).toBe(true);
    }
    expect(await page.getByTestId('settings-restore-defaults').isDisabled()).toBe(true);
    await typeSetting('colourTolerance', '30');
    await typeSetting('floodFillThreshold', '25');
    await typeSetting('gridRemovalTolerance', '35');
    expect(await textOf('setting-row-colourTolerance')).toMatch(/default 60/);
    await closeSettings();

    // S5/S6: the tools show the new starting values now
    await resetWorkspace('xy');
    await page.getByTestId('grid-removal-trigger').click();
    expect(await page.getByTestId('grid-removal-tolerance').inputValue()).toBe('35');
    await page.mouse.click(10, 990);
    await page.getByTestId('grid-removal-panel').waitFor({ state: 'detached' });
    await calibrateXYStandard();
    await selectAutoExtract('colour');
    expect(await page.getByTestId('color-trace-tolerance').inputValue()).toBe('30');
    // changed on the card: this session only
    await page.getByTestId('color-trace-tolerance').fill('90');
    await selectAutoExtract('flood');
    expect(await page.getByTestId('segment-fill-threshold').inputValue()).toBe('25');

    // S2: still set after the app is closed and opened again
    await relaunch();
    expect(storedSettings()).toMatchObject({ colourTolerance: 30, floodFillThreshold: 25, gridRemovalTolerance: 35 });
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await selectAutoExtract('colour');
    expect(await page.getByTestId('color-trace-tolerance').inputValue()).toBe('30');

    // S4: Restore defaults, on screen and in the file
    await openSettings();
    await page.getByTestId('settings-restore-defaults').click();
    expect(await page.getByTestId('setting-colourTolerance').inputValue()).toBe('60');
    expect(await page.getByTestId('setting-gridRemovalTolerance').inputValue()).toBe('40');
    await expect.poll(() => storedSettings().colourTolerance, { timeout: 3000 }).toBe(60);
    expect(await page.getByTestId('settings-restore-defaults').isDisabled()).toBe(true);
    await closeSettings();
    expect(await page.getByTestId('color-trace-tolerance').inputValue()).toBe('60');
  }, 90000);

  it('S3 a value out of range in the file starts at its default while the others keep theirs', async () => {
    fs.writeFileSync(SETTINGS_PATH, JSON.stringify({ colourTolerance: 9999, floodFillThreshold: 25 }));
    await relaunch();
    await openSettings();
    expect(await page.getByTestId('setting-colourTolerance').inputValue()).toBe('60');
    expect(await page.getByTestId('setting-floodFillThreshold').inputValue()).toBe('25');
  }, 60000);

  it('S7 Points per traced curve caps a By colour trace', async () => {
    // ⚑ on a polar figure: on XY and Contour Colour trace reads markers since v2.7 (lines are Find lines), so its
    // curve reading, which this caps, is on the types Find lines does not read
    await resetWorkspace('polar');
    await markDataArea(90, 120, 720, 480); // the data area first, as the card asks (v2.7, every graph type)
    await clickAt(100, 300);
    await clickAt(400, 300);
    await confirmValues(['10', '0']);
    await clickAt(700, 300);
    await confirmValues(['20']);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    const traced = async (): Promise<number> => {
      await selectAutoExtract('colour');
      await page.getByTestId('color-trace-shape').selectOption('curve');
      await page.getByTestId('color-trace-color').fill('#1f4e79');
      await page.getByTestId('color-trace-tolerance').fill('160');
      await page.getByTestId('color-trace-run').click();
      await page.waitForTimeout(200);
      return Number(/Traced (\d+) points/.exec(await textOf('color-trace-info'))![1]);
    };
    const before = await traced();
    expect(before, 'the default trace records more than the cap tested below').toBeGreaterThan(100);
    await page.getByTestId('undo').click();
    await typeSetting('pointsPerTrace', '100');
    await closeSettings();
    const after = await traced();
    expect(after).toBeGreaterThan(0);
    expect(after).toBeLessThanOrEqual(100);
  }, 60000);

  it('S10/S11/S12 Full precision and Decimal comma decide the export, say so in the Export menu, and never enter the project file', async () => {
    await openSettings();
    await page.getByTestId('setting-exportFullPrecision').check();
    await page.getByTestId('setting-decimalComma').check();
    await closeSettings();
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await clickAt(250, 175);
    await page.getByTestId('export-csv').click();
    expect(await page.getByTestId('export-full-precision').locator('input').isChecked()).toBe(true);
    expect(await textOf('export-decimal-comma')).toMatch(/decimal comma/);
    await page.getByTestId('export-copy-csv').click();
    await page.waitForTimeout(200);
    const lines = (await app.evaluate(({ clipboard }) => clipboard.readText())).split('\n');
    expect(lines[0]).toBe('x_px;y_px;X;Y');
    expect(lines[1]).toMatch(/^[\d,]+;[\d,]+;[\d,]+;[\d,]+$/);
    expect(lines[1]).not.toContain('.');
    // unticked for one export: the setting stays
    await page.getByTestId('export-full-precision').locator('input').uncheck();
    expect(storedSettings().exportFullPrecision).toBe(true);
    await page.keyboard.press('Escape');

    // S12: no setting is written into the project
    const savePath = path.join(os.tmpdir(), `plottracer-e2e-settings-${Date.now()}.zip`);
    await app.evaluate(({ dialog }, p) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath: p });
    }, savePath);
    await page.getByTestId('save-project').click();
    await page.waitForTimeout(300);
    const written = JSON.stringify(readSavedProjectJson(savePath));
    for (const key of ['decimalComma', 'exportFullPrecision', 'colourTolerance', 'pointsPerTrace', 'labelConfidence', 'readContourLabels']) {
      expect(written, key).not.toContain(key);
    }
    fs.rmSync(savePath, { force: true });
  }, 60000);

  it('S8 with Read contour labels off, Find lines reads and offers no label, and its card says so', async () => {
    await openSettings();
    await page.getByTestId('setting-readContourLabels').uncheck();
    await closeSettings();
    const truth = JSON.parse(fs.readFileSync(path.join(__dirname, '..', '..', 'samples', 'contour-potential-energy.truth.json'), 'utf8')) as {
      calibration: { anchors: Record<'x1' | 'x2' | 'y1' | 'y2', { px: number; py: number; value: number }> };
      series: { points: { x: number; y: number }[] }[];
    };
    const toLocal = async (x: number, y: number) => {
      const m = /scale: ([\d.]+), offset: \(([-\d.]+), ([-\d.]+)\)/.exec((await page.getByTestId('view-state').textContent()) ?? '')!;
      await clickAt(Number(m[2]) + x * Number(m[1]), Number(m[3]) + y * Number(m[1]));
    };
    await page.getByTestId('help-trigger').click();
    await page.getByTestId('example-contour').click();
    await page.getByTestId('help-panel').waitFor({ state: 'detached' });
    await waitForImageFitted();
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(150);
    const a = truth.calibration.anchors;
    await markDataAreaImage(a.x1.px, a.y2.py, a.x2.px, a.x1.py); // the plot box, which the card asks for first (v2.7)
    await toLocal(a.x1.px, a.x1.py);
    await confirmValue(String(a.x1.value));
    await toLocal(a.x2.px, a.x2.py);
    await confirmValue(String(a.x2.value));
    await confirmValue(String(a.y1.value));
    await toLocal(a.y2.px, a.y2.py);
    await confirmValue(String(a.y2.value));
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    await pickTool('find-lines');
    expect(await textOf('find-lines-labels-off')).toBe('Label reading is off (Settings).');
    expect(await textOf('find-lines-controls')).not.toMatch(/reads each line/);
    const p0 = truth.series[0]!.points[5]!;
    await page.getByTestId('color-trace-eyedropper').click();
    await toLocal(
      a.x1.px + (p0.x - a.x1.value) * ((a.x2.px - a.x1.px) / (a.x2.value - a.x1.value)),
      a.y1.py + (p0.y - a.y1.value) * ((a.y2.py - a.y1.py) / (a.y2.value - a.y1.value))
    );
    let sawReading = false;
    await page.getByTestId('find-lines-run').click();
    await expect.poll(async () => {
      if (/Reading labels/.test(await textOf('find-lines-busy').catch(() => ''))) sawReading = true;
      return textOf('find-lines-summary').catch(() => '');
    }, { timeout: 120000 }).toMatch(/7 lines found/);
    expect(sawReading).toBe(false);
    for (let i = 0; i < 7; i++) {
      await page.getByTestId('series-select').selectOption(String(i));
      await page.waitForTimeout(80);
      expect(await page.getByTestId('series-use-label').count(), `line ${i}`).toBe(0);
    }
  }, 150000);

  // ── Agents over MCP (v2.7, docs/v2.8-mcp-cases.md) ─────────────────────────
  // Gate 4 for a person AND an agent: the person turns agents on from the gear,
  // and the agent connects with exactly the command the card shows - the test
  // takes the address and the token from the screen, never from a file.
  async function rpc(url: string, token: string, body: unknown, session?: string) {
    const res = await fetch(url, {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        accept: 'application/json, text/event-stream',
        authorization: `Bearer ${token}`,
        ...(session ? { 'mcp-session-id': session } : {}),
      },
      body: JSON.stringify(body),
    });
    return res;
  }

  it('M1/M2/M3/M4/M5 turning agents on shows how to connect; a connected agent is named on screen, sees the figure and the state without moving the view, and Disconnect keeps it out', async () => {
    await resetWorkspace('xy');
    await openSettings();
    expect(await page.getByTestId('setting-row-agentsEnabled').isVisible()).toBe(true);
    // M1: nothing to connect to while it is off
    expect(await page.getByTestId('setting-agents-address').count()).toBe(0);
    await page.getByTestId('setting-agentsEnabled').check();
    await page.getByTestId('setting-agents-address').waitFor({ state: 'visible', timeout: 10000 });
    const url = (await textOf('setting-agents-address')).trim();
    expect(url).toMatch(/^http:\/\/127\.0\.0\.1:\d+\/mcp$/);
    const command = await textOf('setting-agents-config');
    expect(command).toContain(url);
    // one connection for any agent: no agent is named (David 2026-10-12)
    expect(await textOf('setting-row-agentsEnabled')).not.toMatch(/claude/i);
    const token = /Bearer ([0-9a-f]+)/.exec(command)![1]!;
    await closeSettings();

    // M2: a client without the token is refused
    expect((await rpc(url, 'wrong', { jsonrpc: '2.0', id: 1, method: 'initialize', params: {} })).status).toBe(401);
    const init = await rpc(url, token, {
      jsonrpc: '2.0', id: 1, method: 'initialize',
      params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'e2e-agent', version: '1' } },
    });
    expect(init.status).toBe(200);
    const session = init.headers.get('mcp-session-id')!;

    // M3: the screen names it
    await page.getByTestId('agent-strip').waitFor({ state: 'visible' });
    expect(await textOf('agent-strip-text')).toMatch(/Agent connected: e2e-agent, since \d/);

    // M5: the state, in the words on screen
    const tools = await (await rpc(url, token, { jsonrpc: '2.0', id: 2, method: 'tools/list' }, session)).json();
    expect(tools.result.tools.map((t: { name: string }) => t.name).slice(0, 2)).toEqual(['get_state', 'view_figure']);
    const state = await (await rpc(url, token, { jsonrpc: '2.0', id: 3, method: 'tools/call', params: { name: 'get_state', arguments: {} } }, session)).json();
    const text: string = state.result.content[0].text;
    expect(text).toMatch(/Graph type: XY/);
    expect(text).toMatch(/Calibration: not done/);
    expect(text).toContain((await textOf('tips-bar')).replace('💡', '').trim());

    // M4: the whole figure, and a close-up, without the user's view moving
    const viewBefore = await textOf('view-state');
    const whole = await (await rpc(url, token, { jsonrpc: '2.0', id: 4, method: 'tools/call', params: { name: 'view_figure', arguments: {} } }, session)).json();
    const img = whole.result.content[0];
    expect(img.type).toBe('image');
    const png = Buffer.from(img.data, 'base64');
    expect(png.subarray(1, 4).toString()).toBe('PNG');
    const pngWidth = png.readUInt32BE(16);
    expect(whole.result.content[1].text).toContain(`picture ${pngWidth} ×`);
    const close = await (await rpc(url, token, {
      jsonrpc: '2.0', id: 5, method: 'tools/call',
      params: { name: 'view_figure', arguments: { region: { x: 10, y: 10, width: 50, height: 40 }, zoom: 4 } },
    }, session)).json();
    expect(Buffer.from(close.result.content[0].data, 'base64').readUInt32BE(16)).toBe(200);
    expect(await textOf('view-state')).toBe(viewBefore);

    // M3: Disconnect, and the way back, both on screen
    await page.getByTestId('agent-disconnect').click();
    await expect.poll(() => textOf('agent-strip-text')).toMatch(/Agent disconnected/);
    expect((await rpc(url, token, { jsonrpc: '2.0', id: 6, method: 'tools/list' }, session)).status).toBe(404);
    expect((await rpc(url, token, { jsonrpc: '2.0', id: 7, method: 'initialize', params: { clientInfo: { name: 'e2e-agent' } } })).status).toBe(403);
    await page.getByTestId('agent-allow-reconnect').click();
    expect((await rpc(url, token, { jsonrpc: '2.0', id: 8, method: 'initialize', params: { clientInfo: { name: 'e2e-agent' } } })).status).toBe(200);

    // M1: turned off, nothing listens and the strip goes
    await openSettings();
    await page.getByTestId('setting-agentsEnabled').uncheck();
    await page.getByTestId('setting-agents-address').waitFor({ state: 'detached' });
    await expect(rpc(url, token, { jsonrpc: '2.0', id: 9, method: 'initialize', params: {} })).rejects.toThrow();
    await page.getByTestId('agent-strip').waitFor({ state: 'detached', timeout: 5000 });
  }, 90000);

  // ⚑ v2.8 (docs/v2.8-mcp-cases.md A3, A5, A7, A15 to A17; David 2026-11-09): an agent extracts a figure end to end through
  // the server, and the person's only part is to check the points it placed and press Calibrate, when the screen says so
  it('A15-A17, A5, A7: an agent captures, picks the type and detects the axes; the person checks and presses Calibrate; the agent finds the legend and auto-extracts every blend onto its own curve', async () => {
    const t = JSON.parse(fs.readFileSync(path.join(REPO_ROOT, 'samples', 'xy-multiseries-modulus.truth.json'), 'utf8')) as {
      series: { name: string; points: { x: number; y: number }[] }[];
    };
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-agent-walk-'));
    fs.copyFileSync(path.join(REPO_ROOT, 'samples', 'xy-multiseries-modulus.png'), path.join(folder, 'modulus.png'));
    await resetWorkspace('xy');
    await openSettings();
    await page.getByTestId('setting-agentsEnabled').check();
    await page.getByTestId('setting-agents-address').waitFor({ state: 'visible', timeout: 10000 });
    const url = (await textOf('setting-agents-address')).trim();
    const token = /Bearer ([0-9a-f]+)/.exec(await textOf('setting-agents-config'))![1]!;
    try {
      await app.evaluate(({ dialog }, p) => { dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] }); }, folder);
      await page.getByTestId('setting-agentFolder-choose').click();
      await expect.poll(() => textOf('setting-agentFolder')).toBe(folder);
    } finally {
      await app.evaluate(({ dialog }, p) => { dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] }); }, SAMPLE_IMAGE);
    }
    await closeSettings();
    const init = await rpc(url, token, { jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'e2e-agent', version: '1' } } });
    const mcp = init.headers.get('mcp-session-id')!;
    let id = 10;
    const call = async (name: string, args: unknown = {}) => {
      const j = await (await rpc(url, token, { jsonrpc: '2.0', id: id++, method: 'tools/call', params: { name, arguments: args } }, mcp)).json();
      const r = j.result as { isError?: boolean; content: { type: string; text?: string }[] };
      return { isError: !!r.isError, text: r.content.filter((c) => c.type === 'text').map((c) => c.text).join('\n') };
    };
    expect((await call('open_figure', { path: 'modulus.png' })).isError).toBe(false);
    await waitForImageFitted();
    // A3: the walk, as get_state says it
    expect((await call('get_state')).text).toMatch(/not captured yet.*capture_figure/s);
    // A15: Capture figure, the whole figure
    const cap = await call('capture_figure');
    expect(cap.isError, cap.text).toBe(false);
    expect(cap.text).toMatch(/Captured the figure \(900 × 700 pixels\)/);
    // A16: the type, by id
    expect((await call('set_graph_type', { type: 'xy' })).text).toMatch(/The graph type is XY/);
    // A3: before the calibration, a data tool is refused
    const early = await call('auto_extract');
    expect(early.isError).toBe(true);
    expect(early.text).toMatch(/not calibrated yet. Run detect_axes/);
    // A17: Automatic axis detection places the points and the data area, and leaves them for the person
    const det = await call('detect_axes');
    expect(det.isError, det.text).toBe(false);
    expect(det.text).toMatch(/X1 at pixel/);
    expect(det.text).toMatch(/Y2 at pixel/);
    expect(det.text).toMatch(/presses Calibrate/);
    expect((await call('auto_extract')).isError).toBe(true);
    // A21: with Agents may calibrate without me off, the agent cannot press it
    expect((await call('calibrate')).text).toMatch(/The user approves the calibration/);
    // gate 4: the person presses Calibrate only once the screen tells them to
    await expect.poll(() => textOf('agent-strip-waiting'), { timeout: 10000 }).toMatch(/Check them, and press Calibrate/);
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    // the calibration is the person's now
    const again = await call('detect_axes');
    expect(again.isError).toBe(true);
    expect(again.text).toMatch(/calibration is the user's/);
    // A5: the legend
    const leg = await call('detect_legend');
    expect(leg.isError, leg.text).toBe(false);
    expect(leg.text).toMatch(/The legend is x \d+ to \d+/);
    // A7: one step, one report line per blend
    const ext = await call('auto_extract');
    expect(ext.isError, ext.text).toBe(false);
    const reported = ext.text.split('\n');
    for (const s of t.series) expect(reported.some((l) => l.startsWith(`${s.name}: 1 line, `) && / \d+ points$/.test(l)), ext.text).toBe(true);
    // every blend lies on its own curve: each truth marker within 1% of the Y span of the series' own line
    for (const s of t.series) {
      const listed = await call('list_points', { series: s.name, count: 5000 });
      expect(listed.isError, listed.text).toBe(false);
      const pts = [...listed.text.matchAll(/→ \(([-\d.e]+), ([-\d.e]+)\)/g)].map((m) => [Number(m[1]), Number(m[2])] as const);
      expect(pts.length, s.name).toBeGreaterThan(50);
      for (const q of s.points) {
        const near = pts.reduce((b, p) => (Math.abs(p[0] - q.x) < Math.abs(b[0] - q.x) ? p : b));
        expect(Math.abs(near[0] - q.x), `${s.name} x ${q.x}`).toBeLessThan(1);
        expect(Math.abs(near[1] - q.y), `${s.name} at x ${q.x}: ${near[1]} vs ${q.y}`).toBeLessThan(35);
      }
    }
    // M11: the agent's last step was the auto-extract, and its own undo takes it all back
    expect((await call('undo')).text).toMatch(/Undid your last step: Auto-extracted all series/);
  }, 300000);

  // ⚑ v2.8 A20 to A24 (David, 2026-11-09: "we also want a fully autonomous route for a extraction pipeline"): with Agents
  // may calibrate without me on, nothing on screen is clicked after Settings
  it('A20-A24: with Agents may calibrate without me on, an agent extracts the figure with no person at all, and says the calibration was not checked by a person', async () => {
    const t = JSON.parse(fs.readFileSync(path.join(REPO_ROOT, 'samples', 'xy-multiseries-modulus.truth.json'), 'utf8')) as {
      series: { name: string; points: { x: number; y: number }[] }[];
    };
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-agent-auto-'));
    fs.copyFileSync(path.join(REPO_ROOT, 'samples', 'xy-multiseries-modulus.png'), path.join(folder, 'modulus.png'));
    fs.copyFileSync(path.join(REPO_ROOT, 'samples', 'xy-multiseries-modulus.png'), path.join(folder, 'modulus-2.png'));
    await resetWorkspace('xy');
    await openSettings();
    await page.getByTestId('setting-agentsEnabled').check();
    await page.getByTestId('setting-agents-address').waitFor({ state: 'visible', timeout: 10000 });
    await page.getByTestId('setting-agentMayCalibrate').check();
    // David, 2026-11-27: turning it on starts agents Automatic, so a pipeline is not stopped after one round
    expect(await page.getByTestId('setting-agentStartMode-automatic').isChecked()).toBe(true);
    await page.getByTestId('setting-agentMaySave').check();
    const url = (await textOf('setting-agents-address')).trim();
    const token = /Bearer ([0-9a-f]+)/.exec(await textOf('setting-agents-config'))![1]!;
    try {
      await app.evaluate(({ dialog }, p) => { dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] }); }, folder);
      await page.getByTestId('setting-agentFolder-choose').click();
      await expect.poll(() => textOf('setting-agentFolder')).toBe(folder);
    } finally {
      await app.evaluate(({ dialog }, p) => { dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] }); }, SAMPLE_IMAGE);
    }
    await closeSettings();
    const init = await rpc(url, token, { jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'e2e-pipeline', version: '1' } } });
    const mcp = init.headers.get('mcp-session-id')!;
    let id = 10;
    const call = async (name: string, args: unknown = {}) => {
      const j = await (await rpc(url, token, { jsonrpc: '2.0', id: id++, method: 'tools/call', params: { name, arguments: args } }, mcp)).json();
      const r = j.result as { isError?: boolean; content: { type: string; text?: string }[] };
      return { isError: !!r.isError, text: r.content.filter((c) => c.type === 'text').map((c) => c.text).join('\n') };
    };
    try {
      for (const [name, args] of [['open_figure', { path: 'modulus.png' }], ['capture_figure', {}], ['set_graph_type', { type: 'xy' }], ['detect_axes', {}]] as const) {
        const r = await call(name, args);
        expect(r.isError, `${name}: ${r.text}`).toBe(false);
      }
      // A21: the agent presses Calibrate itself
      const cal = await call('calibrate');
      expect(cal.isError, cal.text).toBe(false);
      expect(cal.text).toMatch(/No person has checked the calibration/);
      await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
      // A22: said to the agent and on screen
      expect((await call('get_state')).text).toMatch(/Calibration: done by the agent, not checked by a person\./);
      await expect.poll(() => textOf('agent-strip-calibrated')).toMatch(/no person has checked the calibration/);
      // and once calibrated, the calibration steps are refused like the rest
      expect((await call('calibrate')).text).toMatch(/calibration is the user's/);
      expect((await call('detect_legend')).isError).toBe(false);
      const ext = await call('auto_extract');
      expect(ext.isError, ext.text).toBe(false);
      for (const s of t.series) {
        const listed = await call('list_points', { series: s.name, count: 5000 });
        const pts = [...listed.text.matchAll(/→ \(([-\d.e]+), ([-\d.e]+)\)/g)].map((m) => [Number(m[1]), Number(m[2])] as const);
        for (const q of s.points) {
          const near = pts.reduce((b, p) => (Math.abs(p[0] - q.x) < Math.abs(b[0] - q.x) ? p : b));
          expect(Math.abs(near[1] - q.y), `${s.name} at x ${q.x}`).toBeLessThan(35);
        }
      }
      // A25, a pipeline goes on: the next figure waits until this one's data is written, as a person's would
      const early = await call('open_figure', { path: 'modulus-2.png' });
      expect(early.isError).toBe(true);
      expect(early.text).toMatch(/Export it with save_as/);
      const out = await call('export', { format: 'csv', save_as: 'modulus.csv' });
      expect(out.isError, out.text).toBe(false);
      expect(fs.existsSync(path.join(folder, 'modulus.csv'))).toBe(true);
      const next = await call('open_figure', { path: 'modulus-2.png' });
      expect(next.isError, next.text).toBe(false);
      expect(next.text).toMatch(/Opened modulus-2\.png/);
    } finally {
      await openSettings();
      await page.getByTestId('setting-agentMaySave').uncheck();
      await page.getByTestId('setting-agentMayCalibrate').uncheck();
      await page.getByTestId('setting-agentStartMode-rounds').check();
      await page.getByTestId('setting-agentsEnabled').uncheck();
      await closeSettings();
    }
  }, 300000);

  // An agent connected over the real server, with these figures in its folder (the walkthroughs above inline the same)
  async function connectAgent(files: readonly (readonly [string, string])[]) {
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-agent-'));
    for (const [from, as] of files) fs.copyFileSync(path.join(REPO_ROOT, from), path.join(folder, as));
    await resetWorkspace('xy');
    await openSettings();
    await page.getByTestId('setting-agentsEnabled').check();
    await page.getByTestId('setting-agents-address').waitFor({ state: 'visible', timeout: 10000 });
    const url = (await textOf('setting-agents-address')).trim();
    const token = /Bearer ([0-9a-f]+)/.exec(await textOf('setting-agents-config'))![1]!;
    try {
      await app.evaluate(({ dialog }, p) => { dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] }); }, folder);
      await page.getByTestId('setting-agentFolder-choose').click();
      await expect.poll(() => textOf('setting-agentFolder')).toBe(folder);
    } finally {
      await app.evaluate(({ dialog }, p) => { dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] }); }, SAMPLE_IMAGE);
    }
    await closeSettings();
    const init = await rpc(url, token, { jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'e2e-agent', version: '1' } } });
    const mcp = init.headers.get('mcp-session-id')!;
    let id = 10;
    const call = async (name: string, args: unknown = {}) => {
      const j = await (await rpc(url, token, { jsonrpc: '2.0', id: id++, method: 'tools/call', params: { name, arguments: args } }, mcp)).json();
      const r = j.result as { isError?: boolean; content: { type: string; text?: string }[] };
      return { isError: !!r.isError, text: r.content.filter((c) => c.type === 'text').map((c) => c.text).join('\n') };
    };
    const steps = async (list: readonly (readonly [string, unknown])[]) => {
      for (const [name, args] of list) {
        const r = await call(name, args);
        expect(r.isError, `${name}: ${r.text}`).toBe(false);
      }
    };
    const disconnect = async () => {
      await openSettings();
      await page.getByTestId('setting-agentsEnabled').uncheck();
      await closeSettings();
    };
    const image = async (name: string, args: unknown = {}) => {
      const j = await (await rpc(url, token, { jsonrpc: '2.0', id: id++, method: 'tools/call', params: { name, arguments: args } }, mcp)).json();
      return (j.result.content as { type: string; data?: string }[]).find((c) => c.type === 'image')?.data ?? null;
    };
    return { call, steps, disconnect, image };
  }

  // ⚑ v2.8 A11, found by Saluki's drives (2026-11-09): on a heatmap the button is greyed, and the agent's detect_axes
  // still ran and left one stray point
  it('A11: detect_axes where the button is greyed answers the button\'s reason and places nothing', async () => {
    const a = await connectAgent([['samples/heatmap-timecourse.png', 'heatmap.png']]);
    try {
      await a.steps([['open_figure', { path: 'heatmap.png' }], ['capture_figure', {}], ['set_graph_type', { type: 'heatmap' }]]);
      const greyed = await a.call('detect_axes');
      expect(greyed.isError).toBe(true);
      expect(greyed.text).toBe('Reads the axes of an XY, contour, histogram or bar-family figure; this graph type is calibrated by hand. Ask the user to calibrate it.');
      expect(await page.getByTestId('auto-axis-detect').isDisabled()).toBe(true);
      expect(await page.getByTestId('auto-axis-detect').locator('xpath=..').getAttribute('title')).toBe('Reads the axes of an XY, contour, histogram or bar-family figure; this graph type is calibrated by hand.');
      expect((await a.call('get_state')).text).not.toMatch(/C1 × R1 at pixel/);
    } finally {
      await a.disconnect();
    }
  }, 180000);

  // ⚑ v2.8 A11, found by Saluki's drives (2026-11-09): on a calibrated Line chart find_lines said "Calibrate the axes
  // first" and colour_trace gave the Box Plot refusal, while the card greyed both and said why on hover
  it('A11: on a Line chart, the tools the card greys are refused in the hover\'s words, and get_state lists them with their reasons', async () => {
    const a = await connectAgent([['samples/categorical-fibre-modulus.png', 'line.png']]);
    try {
      await a.steps([['open_figure', { path: 'line.png' }], ['capture_figure', {}], ['set_graph_type', { type: 'categorical' }], ['detect_axes', {}]]);
      // the person does what the strip asks: check the points and press Calibrate
      await expect.poll(() => textOf('agent-strip')).toMatch(/press Calibrate/);
      await page.getByTestId('run-calibration').click();
      await expect.poll(async () => (await a.call('get_state')).text).toMatch(/Calibration: done/);
      const LINES_ONLY = 'Only where lines are the record (XY, Contour).';
      const LINE_REASON = 'Auto-extract has nothing to trace here - each category is one click, not a curve or a blob. Place points by hand.';
      expect(await a.call('find_lines', { colour: '#000000' })).toEqual({ isError: true, text: LINES_ONLY });
      expect(await a.call('colour_trace', { colour: '#000000' })).toEqual({ isError: true, text: LINE_REASON });
      expect(await a.call('auto_extract')).toEqual({ isError: true, text: 'No tool on this card reads a series of this graph type by its colour.' });
      // the same words the card gives on hover
      await page.getByTestId('mode-data-extraction').click();
      const hover = (m: string) => page.getByTestId(`extract-tool-${m}`).locator('xpath=..').getAttribute('title');
      expect(await hover('find-lines')).toBe(LINES_ONLY);
      expect(await hover('color-trace')).toBe(LINE_REASON);
      const state = (await a.call('get_state')).text;
      expect(state).toContain(`whose card offers Place points, and greys Auto-extract all series ("No tool on this card reads a series of this graph type by its colour."), Find lines ("${LINES_ONLY}"), Colour trace ("${LINE_REASON}")`);
    } finally {
      await a.disconnect();
    }
  }, 180000);

  // v2.8 C1 to C9 (docs/v2.8-mcp-cases.md; David 2026-11-29): the agent fits a curve, computes geometry and measures,
  // and what it is told is what the cards show the person
  it('C1/C4/C5/C7/C8/C9: the agent\'s curve fit, geometry and measurements land in the cards, in the words the agent is told', async () => {
    const a = await connectAgent([['samples/xy-multiseries-modulus.png', 'xy.png']]);
    try {
      // the person lets it go on by itself, from the strip
      await a.call('get_state');
      await page.getByTestId('agent-mode-automatic').click();
      await a.steps([['open_figure', { path: 'xy.png' }], ['capture_figure', {}], ['set_graph_type', { type: 'xy' }], ['detect_axes', {}]]);
      await expect.poll(() => textOf('agent-strip')).toMatch(/press Calibrate/);
      await page.getByTestId('run-calibration').click();
      await expect.poll(async () => (await a.call('get_state')).text).toMatch(/Calibration: done/);
      // the rail's fold-out tools are on the list the agent is told, so it can point the person to them (qwen36, 2026-11-29)
      expect((await a.call('get_state')).text).toMatch(/The user's tools on screen \(the left rail, top to bottom\): .*Curve Fit.*Geometry/);
      await a.steps([['place_points', { series: 1, points: [{ x: 200, y: 500 }, { x: 300, y: 450 }, { x: 400, y: 410 }, { x: 500, y: 350 }, { x: 600, y: 300 }] }]]);

      // David 2026-11-29: a mark can name a data point and lands on its pixel; get_state gives the size of one pixel
      const pointed = await a.call('point_out', { marks: [{ point: { series: 1, point: 3 }, say: 'this point' }] });
      expect(pointed.text).toMatch(/1\. point 3 of series \[1\] "Series 1", at pixel \(40\d, 41\d\): "this point"/);
      await expect.poll(async () => (await agentMagenta({ px: 400, py: 410, r: 30 })).close).toBeGreaterThan(20);
      expect((await a.call('get_state')).text).toMatch(/One figure pixel is about [\d.]+ in X and [\d.]+ in Y here/);
      await page.keyboard.press('Escape');

      // C1: the fit, and the card shows the equation and statistics the agent was told
      const fit = await a.call('curve_fit', { series: 1, model: 'polynomial', degree: 1 });
      expect(fit.isError, fit.text).toBe(false);
      await page.getByTestId('curve-fit-equation').waitFor({ state: 'visible' });
      const [, equation, stats] = fit.text.split('\n');
      expect(await textOf('curve-fit-equation')).toBe(equation);
      expect(await textOf('curve-fit-output')).toContain(stats);
      // C4: get_state names it
      expect((await a.call('get_state')).text).toContain(`curve fit ${equation}`);
      // review 2026-11-30: the card's controls follow the agent's fit, and a refusal the person got goes, as after an
      // undo; otherwise Run would quietly replace the agent's fit with what the controls still say
      await page.getByTestId('curve-fit-trigger').click();
      await page.getByTestId('curve-fit-restrict').check();
      await page.getByTestId('curve-fit-run').click();
      await page.getByTestId('curve-fit-error').waitFor({ state: 'visible' });
      expect((await a.call('curve_fit', { series: 1, model: 'polynomial', degree: 2 })).isError).toBe(false);
      await expect.poll(() => page.getByTestId('curve-fit-degree').inputValue()).toBe('2');
      expect(await page.getByTestId('curve-fit-restrict').isChecked()).toBe(false);
      expect(await page.getByTestId('curve-fit-error').count()).toBe(0);
      await page.keyboard.press('Escape');
      await page.getByTestId('curve-fit-run').waitFor({ state: 'hidden' });

      // C8: geometry, and the card's summary
      const geo = await a.call('geometry', { series: 1 });
      expect(geo.isError, geo.text).toBe(false);
      await page.getByTestId('geometry-summary').waitFor({ state: 'visible' });
      expect((await page.getByTestId('geometry-summary').innerText()).replace(/\s+/g, ' ')).toBe(geo.text.split('\n').slice(1).join(' '));

      // C5: a distance, in pixels until a scale is set, in the Measurements card
      const d = await a.call('measure', { kind: 'distance', points: [{ x: 100, y: 100 }, { x: 400, y: 100 }] });
      expect(d.text).toMatch(/^Measured a distance: 300(\.0+)? px/);
      await expect.poll(() => textOf('measurements-panel')).toMatch(/300(\.0+)? px/);
      // C7: set_scale, and the distance already taken reads in it
      const sc = await a.call('set_scale', { from: { x: 100, y: 100 }, to: { x: 400, y: 100 }, distance: 30, unit: 'mm' });
      expect(sc.text).toBe('Scale set: 1 px = 0.1 mm. Distances and areas now read in it, those already measured included.');
      await expect.poll(() => textOf('measurements-panel')).toMatch(/30(\.0+)? mm/);
      // C9: get_state lists them, as the card does
      const st = (await a.call('get_state')).text;
      expect(st).toMatch(/Measurements \(1, newest first, as the Measurements card lists them\):\n {2}- distance: 30(\.0+)? mm/);
      expect(st).toContain('Measure scale: 1 px = 0.1 mm.');
      // C6: a refusal in the tool's words, nothing recorded
      expect(await a.call('measure', { kind: 'area', points: [{ x: 1, y: 1 }, { x: 5, y: 5 }] })).toEqual({ isError: true, text: 'Place at least 3 points to close an area.' });
      // review 2026-11-30: "an angle", not "a angle"
      expect((await a.call('measure', { kind: 'angle', points: [{ x: 100, y: 100 }, { x: 200, y: 100 }, { x: 100, y: 200 }] })).text).toMatch(/^Measured an angle: 90/);
      // review 2026-11-30: the agent's pixels snap to a data point as a click does at 100%, whatever the person's zoom;
      // zoomed out, a click's 12 screen pixels reach much further on the figure
      await page.getByTestId('zoom-controls-button').click();
      for (let i = 0; i < 4; i++) await page.getByTestId('zoom-out').click();
      await page.keyboard.press('Escape');
      const scale = Number(/scale: ([\d.]+)/.exec(await textOf('view-state'))![1]);
      expect(scale, 'zoomed out far enough that the snap would reach 18 px').toBeLessThan(12 / 18);
      // 18 px right of point 1 at (200, 500), to 300 px further right, where no point is
      expect((await a.call('measure', { kind: 'distance', points: [{ x: 218, y: 500 }, { x: 518, y: 500 }] })).text).toMatch(/^Measured a distance: 30(\.0+)? mm/);
    } finally {
      // a card or menu left open by a failing step would block disconnect's own clicks and hide that failure
      await page.keyboard.press('Escape');
      await page.keyboard.press('Escape');
      await a.disconnect();
    }
  }, 180000);

  // v2.8 P1 to P11 (docs/v2.8-mcp-cases.md, "The agent points at things"): numbered magenta marks the person and the
  // agent can both refer to, which latch like the Alt badges
  /** The agent's magenta on the overlay: how many pixels, and how many within r CSS pixels of a figure pixel. */
  async function agentMagenta(near?: { px: number; py: number; r: number }) {
    const vs = await textOf('view-state');
    const [, scale, ox, oy] = /scale: ([\d.]+), offset: \(([-\d.]+), ([-\d.]+)\)/.exec(vs)!.map(Number) as number[];
    const at = near ? { x: ox! + near.px * scale!, y: oy! + near.py * scale!, r: near.r } : null;
    return page.evaluate((a) => {
      let all = 0, close = 0;
      for (const c of Array.from(document.querySelectorAll('.konvajs-content canvas')) as HTMLCanvasElement[]) {
        const ratio = c.width / Math.max(1, c.clientWidth);
        const d = c.getContext('2d')!.getImageData(0, 0, c.width, c.height).data;
        for (let y = 0; y < c.height; y++) for (let x = 0; x < c.width; x++) {
          const i = (y * c.width + x) * 4;
          if (d[i]! > 220 && d[i + 1]! < 60 && d[i + 2]! > 160 && d[i + 3]! > 200) {
            all++;
            if (a && Math.hypot(x / ratio - a.x, y / ratio - a.y) <= a.r) close++;
          }
        }
      }
      return { all, close };
    }, at);
  }

  it('P1/P2/P5/P6/P11: the agent\'s marks show numbered in magenta, stay on their pixel through a zoom and a pan, the strip gives its sentences, and view_figure shows them too', async () => {
    const a = await connectAgent([['samples/bar-tensile-strength.png', 'bars.png']]);
    try {
      await a.steps([['open_figure', { path: 'bars.png' }], ['capture_figure', {}]]);
      const [, w, h] = /, (\d+) × (\d+) pixels\./.exec((await a.call('get_state')).text)!.map(Number) as number[];
      const spot = { x: Math.round(w! / 2), y: Math.round(h! / 2) };
      expect(await page.getByTestId('agent-marks').count()).toBe(0);
      expect((await agentMagenta()).all).toBe(0);
      const shown = await a.call('point_out', { marks: [
        { at: spot, say: 'the middle of the figure' },
        { region: { x: 10, y: 10, width: 60, height: 40 }, say: 'the top-left corner' },
      ] });
      expect(shown.isError).toBe(false);
      expect(shown.text).toContain(`The person sees 2 marks on the figure, numbered in magenta, and your sentences in the agent strip:\n  1. at pixel (${spot.x}, ${spot.y}): "the middle of the figure"\n  2. x 10 to 70, y 10 to 50: "the top-left corner"`);
      // P5: the sentences are in the strip, by number
      await expect.poll(() => textOf('agent-marks-text')).toBe('The agent is pointing at 2 things on the figure. 1. the middle of the figure · 2. the top-left corner A key press or a click takes them down; a pan or a zoom leaves them up.');
      // P1: magenta at the spot
      await expect.poll(async () => (await agentMagenta({ px: spot.x, py: spot.y, r: 30 })).close).toBeGreaterThan(20);
      // P2: a zoom leaves them up, on their figure pixel
      await page.mouse.move(canvasBox.x + canvasBox.width / 3, canvasBox.y + canvasBox.height / 3);
      await page.mouse.wheel(0, -300);
      await page.waitForTimeout(200);
      expect(await page.getByTestId('agent-marks').count()).toBe(1);
      expect((await agentMagenta({ px: spot.x, py: spot.y, r: 30 })).close).toBeGreaterThan(20);
      // P3 (David 2026-11-28): a drag to pan leaves them up too
      const viewBefore = await textOf('view-state');
      await page.mouse.move(canvasBox.x + canvasBox.width / 2, canvasBox.y + canvasBox.height / 2);
      await page.mouse.down({ button: 'middle' });
      await page.mouse.move(canvasBox.x + canvasBox.width / 2 + 60, canvasBox.y + canvasBox.height / 2 + 40, { steps: 5 });
      await page.mouse.up({ button: 'middle' });
      expect(await textOf('view-state')).not.toBe(viewBefore);
      expect(await page.getByTestId('agent-marks').count()).toBe(1);
      expect((await agentMagenta({ px: spot.x, py: spot.y, r: 30 })).close).toBeGreaterThan(20);
      // P11: the agent is told they are up
      expect((await a.call('get_state')).text).toContain('Your marks on the figure: 2, up.');
      // P6: the agent sees them in view_figure
      const png = await a.image('view_figure', { region: { x: spot.x - 40, y: spot.y - 40, width: 80, height: 80 }, zoom: 1 });
      const magentaInPicture = await page.evaluate(async (data) => {
        const img = new Image();
        img.src = `data:image/png;base64,${data}`;
        await img.decode();
        const c = document.createElement('canvas');
        c.width = img.width; c.height = img.height;
        const ctx = c.getContext('2d')!;
        ctx.drawImage(img, 0, 0);
        const d = ctx.getImageData(0, 0, c.width, c.height).data;
        let n = 0;
        for (let i = 0; i < d.length; i += 4) if (d[i]! > 220 && d[i + 1]! < 60 && d[i + 2]! > 160) n++;
        return n;
      }, png!);
      expect(magentaInPicture).toBeGreaterThan(5);
    } finally {
      await a.disconnect();
    }
  }, 120000);

  it('P3/P4/P7/P9/P11: a key press or a click takes the agent\'s marks down and the agent is told; a new call replaces them; a refused call shows nothing', async () => {
    const a = await connectAgent([['samples/bar-tensile-strength.png', 'bars.png']]);
    try {
      await a.steps([['open_figure', { path: 'bars.png' }], ['capture_figure', {}]]);
      const [, w, h] = /, (\d+) × (\d+) pixels\./.exec((await a.call('get_state')).text)!.map(Number) as number[];
      // P7, P9: refused, and nothing shows
      expect(await a.call('point_out', { marks: [{ at: { x: w! + 5, y: 5 }, say: 'off the edge' }] }))
        .toEqual({ isError: true, text: `Mark 1 is outside the figure (x 0 to ${w}, y 0 to ${h}); nothing is shown.` });
      const ten = Array.from({ length: 10 }, (_, i) => ({ at: { x: 5 + i, y: 5 }, say: `mark ${i + 1}` }));
      expect(await a.call('point_out', { marks: ten }))
        .toEqual({ isError: true, text: '10 marks is more than the 9 the person can tell apart; nothing is shown.' });
      expect(await page.getByTestId('agent-marks').count()).toBe(0);
      expect((await agentMagenta()).all).toBe(0);
      expect((await a.call('get_state')).text).not.toContain('Your marks on the figure');

      // P3: a key press takes them down, as the strip says
      await a.steps([['point_out', { marks: [{ at: { x: 20, y: 20 }, say: 'here' }, { at: { x: 40, y: 40 }, say: 'and here' }] }]]);
      await expect.poll(() => textOf('agent-marks-text')).toMatch(/A key press or a click takes them down/);
      await page.keyboard.press('Escape');
      await page.getByTestId('agent-marks').waitFor({ state: 'detached', timeout: 3000 });
      expect((await agentMagenta()).all).toBe(0);
      // P11: and the agent is told
      expect((await a.call('get_state')).text).toContain('Your marks on the figure: taken down by the person.');

      // P4: a new call replaces, and a click takes them down
      await a.steps([['point_out', { marks: [{ at: { x: 20, y: 20 }, say: 'here' }, { at: { x: 40, y: 40 }, say: 'and here' }] }]]);
      await a.steps([['point_out', { marks: [{ at: { x: 30, y: 30 }, say: 'only this one' }] }]]);
      await expect.poll(() => textOf('agent-marks-text')).toMatch(/^The agent is pointing at 1 thing on the figure\. 1\. only this one /);
      expect((await a.call('get_state')).text).toContain('Your marks on the figure: 1, up.');
      await page.getByTestId('agent-marks-text').click();
      await page.getByTestId('agent-marks').waitFor({ state: 'detached' });
      expect((await a.call('get_state')).text).toContain('Your marks on the figure: taken down by the person.');

      // code review 2026-11-28: the click that brings the window forward is the person coming to look; the next one
      // takes them down
      await a.steps([['point_out', { marks: [{ at: { x: 30, y: 30 }, say: 'look here' }] }]]);
      await expect.poll(() => textOf('agent-marks-text')).toMatch(/look here/);
      await page.evaluate(() => window.dispatchEvent(new Event('focus')));
      await page.getByTestId('agent-marks-text').click();
      expect(await page.getByTestId('agent-marks').count()).toBe(1);
      await page.waitForTimeout(600);
      await page.getByTestId('agent-marks-text').click();
      await page.getByTestId('agent-marks').waitFor({ state: 'detached' });
      // P3: switching to another window takes them down
      await a.steps([['point_out', { marks: [{ at: { x: 30, y: 30 }, say: 'look here' }] }]]);
      await expect.poll(() => textOf('agent-marks-text')).toMatch(/look here/);
      await page.evaluate(() => window.dispatchEvent(new Event('blur')));
      await page.getByTestId('agent-marks').waitFor({ state: 'detached' });

      // code review 2026-11-28: with PlotTracer's marks hidden (the eye button), the agent's still show
      await page.getByTestId('toggle-marks').click();
      await a.steps([['point_out', { marks: [{ at: { x: 30, y: 30 }, say: 'look here' }] }]]);
      await expect.poll(async () => (await agentMagenta({ px: 30, py: 30, r: 30 })).close).toBeGreaterThan(20);
      await page.getByTestId('toggle-marks').click();
    } finally {
      await a.disconnect();
    }
  }, 120000);

  // v2.8 A12: on a PDF page with a drawn figure, the agent's Colour trace and Auto-extract read the drawing, exactly as
  // the user's do (V21 covers Find lines and what get_state says the figure is)
  const VFIX_REL = path.join('engine', '__tests__', 'fixtures', 'vector');
  async function agentOnDrawn(file: string) {
    const a = await connectAgent([[path.join(VFIX_REL, file), file]]);
    await a.steps([['open_figure', { path: file }], ['capture_figure', {}], ['set_graph_type', { type: 'xy' }], ['detect_axes', {}]]);
    // the person does what the strip asks
    await expect.poll(() => textOf('agent-strip')).toMatch(/press Calibrate/);
    await page.getByTestId('run-calibration').click();
    await expect.poll(async () => (await a.call('get_state')).text).toMatch(/Calibration: done/);
    return a;
  }

  it('A12: on a drawn scatter, the agent\'s colour_trace reads the markers from the drawing, as the card\'s does (V15)', async () => {
    const a = await agentOnDrawn('markers-scatter.pdf');
    try {
      expect((await a.call('get_state')).text).toContain('The calibration card says: "Drawn as vectors in the PDF');
      const traced = await a.call('colour_trace', { colour: '#d62728', shape: 'scatter' });
      // the words and the count the card gives the person in V15: 25 red markers and the legend's sample
      expect(traced).toEqual({ isError: false, text: 'Read from the figure’s drawing: placed 26 points (one per marker).' });
    } finally {
      await a.disconnect();
    }
  }, 180000);

  it('A12: on a drawn line chart with a legend, the agent\'s auto_extract reads the drawing, as the card\'s does', async () => {
    const a = await agentOnDrawn('lines-legend-colour.pdf');
    try {
      expect((await a.call('detect_legend')).isError).toBe(false);
      const ext = await a.call('auto_extract');
      expect(ext.isError, ext.text).toBe(false);
      // the series named from the drawn legend, each with its line's 80 drawn vertices (the truth file's count), which a
      // read of the pixels would not give
      expect(ext.text).toBe('Control: 1 line, 80 points\nTreated: 1 line, 80 points\nUndo takes the whole read back.');
      // and the agent was told what the card tells the person, line for line
      const said = await page.getByTestId('auto-extract-said').locator('span').allInnerTexts();
      expect(ext.text.split('\n')).toEqual(said);
      expect((await a.call('get_state')).text).toMatch(/\[1\] "Control" - 80 points[\s\S]*\[2\] "Treated" - 80 points/);
    } finally {
      await a.disconnect();
    }
  }, 180000);

  // v2.8 A18: detection that fixes no point - the card's sentence, nothing placed, and the user calibrates by hand
  it('A18: where detection fixes no calibration point, detect_axes gives the card\'s sentence, places nothing, and says the user calibrates by hand', async () => {
    const a = await connectAgent([['samples/xy-multiseries-modulus.png', 'modulus.png']]);
    try {
      await a.steps([['open_figure', { path: 'modulus.png' }], ['capture_figure', {}], ['set_graph_type', { type: 'xy' }]]);
      // the detector finds nothing on this figure, as on a figure it cannot read
      await app.evaluate(({ ipcMain }) => {
        ipcMain.removeHandler('figdet:detect');
        ipcMain.handle('figdet:detect', async () => ({ detections: [] }));
      });
      const r = await a.call('detect_axes');
      expect(r.isError).toBe(true);
      expect(r.text).toBe('The card says: "No calibration points could be fixed on this figure - place them by hand: click a point’s chip, then the figure." No tool places a calibration point: ask the user to calibrate the figure by hand, then call get_state.');
      // the same sentence on screen, with the warning triangle, and no chip filled
      expect(await textOf('tips-bar')).toMatch(/No calibration points could be fixed on this figure/);
      expect(await page.getByTestId('tips-bar-warning').count()).toBe(1);
      expect((await a.call('get_state')).text).not.toMatch(/Placed so far/);
    } finally {
      await a.disconnect();
    }
  }, 180000);

  // v2.8 A9: fill_region is Data extraction ▸ Fill a region, at a pixel on the curve, one step
  it('A9: fill_region fills the curve under a pixel into the series named, read as the card reads it, and one undo takes it back', async () => {
    const truth = JSON.parse(fs.readFileSync(path.join(REPO_ROOT, 'samples', 'xy-stress-strain.truth.json'), 'utf8')) as { calibration: { anchors: Record<'x1' | 'x2' | 'y2', { px: number; py: number; value: number }> }; series: { points: { x: number; y: number }[] }[] };
    const { x1, x2, y2 } = truth.calibration.anchors;
    const curve = truth.series[0]!.points;
    // a point on the curve, as a figure pixel through the truth's own anchors
    const on = curve[Math.floor(curve.length / 3)]!;
    const at = { x: Math.round(x1.px + ((on.x - x1.value) / (x2.value - x1.value)) * (x2.px - x1.px)), y: Math.round(x1.py + (on.y / y2.value) * (y2.py - x1.py)) };
    const a = await connectAgent([['samples/xy-stress-strain.png', 'stress.png']]);
    try {
      await a.steps([['open_figure', { path: 'stress.png' }], ['capture_figure', {}], ['set_graph_type', { type: 'xy' }], ['detect_axes', {}]]);
      await expect.poll(() => textOf('agent-strip')).toMatch(/press Calibrate/);
      await page.getByTestId('run-calibration').click();
      await expect.poll(async () => (await a.call('get_state')).text).toMatch(/Calibration: done/);
      const filled = await a.call('fill_region', { series: 1, at });
      expect(filled.isError, filled.text).toBe(false);
      expect(filled.text).toMatch(/^Filled the region at pixel \(\d+, \d+\): \d+ points, read as a curve\.\nInto series \[1\]/);
      const listed = await a.call('list_points', { series: 1, count: 5000 });
      const pts = [...listed.text.matchAll(/→ \(([-\d.e]+), ([-\d.e]+)\)/g)].map((m) => [Number(m[1]), Number(m[2])] as const);
      expect(pts.length).toBeGreaterThan(20);
      // each filled point lies on the curve: within 2% of the Y span of the truth between its neighbours
      const truthAt = (x: number) => {
        const k = Math.max(1, curve.findIndex((q) => q.x >= x));
        const p0 = curve[k - 1]!, p1 = curve[Math.min(k, curve.length - 1)]!;
        return p1.x === p0.x ? p0.y : p0.y + ((x - p0.x) / (p1.x - p0.x)) * (p1.y - p0.y);
      };
      // ⚠️ Except where this figure's curve runs into the plot's right-hand frame line at x = 15: the fill follows the
      // frame there, as the card's Fill a region does for a person (the same path), so that column is left out
      const offCurve = pts.filter(([x, y]) => Math.abs(y - truthAt(x)) >= 0.02 * y2.value);
      expect(offCurve.every(([x]) => x > 14.95), JSON.stringify(offCurve.slice(0, 5))).toBe(true);
      expect(pts.length - offCurve.length).toBeGreaterThan(400);
      const undone = await a.call('undo');
      expect(undone.text).toMatch(/Undid your last step: Filled a region/);
      expect((await a.call('list_points', { series: 1 })).text).toMatch(/no points/);
    } finally {
      await a.disconnect();
    }
  }, 180000);

  // ⚑ v2.8 A17, found by Saluki's drives (2026-11-09): on the stacked sample the value axis is not read, the agent was told
  // only what was placed, and it said the axis ran 0 to 350
  it('A17: where detection fixes only some points, detect_axes names the ones it did not place', async () => {
    const a = await connectAgent([['samples/bar-stacked-cost.png', 'stacked.png']]);
    try {
      await a.steps([['open_figure', { path: 'stacked.png' }], ['capture_figure', {}], ['set_graph_type', { type: 'stacked' }]]);
      const partly = await a.call('detect_axes');
      expect(partly.isError, partly.text).toBe(false);
      expect(partly.text).toMatch(/placed: Cat 1 at pixel/);
      expect(partly.text).toMatch(/Not placed: P1, P2\. Detection could not fix them, and no tool places a calibration point: ask the user to place them and press Calibrate\./);
      expect(await page.getByTestId('calib-chip-p1').innerText()).toMatch(/click image/); // its chip is still empty
    } finally {
      await a.disconnect();
    }
  }, 180000);

  it('V21: an agent hears what the figure is, in the card\'s words, and its find_lines reads the drawing as the user\'s does', async () => {
    const VF = path.join(REPO_ROOT, 'engine', '__tests__', 'fixtures', 'vector');
    const vt = JSON.parse(fs.readFileSync(path.join(VF, 'lines-cross.truth.json'), 'utf8')) as { box: number[]; lines: { points: [number, number][] }[] };
    const img = (p: readonly number[]) => [p[0]! * 6, (216 - p[1]!) * 6] as const; // the app renders this page at 6x
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-agent-vector-'));
    fs.copyFileSync(path.join(VF, 'lines-cross.pdf'), path.join(folder, 'lines-cross.pdf'));
    const imageToLocal = async (x: number, y: number) => {
      const m = /scale: ([\d.]+), offset: \(([-\d.]+), ([-\d.]+)\)/.exec((await textOf('view-state')) ?? '')!;
      return { lx: Number(m[2]) + x * Number(m[1]), ly: Number(m[3]) + y * Number(m[1]) };
    };
    const clickImagePixel = async (x: number, y: number) => {
      const { lx, ly } = await imageToLocal(x, y);
      await clickAt(lx, ly);
    };
    await resetWorkspace('xy');
    await openSettings();
    await page.getByTestId('setting-agentsEnabled').check();
    await page.getByTestId('setting-agents-address').waitFor({ state: 'visible', timeout: 10000 });
    const url = (await textOf('setting-agents-address')).trim();
    const token = /Bearer ([0-9a-f]+)/.exec(await textOf('setting-agents-config'))![1]!;
    try {
      await app.evaluate(({ dialog }, p) => { dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] }); }, folder);
      await page.getByTestId('setting-agentFolder-choose').click();
      await expect.poll(() => textOf('setting-agentFolder')).toBe(folder);
    } finally {
      await app.evaluate(({ dialog }, p) => { dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] }); }, SAMPLE_IMAGE);
    }
    await closeSettings();
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
    const init = await rpc(url, token, { jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'e2e-agent', version: '1' } } });
    const session = init.headers.get('mcp-session-id')!;
    let id = 10;
    const call = async (name: string, args: unknown = {}) => {
      const j = await (await rpc(url, token, { jsonrpc: '2.0', id: id++, method: 'tools/call', params: { name, arguments: args } }, session)).json();
      const r = j.result as { isError?: boolean; content: { type: string; text?: string }[] };
      return { isError: !!r.isError, text: r.content.filter((c) => c.type === 'text').map((c) => c.text).join('\n') };
    };
    expect((await call('open_figure', { path: 'lines-cross.pdf' })).isError).toBe(false);
    await waitForImageFitted();
    // the person captures and calibrates where the prompts say (gate 4)
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(150);
    const [bx0, by0, bx1, by1] = vt.box as [number, number, number, number];
    const o = img([bx0, by0]), xr = img([bx1, by0]), yt = img([bx0, by1]);
    // the walk starts with the data area, as its prompt says (v2.7)
    await expect.poll(() => textOf('tips-bar')).toMatch(/Mark the data area/);
    await markDataAreaImage(o[0], yt[1], xr[0], o[1]);
    await clickImagePixel(o[0], o[1]);
    await confirmValue('0');
    await clickImagePixel(xr[0], xr[1]);
    await confirmValue('10');
    await confirmValue('0');
    await clickImagePixel(yt[0], yt[1]);
    await confirmValue('10');
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    // V21: get_state carries the card's own line
    await expect.poll(async () => (await call('get_state')).text, { timeout: 10000 }).toContain('The calibration card says: "Drawn as vectors in the PDF: Find lines reads its lines from the drawing."');
    // and the agent's find_lines reads the drawing, exactly as the person's would
    const found = await call('find_lines', { colour: '#000000' });
    expect(found.isError).toBe(false);
    expect(found.text).toMatch(/The Find lines card says: "Read from the figure’s drawing: 3 lines found, 0 gaps bridged/);
    await openSettings();
    await page.getByTestId('setting-agentsEnabled').uncheck();
    await closeSettings();
  }, 120000);

  it('M6-M11 an agent opens a figure from the chosen folder, waits while the person calibrates, then places, finds, corrects, undoes and exports - each step on screen and one Undo entry', async () => {
    const FIG = 'xy-multiseries-modulus';
    const truth = JSON.parse(fs.readFileSync(path.join(REPO_ROOT, 'samples', `${FIG}.truth.json`), 'utf8')) as {
      calibration: { anchors: Record<'x1' | 'x2' | 'y1' | 'y2', { px: number; py: number; value: number }> };
      series: { name: string; points: { x: number; y: number }[] }[];
    };
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-agent-figures-'));
    fs.copyFileSync(path.join(REPO_ROOT, 'samples', `${FIG}.png`), path.join(folder, `${FIG}.png`));
    const realFolder = fs.realpathSync(folder);
    const imageToLocal = async (x: number, y: number) => {
      const m = /scale: ([\d.]+), offset: \(([-\d.]+), ([-\d.]+)\)/.exec((await textOf('view-state')) ?? '')!;
      return { lx: Number(m[2]) + x * Number(m[1]), ly: Number(m[3]) + y * Number(m[1]) };
    };
    const clickImagePixel = async (x: number, y: number) => {
      const { lx, ly } = await imageToLocal(x, y);
      await clickAt(lx, ly);
    };

    await resetWorkspace('xy');
    await openSettings();
    // S13: the folder and saving rows are not there until agents are on
    expect(await page.getByTestId('setting-row-agentFolder').count()).toBe(0);
    await page.getByTestId('setting-agentsEnabled').check();
    await page.getByTestId('setting-agents-address').waitFor({ state: 'visible', timeout: 10000 });
    const url = (await textOf('setting-agents-address')).trim();
    const token = /Bearer ([0-9a-f]+)/.exec(await textOf('setting-agents-config'))![1]!;
    // M6: the folder is chosen with the system's folder picker, which the button opens
    expect(await textOf('setting-agentFolder')).toMatch(/None chosen/);
    try {
      await app.evaluate(({ dialog }, p) => { dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] }); }, folder);
      await page.getByTestId('setting-agentFolder-choose').click();
      await expect.poll(() => textOf('setting-agentFolder')).toBe(folder);
    } finally {
      await app.evaluate(({ dialog }, p) => { dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] }); }, SAMPLE_IMAGE);
    }
    await page.getByTestId('setting-agentMaySave').check();
    await closeSettings();
    // a fresh document, so opening one discards nothing
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();

    const init = await rpc(url, token, { jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'e2e-agent', version: '1' } } });
    const session = init.headers.get('mcp-session-id')!;
    let id = 10;
    const call = async (name: string, args: unknown = {}) => {
      const j = await (await rpc(url, token, { jsonrpc: '2.0', id: id++, method: 'tools/call', params: { name, arguments: args } }, session)).json();
      const r = j.result as { isError?: boolean; content: { type: string; text?: string }[] };
      return { isError: !!r.isError, text: r.content.filter((c) => c.type === 'text').map((c) => c.text).join('\n'), images: r.content.filter((c) => c.type === 'image').length };
    };

    // M6: the folder, and nothing outside it
    expect((await call('list_folder')).text).toContain(`${FIG}.png`);
    const outside = await call('open_figure', { path: '../x.png' });
    expect(outside.isError).toBe(true);
    expect(outside.text).toContain(realFolder);
    const opened = await call('open_figure', { path: `${FIG}.png` });
    expect(opened.text).toMatch(/Opened xy-multiseries-modulus\.png \(900 × 700 pixels\)/);

    // M7: refused until the person has calibrated, and the screen says an agent waits
    const early = await call('place_points', { series: 1, points: [{ x: 232, y: 105 }] });
    expect(early.isError).toBe(true);
    expect(early.text).toMatch(/not calibrated yet. Run detect_axes/);
    expect(await textOf('agent-strip-waiting')).toMatch(/waiting for you to calibrate this figure/);

    // the person calibrates where the prompts say (gate 4)
    expect(await textOf('tips-bar')).toMatch(/then press Capture/);
    await page.getByTestId('capture-figure').click();
    await page.waitForTimeout(150);
    const a = truth.calibration.anchors;
    // the walk starts with the data area, as its prompt says (v2.7)
    expect(await textOf('tips-bar')).toMatch(/Mark the data area/);
    await markDataAreaImage(a.x1.px, a.y2.py, a.x2.px, a.x1.py);
    expect(await textOf('tips-bar')).toMatch(/X1: Click a labelled tick mark on the X axis/);
    await clickImagePixel(a.x1.px, a.x1.py);
    await confirmValue(String(a.x1.value));
    expect(await textOf('tips-bar')).toMatch(/X2: Click a second labelled tick mark on the X axis/);
    await clickImagePixel(a.x2.px, a.x2.py);
    await confirmValue(String(a.x2.value));
    expect(await textOf('tips-bar')).toMatch(/Y1: the X1 corner again, reused for you/);
    await confirmValue(String(a.y1.value));
    expect(await textOf('tips-bar')).toMatch(/Y2: Click a second labelled tick mark on the Y axis/);
    await clickImagePixel(a.y2.px, a.y2.py);
    await confirmValue(String(a.y2.value));
    await page.getByTestId('run-calibration').click();
    await expect.poll(() => textOf('calibrated-status'), { timeout: 5000 }).toMatch(/Calibrated/);
    await page.getByTestId('agent-strip-waiting').waitFor({ state: 'detached' });
    // the agent can point the person to the tools the screen offers (role-play 2026-10-12)
    expect((await call('get_state')).text).toContain("The user's tools on screen (the left rail, top to bottom): Pan; Edit image (rotate / flip); Calibrate; Legend: mark it, detect it, or mask an area; ");
    // v2.7: the automatic tools live in the Data extraction card, named as the card names them, in its order (v2.8 A11: Auto-extract all series too)
    expect((await call('get_state')).text).toContain('Data extraction, whose card offers Auto-extract all series, Find lines, Colour trace, Fill a region, Follow guide points, Place points, Split a line;');
    // the agent can read back what the person typed, to catch a typo (role-play 2026-10-12)
    expect((await call('get_state')).text).toMatch(/Calibration: done \(by the user\)\. The points they placed: X1 at pixel \([\d.]+, [\d.]+\), X = 0; X2 at pixel \([\d.]+, [\d.]+\), X = 110; .*Y2 at pixel \([\d.]+, [\d.]+\), Y = 3600\./);

    // M9 / M9a: name the series, place Blend A's markers as clicks, see them ringed
    expect((await call('rename_series', { series: 1, name: 'Blend A' })).text).toMatch(/Renamed "Series 1" to series \[1\] "Blend A"/);
    const toPx = (p: { x: number; y: number }) => ({
      x: a.x1.px + ((p.x - a.x1.value) * (a.x2.px - a.x1.px)) / (a.x2.value - a.x1.value),
      y: a.y1.py + ((p.y - a.y1.value) * (a.y2.py - a.y1.py)) / (a.y2.value - a.y1.value),
    });
    const blendA = truth.series.find((x) => x.name === 'Blend A')!.points.map(toPx);
    const placed = await call('place_points', { series: 'Blend A', points: blendA });
    expect(placed.isError).toBe(false);
    expect(placed.text).toMatch(/Placed 9 points in series \[1\] "Blend A" \(now 9 points\), recorded as clicks/);
    expect(placed.images).toBe(1);
    expect(await page.getByTestId('series-select').locator('option').first().textContent()).toBe('Blend A (9)');
    // M11: the agent's step is on the user's own Undo, as one entry
    await page.getByTestId('undo').click();
    await expect.poll(async () => page.getByTestId('series-select').locator('option').first().textContent()).toBe('Blend A (0)');
    expect((await call('undo')).text).toBe('The user has changed the figure since your last step; call get_state.');
    await page.getByTestId('redo').click();
    expect((await call('undo')).text).toMatch(/Undid your last step: Placed 9 points in "Blend A"/);
    await expect.poll(async () => page.getByTestId('series-select').locator('option').first().textContent()).toBe('Blend A (0)');
    await call('place_points', { series: 'Blend A', points: blendA });

    // M8: Find lines on Blend B's colour, the legend masked first; the agent hears the card's words
    expect((await call('add_series', { name: 'Blend B' })).text).toMatch(/Added series \[2\] "Blend B"/);
    expect((await call('mask_area', { region: { x: 772, y: 45, width: 108, height: 90 } })).isError).toBe(false);
    const b1 = toPx(truth.series.find((x) => x.name === 'Blend B')!.points[0]!);
    const b2 = toPx(truth.series.find((x) => x.name === 'Blend B')!.points[1]!);
    const found = await call('find_lines', { at: { x: Math.round((b1.x + b2.x) / 2), y: Math.round((b1.y + b2.y) / 2) } });
    expect(found.isError).toBe(false);
    expect(found.text).toContain(`The Find lines card says: "${await textOf('find-lines-summary')}"`);

    // M10: the record of every series, and saved into the folder only
    const out = await call('export', { format: 'csv', series: 'Blend A', save_as: 'blend-a.csv' });
    expect(out.isError).toBe(false);
    expect(out.text).toMatch(/The record of series \[1\] "Blend A" alone/);
    expect(fs.readFileSync(path.join(folder, 'blend-a.csv'), 'utf8').trim().split('\n')).toHaveLength(10);

    // Guide points, offered to the agent as the screen offers it (role-play 2026-10-12)
    await page.getByTestId('agent-mode-automatic').click();
    expect((await call('add_series', { name: 'Blend C' })).text).toMatch(/Added series \[\d+\] "Blend C"/);
    const guide = await call('place_guide_points', { series: 'Blend C', points: truth.series.find((x) => x.name === 'Blend C')!.points.map(toPx) });
    expect(guide.isError).toBe(false);
    expect(guide.text).toMatch(/^Laid 9 guide points in series \[\d+\] "Blend C" \(now \d+ points\): PlotTracer drew the curve through them/);
    expect(guide.images).toBe(1);

    // S13: off again, nothing of agents shows but the switch
    await openSettings();
    await page.getByTestId('setting-agentsEnabled').uncheck();
    await page.getByTestId('setting-row-agentFolder').waitFor({ state: 'detached' });
    expect(await page.getByTestId('setting-row-agentMaySave').count()).toBe(0);
    await closeSettings();
    await page.getByTestId('agent-strip').waitFor({ state: 'detached', timeout: 5000 });
    fs.rmSync(folder, { recursive: true, force: true });
  }, 180000);

  it('M14 R1-R10 in rounds the agent waits after its round; Approve, Undo this round, Continue automatically and Pause answer it from the strip', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    await openSettings();
    await page.getByTestId('setting-agentsEnabled').check();
    await page.getByTestId('setting-agents-address').waitFor({ state: 'visible', timeout: 10000 });
    // R10: an agent starts in rounds, and the round size is a setting
    expect(await page.getByTestId('setting-agentStartMode-rounds').isChecked()).toBe(true);
    await typeSetting('agentRoundSize', '2');
    const url = (await textOf('setting-agents-address')).trim();
    const token = /Bearer ([0-9a-f]+)/.exec(await textOf('setting-agents-config'))![1]!;
    await closeSettings();
    const init = await rpc(url, token, { jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'e2e-agent', version: '1' } } });
    const session = init.headers.get('mcp-session-id')!;
    let id = 10;
    const call = async (name: string, args: unknown = {}) => {
      const j = await (await rpc(url, token, { jsonrpc: '2.0', id: id++, method: 'tools/call', params: { name, arguments: args } }, session)).json();
      const r = j.result as { isError?: boolean; content: { type: string; text?: string }[] };
      return { isError: !!r.isError, text: r.content.filter((c) => c.type === 'text').map((c) => c.text).join('\n') };
    };
    const seriesName = async () => (await page.getByTestId('series-select').locator('option').first().textContent()) ?? '';
    const isHeld = async (p: Promise<unknown>) => {
      let done = false;
      void p.then(() => { done = true; });
      await page.waitForTimeout(600);
      return !done;
    };

    // R1: the round's steps go as they come, and the strip counts them
    await call('rename_series', { series: 1, name: 'A' });
    expect(await textOf('agent-round-text')).toMatch(/Round: 1 of 2 steps\. 1\. Renamed "Series 1" to "A"/);
    await call('rename_series', { series: 1, name: 'B' });
    // R2: a full round waits for the person, and the next step is held
    expect(await textOf('agent-round-text')).toMatch(/The agent has taken 2 steps and is waiting for you/);
    expect((await call('get_state')).text).toMatch(/the user checks your steps now and then.*Your next step is waiting for the user to check this round\./);
    const third = call('rename_series', { series: 1, name: 'C' });
    expect(await isHeld(third)).toBe(true);
    expect(await seriesName()).toBe('B (0)');
    // R7: looking does not wait behind it
    expect((await call('list_points', { series: 1 })).text).toMatch(/\[1\] "B"/);
    // R3: Approve and continue runs it, and a new round starts
    await page.getByTestId('agent-approve').click();
    expect((await third).text).toMatch(/Renamed "B" to series \[1\] "C"/);
    expect(await textOf('agent-round-text')).toMatch(/Round: 1 of 2 steps/);

    // R4: Undo this round takes back exactly its steps; the held step does not run
    await call('rename_series', { series: 1, name: 'D' });
    const held = call('rename_series', { series: 1, name: 'E' });
    expect(await isHeld(held)).toBe(true);
    await page.getByTestId('agent-undo-round').click();
    const r4 = await held;
    expect(r4.isError).toBe(true);
    expect(r4.text).toBe('The user undid your last 2 steps. Call get_state to see the figure as it is now.');
    await expect.poll(seriesName).toBe('B (0)');

    // R5: Continue automatically - nothing is held any more
    await call('rename_series', { series: 1, name: 'F' });
    await call('rename_series', { series: 1, name: 'G' });
    const h5 = call('rename_series', { series: 1, name: 'H' });
    expect(await isHeld(h5)).toBe(true);
    await page.getByTestId('agent-continue-automatically').click();
    expect((await h5).isError).toBe(false);
    for (const n of ['I', 'J', 'K']) expect((await call('rename_series', { series: 1, name: n })).isError).toBe(false);
    expect(await page.getByTestId('agent-mode-automatic').getAttribute('aria-pressed')).toBe('true');

    // R6: Pause holds the next step, Resume lets it go
    await page.getByTestId('agent-pause').click();
    expect(await textOf('agent-round-text')).toMatch(/Paused\. The agent's next step waits until you resume/);
    const h6 = call('rename_series', { series: 1, name: 'L' });
    expect(await isHeld(h6)).toBe(true);
    await page.getByTestId('agent-resume').click();
    expect((await h6).isError).toBe(false);
    await expect.poll(seriesName).toBe('L (0)');

    await openSettings();
    await typeSetting('agentRoundSize', '5');
    await page.getByTestId('setting-agentsEnabled').uncheck();
    await page.getByTestId('setting-agents-address').waitFor({ state: 'detached' });
    await closeSettings();
  }, 120000);

  it('M6 a PDF opens on the page the agent asks for, and the answer says which page of how many', async () => {
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-agent-pdf-'));
    fs.copyFileSync(path.join(REPO_ROOT, 'samples', 'multipage-figures.pdf'), path.join(folder, 'paper.pdf'));
    await resetWorkspace('xy');
    await openSettings();
    await page.getByTestId('setting-agentsEnabled').check();
    await page.getByTestId('setting-agents-address').waitFor({ state: 'visible', timeout: 10000 });
    const url = (await textOf('setting-agents-address')).trim();
    const token = /Bearer ([0-9a-f]+)/.exec(await textOf('setting-agents-config'))![1]!;
    try {
      await app.evaluate(({ dialog }, p) => { dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] }); }, folder);
      await page.getByTestId('setting-agentFolder-choose').click();
      await expect.poll(() => textOf('setting-agentFolder')).toBe(folder);
    } finally {
      await app.evaluate(({ dialog }, p) => { dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] }); }, SAMPLE_IMAGE);
    }
    await closeSettings();
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
    const init = await rpc(url, token, { jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'e2e-agent', version: '1' } } });
    const session = init.headers.get('mcp-session-id')!;
    const call = async (name: string, args: unknown) => {
      const j = await (await rpc(url, token, { jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name, arguments: args } }, session)).json();
      return (j.result.content as { text: string }[]).map((c) => c.text).join('\n');
    };
    expect(await call('open_figure', { path: 'paper.pdf', page: 2 })).toMatch(/Opened paper\.pdf, page 2 of 3 \(\d+ × \d+ pixels\)/);
    expect(await textOf('pdf-page-label')).toBe('Page 2 / 3');
    expect(await call('open_figure', { path: 'paper.pdf', page: 9 })).toMatch(/has no page 9; it has 3/);
    await openSettings();
    await page.getByTestId('setting-agentsEnabled').uncheck();
    await page.getByTestId('setting-agents-address').waitFor({ state: 'detached' });
    await closeSettings();
    fs.rmSync(folder, { recursive: true, force: true });
  }, 120000);
});

describe('the graph type suggestion (v2.7)', () => {
  // docs/v2.7-workflow-walk.md, "The graph type suggestion": the cases written there, in order.
  const sample = (n: string) => path.join(__dirname, '../../samples', `${n}.png`);
  async function openAndCapture(file: string) {
    await resetWorkspace('xy', { capture: false });
    await page.waitForTimeout(1500); // an answer for resetWorkspace's own image, still in flight, arrives first
    await app.evaluate(({ dialog }, p) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
    }, file);
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
    await settled(); // the answer to the open itself (v2.9: the suggestion runs on open) arrives before Capture's
    await capture();
  }
  /** The cards the picker shows as suggested, read with the picker open, then closed again. */
  async function suggestedCards(): Promise<string[]> {
    await page.getByTestId('axes-type-trigger').click();
    await page.getByTestId('axes-option-xy').waitFor();
    const ids = await page.locator('[data-suggested="true"]').evaluateAll((els) => els.map((e) => e.getAttribute('data-testid') ?? ''));
    await page.keyboard.press('Escape');
    return ids;
  }
  /** How many captures the suggestion has answered for (the picker's row says), so a wait cannot read the last one. */
  async function answered(): Promise<number> {
    return Number(await page.getByTestId('axes-type-row').getAttribute('data-suggestion-answered'));
  }
  /** Capture figure, then wait for the classifier's answer to this capture. */
  async function capture(): Promise<void> {
    const before = await answered();
    await page.getByTestId('capture-figure').click();
    await page.waitForFunction(
      (n) => Number(document.querySelector('[data-testid="axes-type-row"]')?.getAttribute('data-suggestion-answered')) > n,
      before,
      { timeout: 30000 }
    );
  }

  // ⚑ David, 2026-12-20: "I think it should run as soon as you open or paste", "and it should switch as a
  // suggestion". This replaces the v2.7 case "the type in use does not change": the type now switches to the
  // suggestion while nothing has been done to the figure, the card stays green, and the user's own choice is never
  // overridden. Opening, dropping and pasting an image all go through the same handler (onImageOpened).
  /** Let an answer still in flight for the image opened before (resetWorkspace opens one) arrive first. */
  async function settled(): Promise<number> {
    let last = await answered();
    for (;;) {
      await page.waitForTimeout(1500);
      const now = await answered();
      if (now === last) return now;
      last = now;
    }
  }
  async function openOnly(file: string) {
    await resetWorkspace('xy', { capture: false });
    const before = await settled();
    await app.evaluate(({ dialog }, p) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
    }, file);
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
    await page.waitForFunction(
      (n) => Number(document.querySelector('[data-testid="axes-type-row"]')?.getAttribute('data-suggestion-answered')) > n,
      before,
      { timeout: 30000 }
    );
  }
  const typeInUse = async () => (await page.getByTestId('axes-type-row').getAttribute('data-axes-type')) ?? '';

  it('given a bar chart opened, without Capture, the graph type switches to Bar and the Bar card is green with "Suggested"', async () => {
    await openOnly(sample('bar-tensile-strength'));
    expect(await typeInUse()).toBe('bar');
    expect(await suggestedCards()).toEqual(['axes-option-bar']);
    await page.getByTestId('axes-type-trigger').click();
    const bar = page.getByTestId('axes-option-bar');
    expect(await bar.innerText()).toContain('Suggested');
    expect(await bar.evaluate((e) => getComputedStyle(e).borderColor)).toBe('rgb(46, 125, 50)');
    expect(await bar.getAttribute('aria-pressed')).toBe('true');
    await page.keyboard.press('Escape');
  });

  it('given Automatic axis detection pressed before the suggestion answers, the axes are placed on the suggested type', async () => {
    await resetWorkspace('xy', { capture: false });
    await settled();
    // the classifier answers "a bar chart" when told to, and nothing before
    await app.evaluate(({ dialog, ipcMain }, p) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
      const g = globalThis as unknown as { ownClassify: unknown; answerNow?: () => void };
      const handlers = (ipcMain as unknown as { _invokeHandlers: Map<string, unknown> })._invokeHandlers;
      g.ownClassify = handlers.get('figtype:classify');
      const bar = { own: [9, -9, -9], docling: Array.from({ length: 26 }, (_, i) => (i === 5 ? 20 : 0)) };
      ipcMain.removeHandler('figtype:classify');
      ipcMain.handle('figtype:classify', () => new Promise((r) => (g.answerNow = () => r(bar))));
    }, sample('bar-grouped-viability'));
    try {
      await page.getByTestId('open-image-button').click();
      await waitForImageFitted();
      await page.getByTestId('capture-figure').click();
      const detect = page.getByTestId('auto-axis-detect');
      await detect.click();
      expect(await detect.isDisabled()).toBe(true); // being read
      expect(await typeInUse()).toBe('xy');
      await app.evaluate(() => (globalThis as unknown as { answerNow: () => void }).answerNow());
      await page.waitForFunction(() => document.querySelector('[data-testid="axes-type-row"]')?.getAttribute('data-axes-type') === 'bar');
      expect(await detect.isDisabled()).toBe(true); // still being read when the type changed
      await page.waitForFunction(() => !(document.querySelector('[data-testid="auto-axis-detect"]') as HTMLButtonElement).disabled, undefined, { timeout: 30000 });
      await page.getByText('4/4 set').waitFor({ timeout: 5000 });
    } finally {
      await app.evaluate(({ ipcMain }) => {
        ipcMain.removeHandler('figtype:classify');
        ipcMain.handle('figtype:classify', (globalThis as unknown as { ownClassify: (e: unknown, p: string) => unknown }).ownClassify as never);
      });
    }
  });

  it('given the user then picks another type, Capture does not switch it back; the suggestion stays green', async () => {
    await openOnly(sample('bar-tensile-strength'));
    await page.getByTestId('axes-type-trigger').click();
    await page.getByTestId('axes-option-xy').click();
    expect(await typeInUse()).toBe('xy');
    await capture();
    expect(await typeInUse()).toBe('xy');
    expect(await suggestedCards()).toEqual(['axes-option-bar']);
  });

  it('given a figure of a type the classifier cannot name (a spider chart), no card is green and the type stays', async () => {
    await openOnly(sample('spider-material-profile'));
    expect(await suggestedCards()).toEqual([]);
    expect(await typeInUse()).toBe('xy');
  });

  it('given a suggested type and a new image opened, its own suggestion replaces it at once', async () => {
    await openOnly(sample('bar-tensile-strength'));
    expect(await suggestedCards()).toEqual(['axes-option-bar']);
    const before = await settled();
    await app.evaluate(({ dialog }, p) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] });
    }, sample('pie-filler-composition'));
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
    await page.waitForFunction(
      (n) => Number(document.querySelector('[data-testid="axes-type-row"]')?.getAttribute('data-suggestion-answered')) > n,
      before,
      { timeout: 30000 }
    );
    expect(await suggestedCards()).toEqual(['axes-option-pie']);
    expect(await typeInUse()).toBe('pie');
  });

  it('given a captured figure, the suggestion is asked again for the figure as captured', async () => {
    await openAndCapture(sample('bar-tensile-strength'));
    expect(await suggestedCards()).toEqual(['axes-option-bar']);
    expect(await typeInUse()).toBe('bar');
  });
});

describe('the Eraser (v2.7)', () => {
  // docs/v2.7-workflow-walk.md, the Eraser's cases (David, 2026-10-31, "yes!": the Eraser erases what it touches,
  // and a selection counts as one thing).
  const rows = () => page.locator('[data-testid^="point-row-"]').count();
  async function placeFourPoints() {
    await resetWorkspace('xy');
    await calibrateXYStandard();
    for (const [x, y] of [[200, 200], [250, 180], [320, 300], [360, 320]] as const) await clickAt(x, y);
    expect(await rows()).toBe(4);
  }
  async function drag(fromLx: number, fromLy: number, toLx: number, toLy: number) {
    await refreshCanvasBox();
    await page.mouse.move(canvasBox.x + fromLx, canvasBox.y + fromLy);
    await page.mouse.down();
    await page.mouse.move(canvasBox.x + toLx, canvasBox.y + toLy, { steps: 6 });
    await page.mouse.up();
    await page.waitForTimeout(50);
  }
  /** Select the first two points with a box, as the Select tool's tips say, then pick the Eraser. */
  async function selectTwoThenEraser() {
    await page.getByTestId('mode-select').click();
    await drag(170, 150, 285, 230);
    expect(await textOf('tips-bar')).toMatch(/2 points selected/);
    await page.getByTestId('mode-eraser').click();
  }

  it('given points selected and the Eraser picked, nothing is erased and the tips bar says a click on a selected point erases the whole selection', async () => {
    await placeFourPoints();
    await selectTwoThenEraser();
    expect(await rows()).toBe(4);
    expect(await textOf('tips-bar')).toMatch(/A click on a selected point removes the whole selection/);
  });

  it('given that, a click on a selected point erases every selected point, and one Undo brings them all back', async () => {
    await placeFourPoints();
    await selectTwoThenEraser();
    await clickAt(200, 200);
    await expect.poll(rows).toBe(2);
    await page.keyboard.press('Control+z');
    await expect.poll(rows).toBe(4);
  });

  it('given that, a click on a point that is not selected erases only it, and the selection stays (Del then deletes it)', async () => {
    await placeFourPoints();
    await selectTwoThenEraser();
    await clickAt(360, 320);
    await expect.poll(rows).toBe(3);
    await page.keyboard.press('Delete');
    await expect.poll(rows).toBe(1);
  });

  it('given the Eraser picked with nothing selected, a click off every point and a box over nothing erase nothing', async () => {
    await placeFourPoints();
    await page.getByTestId('mode-eraser').click();
    await clickAt(300, 120);
    await drag(420, 120, 470, 160);
    expect(await rows()).toBe(4);
  });

  it('given a bar chart and a box dragged with the Eraser over one bar\'s top, that bar is gone and the other stays', async () => {
    await resetWorkspace('bar');
    await markDataArea(100, 100, 500, 400);
    await clickAt(300, 400);
    await confirmValue('0');
    await clickAt(300, 100);
    await confirmValue('10');
    await clickCategoryTicks([100, 400], [500, 400], 4);
    await page.getByTestId('run-calibration').click();
    await page.waitForTimeout(150);
    await pickTool('place-point');
    await dragMarker(200, 400, 200, 250);
    await dragMarker(400, 400, 400, 200);
    const bars = () => page.locator('[data-testid^="tuple-derived-"]').count();
    expect(await bars()).toBe(2);
    await page.getByTestId('mode-eraser').click();
    expect(await textOf('tips-bar')).toMatch(/drag a box: every point inside it is removed/);
    await drag(180, 230, 220, 270);
    await expect.poll(bars).toBe(1);
  });
});

describe('a press on an icon counts however the screen changes under it', () => {
  // The app redraws on its own (the "Suggested" graph type arrives a moment after the image opens). A redraw used to
  // replace every icon's drawing, and a click whose pressed element is gone by the release is dropped by the browser:
  // the Graph type menu then stayed open over the page. The Alt key tips are the redraw here because a test can call
  // for them at an exact moment.
  it('given the Bar card pressed on its icon, a redraw before the release, the release picks Bar and closes the menu', async () => {
    await page.getByTestId('open-image-button').click();
    await waitForImageFitted();
    await page.getByTestId('axes-type-trigger').click();
    const icon = page.getByTestId('axes-option-bar').locator('svg');
    await icon.hover();
    await page.mouse.down();
    await page.keyboard.down('Alt');
    await page.locator('[data-testid^="keytip-"]').first().waitFor({ state: 'visible' });
    await page.keyboard.up('Alt');
    await page.mouse.up();
    await page.getByTestId('axes-type-panel').waitFor({ state: 'detached', timeout: 5000 });
    expect(await page.getByTestId('axes-type-row').getAttribute('data-axes-type')).toBe('bar');
  });
});

describe('closing a card (v2.7)', () => {
  // David, 2026-11-04: closing Data extraction by its rail icon opened the Legend card, the tool used before it.
  it('given the Legend card, then Data extraction, a click on Data extraction\'s rail icon closes it and opens no other card', async () => {
    await resetWorkspace('xy');
    await calibrateXYStandard(); // ends with the Data extraction card open, Place points picked
    await page.getByTestId('mode-legend').click();
    expect(await page.getByTestId('legend-card').count()).toBe(1);
    await page.getByTestId('mode-data-extraction').click();
    expect(await page.getByTestId('data-extraction-card').count()).toBe(1);
    await page.getByTestId('mode-data-extraction').click();
    expect(await page.getByTestId('data-extraction-card').count()).toBe(0);
    expect(await page.getByTestId('legend-card').count()).toBe(0);
    expect(await page.getByTestId('mode-pan').getAttribute('aria-pressed')).toBe('true');
  });
});
