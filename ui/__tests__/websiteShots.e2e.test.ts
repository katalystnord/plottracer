/**
 * THE WEBSITE GALLERY, RE-SHOT FROM THE BUILT APP.
 *
 * ⚑⚑ THIS IS AN INSTRUMENT, NOT A PHOTO SESSION. The last time these were taken
 * by hand (2026-08-23) driving the app for them produced NINE findings in one
 * sitting, none of which any test had anything to say about. David, starting
 * this round: *"We were here 3 days ago and found so many things that did not
 * work then."* So every frame is meant to be READ, and what it shows is the
 * output.
 *
 * ⚑⚑ THE WALK IS PROMPT-DRIVEN, which is CLAUDE.md's fourth gate made
 * mechanical: this harness reads the step the calibration bar is asking for and
 * supplies the matching anchor. It cannot click a coordinate no prompt asked
 * for, and if a walk gains a step the harness follows it instead of silently
 * calibrating something else.
 *
 * ⚠️ AND THE ANCHORS ARE THE FIGURE'S OWN. They come from each sample's
 * committed `.truth.json`, converted through the view the app reports in its
 * status line. Eyeballed coordinates are how the swatch harness came to
 * photograph a defect while every line of code was correct - a wrong fixture and
 * an absent feature look identical from a screenshot.
 *
 * Usage:
 *   WEBSITE_SHOTS=1 SHOT_OUT=/tmp/shots npx vitest run ui/__tests__/websiteShots.e2e.test.ts
 *   WEBSITE_SHOTS=1 SHOT_ONLY=pie ...   one card only
 */
import { describe, it, beforeAll, afterAll, afterEach, expect } from 'vitest';
import { _electron as electron, type ElectronApplication, type Page } from 'playwright-core';
import { readFileSync, mkdirSync, mkdtempSync, copyFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { ozoneArgs } from './e2eContainment.js';
import { freshProfile } from './e2eProfile.js';

// ⚑ A clean profile of its own, as the e2e suite has (e2eProfile.ts): these runs used the developer's own settings,
// so a frame showed whatever they had set, and the agent scene would have left agents switched on in them.
const SHOT_USER_DATA = freshProfile();
// the agent server's port for these runs, never the one a PlotTracer the developer has open is using
process.env.PLOTTRACER_MCP_PORT ??= '47898';

const REPO_ROOT = path.resolve(__dirname, '../..');
const RUN = process.env['WEBSITE_SHOTS'] === '1';
const OUT = process.env['SHOT_OUT'] ?? '/tmp/shots';
const ONLY = process.env['SHOT_ONLY'] ?? '';

/** A step label as the calibration bar prints it, to a truth-file anchor key. */
const ANCHOR_KEY: Record<string, string> = {
  cat1: 'c1',
  catn: 'c2',
  // ⚑ A spider's first step is labelled for the person clicking it ("Centre"),
  // and its truth file names the same point for what it is in the model.
  centre: 'origin',
  // ⚑ And its repeating step is labelled "Axis N" for the reader, while the
  // truth file stores the point the axis is defined BY - its outer spoke end.
  axis: 'spoke',
  // ⚑ A heatmap's step LABELS name the corner a user clicks ("where the FIRST
  // column meets the FIRST row"), while the truth files key their anchors by the
  // step's own key. The labels are the better thing to show a person and the
  // keys the better thing to store, so the two differ on purpose and this is
  // where they meet.
  'c1×r1': 'x1',
  'cn×r1': 'x2',
  'c1×r1(y)': 'y1',
  'c1×rn': 'y2',
  keycorner: 'k1',
  oppositecorner: 'k2',
  keyvalue1: 'kv1',
  keyvalue2: 'kv2',
};
const anchorKeyFor = (label: string) => {
  const k = label.toLowerCase().replace(/[\s.]/g, '');
  return ANCHOR_KEY[k] ?? k;
};

interface Card {
  /** The website file this replaces, without the extension. */
  name: string;
  sample: string;
  type: string;
  /** What the caption on the site claims this frame shows. Read the frame
   *  against THIS, not against "does it look nice". */
  claim: string;
  /** Extra numbers a step asks for beyond the anchor's own, by anchor key. */
  extra?: Record<string, readonly string[]>;
  /**
   * Steps whose PROMPT asks for a drag rather than a click, and where it ends.
   *
   * ⚑ A heatmap's colour key is calibrated by *"Drag across the colour key from
   * one corner to the opposite one"*. Clicking it places nothing and the walk
   * simply stops - which is what happened here, and is exactly the fourth gate's
   * point: the harness may only do what the screen asks, so when the screen asks
   * for a drag it has to drag.
   */
  drags?: Record<string, string>;
  /** Everything after the walk: capture, trace, fit. */
  after?: (d: Driver) => Promise<void>;
}

interface Driver {
  page: Page;
  /** Image pixels to canvas coordinates, through the view the app reports. */
  at(px: number, py: number): Promise<[number, number]>;
  click(px: number, py: number): Promise<void>;
  drag(a: [number, number], b: [number, number]): Promise<void>;
  testId(id: string): ReturnType<Page['getByTestId']>;
  text(id: string): Promise<string>;
  wait(ms: number): Promise<void>;
}


/** By-colour auto-extract, through the wand that fronts it. */
async function traceColour(d: Driver, hex: string, shape?: 'curve' | 'scatter', opts?: { minBlob?: string; tolerance?: string }) {
  if ((await d.testId('data-extraction-card').count()) === 0) await d.testId('mode-data-extraction').click();
  await d.testId('extract-tool-color-trace').click();
  await d.page.locator('[data-testid="extract-tool-color-trace"][aria-pressed="true"]').waitFor();
  await d.wait(200);
  await d.testId('color-trace-color').fill(hex);
  if (shape && (await d.testId('color-trace-shape').count()) > 0) {
    await d.testId('color-trace-shape').selectOption(shape);
  }
  if (opts?.minBlob && (await d.testId('color-trace-min-blob').count()) > 0) {
    await d.testId('color-trace-min-blob').fill(opts.minBlob);
  }
  if (opts?.tolerance) await d.testId('color-trace-tolerance').fill(opts.tolerance);
  await d.wait(150);
  await d.testId('color-trace-run').click();
  await d.wait(900);
  // ⚑ A BAR READ ASKS THE DETECTOR FIRST (v2.7), and the first press on a figure
  // loads it: seconds, not the 900 ms above. The frame came back with "No points
  // yet" and a pass. Wait for the table to have something, or for the card to say
  // why it has not.
  await d.page
    .getByText(/^No points yet/)
    .waitFor({ state: 'detached', timeout: 60000 })
    .catch(() => undefined);
  await d.wait(400);
}

/** Put the tool down, so its card folds away from the figure before the frame is taken. */
async function toolDown(d: Driver) {
  await d.testId('mode-pan').click();
  await d.wait(300);
}

const CARDS: Card[] = [
  {
    name: 'shot-dashed-guide-points',
    sample: 'xy-dashed-release',
    type: 'xy',
    claim: 'Four dash-coded curves that cross, two traced from a handful of guide points, and the points land on the ink.',
    async after(d) {
      // ⚑⚑ GUIDE POINTS, WHICH IS THE MECHANISM THE CAPTION NAMES - and the only
      // one that can work here. MEASURED: all four curves are the IDENTICAL ink
      // (17,17,17) and are separated by DASH PATTERN, which the figure's own
      // title says out loud. A By-colour trace therefore cannot tell them apart:
      // one pass over the four returns points wandering BETWEEN them, 28.6% of
      // which sit near no curve at all. That is not a defect, it is the case
      // Guide points exists for - "curves that cross and share a colour" is the
      // first phrase of the gallery's own intro.
      // ⚠️ A first draft traced four made-up greys by colour and produced a frame
      // that looked like a bug. The figure was right and the harness was wrong.
      const truth = JSON.parse(
        readFileSync(path.join(REPO_ROOT, 'samples', 'xy-dashed-release.truth.json'), 'utf8')
      ) as {
        calibration: { anchors: Record<string, { px: number; py: number }> };
        series: { name: string; points: { x: number; y: number }[] }[];
      };
      const a = truth.calibration.anchors;
      const toPx = (x: number, y: number): [number, number] => [
        a['x1']!.px + (x / 12) * (a['x2']!.px - a['x1']!.px),
        a['y1']!.py + (y / 100) * (a['y2']!.py - a['y1']!.py),
      ];
      if ((await d.testId('data-extraction-card').count()) === 0) await d.testId('mode-data-extraction').click();
      await d.testId('extract-tool-interpolate').click();
      await d.page.locator('[data-testid="extract-tool-interpolate"][aria-pressed="true"]').waitFor();
      await d.wait(250);
      // Two of the four, as the caption says: a handful of anchors each, and the
      // spline fills between them.
      for (const idx of [0, 2]) {
        if (idx > 0) {
          await d.testId('add-series').click();
          await d.wait(250);
        }
        const pts = truth.series[idx]!.points;
        for (const k of [2, 8, 16, 26, 36, 46]) {
          const p = pts[Math.min(k, pts.length - 1)]!;
          await d.click(...toPx(p.x, p.y));
        }
        await d.wait(300);
      }
    },
  },
  {
    name: 'shot-scatter-fit',
    sample: 'scatter-crosslink-modulus',
    type: 'xy',
    claim: 'A scatter plot with a fitted trend line; the fit exports as its own block.',
    async after(d) {
      await traceColour(d, '#1f4e79', 'scatter', { minBlob: '4' });
      await d.testId('curve-fit-trigger').click();
      await d.wait(300);
      await d.testId('curve-fit-model').selectOption('polynomial');
      await d.testId('curve-fit-degree').selectOption('2');
      await d.testId('curve-fit-run').click();
      await d.wait(700);
    },
  },
  {
    name: 'shot-histogram',
    sample: 'histogram-pore-size',
    type: 'histogram',
    claim: 'True histogram bins - the interval each bar spans and its height, not just centres.',
    async after(d) {
      await traceColour(d, '#1f4e79', undefined, { minBlob: '6' });
    },
  },
  {
    name: 'shot-bar',
    sample: 'bar-floating-temperature',
    type: 'bar',
    claim: 'Floating bars measured end to end; a range that crosses zero stays one bar.',
    async after(d) {
      await traceColour(d, '#1f4e79', undefined, { minBlob: '6' });
    },
  },
  {
    name: 'shot-hatched',
    sample: 'bar-hatched-extraction-yield',
    type: 'bar',
    claim:
      'Hatched bars read as whole bars - the fill our trace drops is put back together, and measured to the outside of the bar own stroke.',
    async after(d) {
      await traceColour(d, '#1f4e79', undefined, { minBlob: '3' });
    },
  },
  {
    name: 'shot-boxplot',
    sample: 'bar-box-plot-tensile-strength',
    type: 'boxplot',
    claim: 'Quartiles and whiskers captured per category, named and exported side by side.',
  },
  {
    name: 'shot-heatmap',
    sample: 'heatmap-timecourse',
    type: 'heatmap',
    claim: 'Every cell read through a calibrated colour key, on boundaries measured from the figure - unequal columns come back unequal.',
    // ⚑ Five columns and five rows, from the figure's own truth grid: its x
    // boundaries are 0,1,2,4,8,24 - visibly UNEQUAL, which is the whole claim.
    extra: { x2: ['24', '5'], y2: ['5', '5'] },
    drags: { k1: 'k2' },
    async after(d) {
      await d.testId('heatmap-detect').click();
      await d.wait(1200);
      // ⚑ NAME THE ROWS, because the caption claims each one is named and the
      // matrix otherwise reads R1..R5. The names are the figure's own printed
      // treatments, top to bottom, which is the order the field asks for.
      // ⚑ The bulk name boxes are gone (2026-09-13); a band is named where it is
      // shown, the same gesture every other category type uses. Named
      // bottom-up, because band 0 is the bottom row of the figure.
      for (const [band, name] of [
        [4, 'Combination'],
        [3, 'High dose'],
        [2, 'Mid dose'],
        [1, 'Low dose'],
        [0, 'Vehicle'],
      ] as const) {
        const cell = page.getByTestId(`heatmap-y-name-${band}`).first();
        if ((await cell.count()) === 0) continue;
        await cell.dblclick();
        await page.waitForTimeout(120);
        const editor = page.locator(`input[data-testid="heatmap-y-name-${band}"]`).first();
        await editor.fill(name);
        await editor.press('Enter');
        await page.waitForTimeout(120);
      }
      await d.wait(300);
      await d.testId('heatmap-read').click();
      await d.wait(1200);
    },
  },
  {
    name: 'shot-pie',
    sample: 'pie-exploded-market-share',
    type: 'pie',
    claim: 'The centre FITTED from the outline, an exploded slice captured about its own apex, sectors summing to 99.77% rather than a tidied 100.',
  },
  {
    name: 'shot-spider',
    sample: 'spider-material-profile',
    type: 'spider',
    claim: 'Six axes each calibrated on its own scale, three series traced by colour.',
  },
  {
    name: 'shot-errorbars',
    sample: 'errorbar-failure-time-asymmetric',
    type: 'xy',
    claim: 'Asymmetric caps placed where the figure draws them; +360.87 above and -208.70 below on the first point.',
  },
];

let app: ElectronApplication;
let page: Page;

async function launch(sample: string | null) {
  app = await electron.launch({
    // ⚑⚑ 2x DEVICE PIXELS OVER A NORMAL-SIZED WINDOW, which is what the
    // gallery's existing assets are: 2888x1888 is a ~1444x944 window on a
    // fractionally-scaled 4K display. Simply making the WINDOW 2880 wide is not
    // the same thing and looks wrong - the app does not upscale a figure past
    // 1:1, so a 900px sample sat at 100% in a vast empty canvas while David's
    // own shots have it filling the frame at 93%.
    args: [
      ...ozoneArgs(),
      '--force-device-scale-factor=2',
      `--user-data-dir=${SHOT_USER_DATA}`,
      path.join(REPO_ROOT, 'ui/electron-dev.cjs'),
      '--built',
    ],
    cwd: REPO_ROOT,
    timeout: 30000,
    env: { ...process.env, WPD_E2E: '1' },
  });
  page = await app.firstWindow();
  // ⚑ The window the existing gallery assets were taken at, in CSS pixels; the
  // 2x device scale above turns each frame into the ~2888x1888 the site expects.
  // ⚠️ CLAUDE.md: a fixed display size is authoritative about CONTENT and only
  // suggestive about LAYOUT. These frames are evidence of what the app SAYS.
  await app.evaluate(({ BrowserWindow }) => {
    const w = BrowserWindow.getAllWindows()[0];
    if (w) w.setSize(Number(process.env['SHOT_W'] ?? 1444), Number(process.env['SHOT_H'] ?? 944));
  });
  await page.waitForTimeout(600);
  page.on('dialog', (d) => void d.accept());
  if (sample === null) return;
  await app.evaluate(({ dialog }, p2) => {
    dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p2] });
  }, path.join(REPO_ROOT, 'samples', `${sample}.png`));
  await page.getByTestId('open-image-button').click();
  await page.waitForTimeout(1600);
}

function driverFor(): Driver {
  const box = async () => (await page.locator('canvas').first().boundingBox())!;
  const view = async () => {
    const s = (await page.getByTestId('view-state').textContent()) ?? '';
    const m = /scale: ([0-9.]+), offset: \(([-0-9.]+), ([-0-9.]+)\)/.exec(s);
    if (!m) throw new Error(`no view in status line: ${s}`);
    return { scale: Number(m[1]), ox: Number(m[2]), oy: Number(m[3]) };
  };
  const at = async (px: number, py: number): Promise<[number, number]> => {
    const v = await view();
    return [px * v.scale + v.ox, py * v.scale + v.oy];
  };
  return {
    page,
    at,
    async click(px, py) {
      const [lx, ly] = await at(px, py);
      const b = await box();
      await page.mouse.click(b.x + lx, b.y + ly);
      await page.waitForTimeout(140);
    },
    async drag(a, b2) {
      const [ax, ay] = await at(a[0], a[1]);
      const [bx, by] = await at(b2[0], b2[1]);
      const b = await box();
      await page.mouse.move(b.x + ax, b.y + ay);
      await page.mouse.down();
      await page.mouse.move(b.x + bx, b.y + by, { steps: 8 });
      await page.mouse.up();
      await page.waitForTimeout(200);
    },
    testId: (id) => page.getByTestId(id),
    text: async (id) => (await page.getByTestId(id).textContent()) ?? '',
    wait: (ms) => page.waitForTimeout(ms),
  };
}

/**
 * Answer the step's prompt, when it asks for anything.
 *
 * ⚑ A STEP CAN ASK FOR MORE THAN ONE NUMBER. A heatmap's `Cn x R1` wants the X
 * value AND how many COLUMNS the figure has, on the same click - which is why
 * this fills every field the step put on screen rather than the first.
 */
async function confirmValues(values: readonly string[]) {
  await page.mouse.move(5, 5);
  await page.waitForTimeout(120);
  // ⚑ THE FIELDS ARE NOT ALL CALLED THE SAME THING. The first is
  // `data-value-input`; the rest are `data-value-input-1`, `-2`, ... A heatmap's
  // `Cn x R1` puts TWO on screen - the X value and how many COLUMNS - so a
  // locator for the first name alone found one field, left the second empty, and
  // the step refused to advance. The walk then re-asked for the same step
  // thirteen times.
  const inputs = page.locator('[data-testid^="data-value-input"]');
  const n = await inputs.count();
  if (n === 0) return false;
  for (let i = 0; i < n; i += 1) {
    await inputs.nth(i).fill(values[i] ?? '', { timeout: 6000, force: true });
  }
  await page.locator('[data-testid="confirm-data-value"]').first().click({ timeout: 6000, force: true });
  await page.waitForTimeout(160);
  return true;
}

/**
 * Walk the calibration by READING WHAT IS ASKED FOR.
 *
 * ⚑ The step's own label picks the anchor, so this cannot click a coordinate no
 * prompt requested - and a walk that gains a step is followed rather than
 * silently skipped. Returns the labels it answered, so a caller can say what
 * the figure actually asked.
 */
/** Is this figure point behind the calibration card, where a click lands on the
 *  card instead? The card's rectangle is read live, so this follows it if it
 *  ever moves. */
async function underTheCard(d: Driver, at: { px: number; py: number }): Promise<boolean> {
  const card = await page.getByTestId('calibration-bar').boundingBox();
  if (!card) return false;
  const box = await page.locator('canvas').first().boundingBox();
  if (!box) return false;
  const [lx, ly] = await d.at(at.px, at.py);
  const x = box.x + lx;
  const y = box.y + ly;
  return x >= card.x && x <= card.x + card.width && y >= card.y && y <= card.y + card.height;
}

async function walkCalibration(
  d: Driver,
  anchors: Record<string, { px: number; py: number; value?: unknown }>,
  /** Extra numbers a step asks for beyond the anchor's own, by anchor key. */
  extra: Record<string, readonly string[]> = {},
  /** Steps the prompt asks to DRAG, and the anchor the drag ends on. */
  drags: Record<string, string> = {}
) {
  const answered: string[] = [];
  const answeredAnchors = new Set<unknown>();
  // ⚑⚑ THE DATA AREA FIRST, AS THE CARD ASKS (v2.7). Every walk now opens with
  // "Mark the data area: drag a box from one corner of the plot to the opposite
  // corner", which is not a "Calibration step n/m" line - so this read no label,
  // answered nothing, and every card timed out waiting for Calibrate. The box is
  // the one the figure's own calibration anchors span (a colour key's k-points
  // excluded: the key sits outside the plot), as a person drags round the plot.
  if (/Mark the data area/.test(await d.text('tips-bar'))) {
    const pts: { px: number; py: number }[] = [];
    for (const [k, v] of Object.entries(anchors)) {
      if (/^k/.test(k)) continue;
      for (const q of Array.isArray(v) ? (v as { px: number; py: number }[]) : [v]) pts.push(q);
    }
    if (pts.length === 0) throw new Error('the walk asks for the data area, and the figure has no anchors to span it');
    const xs = pts.map((q) => q.px), ys = pts.map((q) => q.py);
    // ⚑ From the bottom-right corner: the card sits over the top of the canvas, so
    // a press at the top-left lands on the card (a pie's top rim point does).
    await d.drag([Math.max(...xs), Math.max(...ys)], [Math.min(...xs), Math.min(...ys)]);
    if (/Mark the data area/.test(await d.text('tips-bar'))) throw new Error('the data area drag was not taken');
    answered.push('Data area');
  }
  for (let guard = 0; guard < 14; guard += 1) {
    // ⚑⚑ THE TIPS BAR, NOT THE STEP MATRIX. The matrix marks the live step with
    // "click image", which is only true while a CLICK is what is wanted - a
    // shared corner arrives already placed and waiting for its VALUE, and the
    // matrix has no way to say so, so the walk looked finished three steps
    // early. The tips bar prints "<label>: <prompt>" for whatever the step
    // actually needs, which is the sentence a user reads too.
    const tip = await d.text('tips-bar');
    if (process.env['SHOT_DEBUG'] === '1') {
      // eslint-disable-next-line no-console
      console.log('TIP:', tip);
      await page.screenshot({ path: path.join(OUT, `debug-${guard}.png`) });
    }
    const m = /Calibration step \d+\/\d+ - ([^:]{1,12}):/.exec(tip);
    const label = m ? m[1]!.trim() : null;
    if (!label) break;
    const key = anchorKeyFor(label);
    // ⚑ A NUMBERED STEP READS THE NUMBERED ANCHOR. Pie asks for "Outline 1",
    // "Outline 2" and so on - one click per point the ellipse is fitted
    // through - and the truth file stores exactly that, as an ARRAY under the
    // step's own name. Without this the harness went looking for an anchor
    // called `outline1` and refused the whole card, which is how the gallery
    // lost its pie and spider frames.
    const numbered = /^([a-z]+)(\d+)$/.exec(key);
    const stem = numbered ? (ANCHOR_KEY[numbered[1]!] ?? numbered[1]!) : '';
    const list = numbered ? (anchors as Record<string, unknown>)[stem] : undefined;
    let a = numbered
      ? Array.isArray(list)
        ? (list[Number(numbered[2]) - 1] as { px: number; py: number; value?: unknown } | undefined)
        : anchors[`${stem}${numbered[2]}`]
      : anchors[key];
    // ⚑⚑ A PERSON PICKS ANOTHER POINT ON THE RIM; SO DOES THIS. The calibration
    // card sits over the top strip of the canvas, so a pie's topmost outline
    // anchor is behind it and a click there reaches the card, not the figure.
    // That is not a defect: the step asks for "three or more, spread around it"
    // and there are plenty left, exactly as a user would see. What WAS wrong was
    // this harness insisting on the truth file's anchors in the file's order -
    // the probe being rigid where a person is not. Only a repeating step has
    // spares to choose from; a named step names one point and keeps it.
    if (Array.isArray(list) && a && (answeredAnchors.has(a) || (await underTheCard(d, a)))) {
      for (const other of list as { px: number; py: number; value?: unknown }[]) {
        if (answeredAnchors.has(other) || (await underTheCard(d, other))) continue;
        a = other;
        break;
      }
    }
    if (a) answeredAnchors.add(a);
    if (!a) throw new Error(`step "${label}" (key ${key}) has no anchor; have ${Object.keys(anchors).join(',')}`);
    // ⚑ A step whose pixel is ALREADY PLACED (a reused corner) must not be
    // clicked again - the prompt says so in its own words, and clicking would
    // move a point the walk had already settled.
    const reused = /same corner again|already/i.test(tip);
    const dragTo = drags[key];
    if (dragTo && anchors[dragTo]) {
      const b = anchors[dragTo]!;
      await d.drag([a.px, a.py], [b.px, b.py]);
    } else if (!reused) {
      await d.click(a.px, a.py);
    }
    const vals = extra[key] ?? (a.value !== undefined ? [String(a.value)] : ['']);
    await confirmValues(vals);
    answered.push(label);
    // ⚑⚑ A CLICK THAT CHANGED NOTHING IS THE FINDING, SO SAY WHAT IT WAS.
    // The walk used to run its guard out and die on a timeout thirty seconds
    // later, which reads as "the harness is broken". It is not: a step that
    // asks for a click, is clicked, and still asks for the same click means the
    // press never reached the figure - and the thing in the way is named here,
    // with the coordinate, so the diagnosis arrives with the failure.
    if (!reused && !dragTo && (await d.text('tips-bar')).includes(`- ${label}:`)) {
      const [lx, ly] = await d.at(a.px, a.py);
      const b = await page.locator('canvas').first().boundingBox();
      const card = await page.getByTestId('calibration-bar').boundingBox();
      const x = (b?.x ?? 0) + lx;
      const y = (b?.y ?? 0) + ly;
      const under =
        card && x >= card.x && x <= card.x + card.width && y >= card.y && y <= card.y + card.height;
      throw new Error(
        `step "${label}" did not advance after clicking its own anchor at image (${a.px}, ${a.py})` +
          (under
            ? ` - that point is UNDER the calibration card (${JSON.stringify(card)}), so the press never reached the figure`
            : ` - screen (${Math.round(x)}, ${Math.round(y)}), card ${JSON.stringify(card)}`)
      );
    }
  }
  return answered;
}

describe.runIf(RUN)('website gallery shots', () => {
  beforeAll(() => {
    mkdirSync(OUT, { recursive: true });
  });
  afterAll(async () => {
    if (app) await app.close();
  });

  for (const card of CARDS) {
    if (ONLY && !card.name.includes(ONLY)) continue;
    it(
      `${card.name} - ${card.claim}`,
      async () => {
        await launch(card.sample);
        const d = driverFor();
        await page.getByTestId('axes-type-trigger').click();
        await page.getByTestId(`axes-option-${card.type}`).click();
        await page.getByTestId('capture-figure').click();
        await page.waitForTimeout(400);

        const truth = JSON.parse(
          readFileSync(path.join(REPO_ROOT, 'samples', `${card.sample}.truth.json`), 'utf8')
        ) as { calibration?: { anchors?: Record<string, { px: number; py: number; value?: unknown }> } };
        const anchors = truth.calibration?.anchors ?? {};
        const answered = await walkCalibration(d, anchors, card.extra ?? {}, card.drags ?? {});
        // eslint-disable-next-line no-console
        console.log(`${card.name}: walk asked for [${answered.join(', ')}]`);
        if (process.env['SHOT_PRECALIB'] === '1') {
          await page.screenshot({ path: path.join(OUT, `${card.name}-precalib.png`), scale: 'device' });
        }
        await page.getByTestId('run-calibration').click();
        await page.waitForTimeout(700);
        // ⚑⚑ THE GALLERY IS AN INSTRUMENT, SO IT MUST NOT PHOTOGRAPH A FAILURE
        // AND CALL IT A FRAME. The pie card came back with "the outline points
        // must lie on a circle" printed in red beside the figure and this test
        // reported a pass, because nothing asked whether the walk had worked -
        // the exact shape of defect the shots exist to catch.
        const failure = await page.getByTestId('calibration-error').count();
        if (failure > 0) {
          throw new Error(`${card.name}: calibration refused - ${await page.getByTestId('calibration-error').innerText()}`);
        }

        if (card.after) await card.after(d);
        if ((await d.testId('data-extraction-card').count()) > 0) await toolDown(d);
        {
          const b = (await page.locator('canvas').first().boundingBox())!;
          const v = (await page.getByTestId('view-state').textContent()) ?? '';
          // eslint-disable-next-line no-console
          console.log(`PROBE ${card.name}: canvas ${Math.round(b.width)}x${Math.round(b.height)} CSS at (${Math.round(b.x)},${Math.round(b.y)}) | ${v.trim()}`);
        }
        // ⚑ `device`, not the CSS default - otherwise the 2x above is thrown
        // away at the moment of capture and the file comes out half-size.
        await page.screenshot({ path: path.join(OUT, `${card.name}.png`), scale: 'device' });
        await app.close();
      },
      180000
    );
  }
});

/**
 * THE USER GUIDE'S FIGURES (plottracer-book, guide/), taken the 2.7 way: Capture
 * figure, [Automatic axis detection], Calibrate, the legend, Auto-extract all series.
 *
 * ⚑ The route the guide's quick start prints, driven click for click, so the guide
 * cannot describe a step the app does not take. Each frame waits for what the step
 * produces and throws when it does not arrive, rather than photographing a card
 * that is still thinking.
 *
 * Usage:
 *   GUIDE_SHOTS=1 SHOT_OUT=/tmp/guide npx vitest run ui/__tests__/websiteShots.e2e.test.ts
 */
const GUIDE = process.env['GUIDE_SHOTS'] === '1';

async function shot(name: string) {
  await page.mouse.move(5, 5);
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(OUT, `${name}.png`), scale: 'device' });
}

/** Capture, pick the type, let [Automatic axis detection] fill the walk; waits for `last` chip to hold a number. */
async function detectAxes(sample: string, type: string, last: string) {
  await launch(sample);
  await page.getByTestId('axes-type-trigger').click();
  await page.getByTestId(`axes-option-${type}`).click();
  await page.getByTestId('capture-figure').click();
  await page.waitForTimeout(400);
  await page.getByTestId('auto-axis-detect').click();
  const deadline = Date.now() + 60000;
  for (;;) {
    const chip = ((await page.getByTestId(`calib-chip-${last}`).textContent()) ?? '').replace(/\s/g, '');
    if (/\d/.test(chip.replace(/^[A-Za-z]+\d?/, '')) || /^Catn\d/.test(chip)) break;
    if (Date.now() > deadline) throw new Error(`${sample}: detection placed no ${last} (chip reads "${chip}")`);
    await page.waitForTimeout(300);
  }
  await page.waitForTimeout(500);
}

async function calibrate(sample: string) {
  await page.getByTestId('run-calibration').click();
  await page.waitForTimeout(700);
  if ((await page.getByTestId('calibration-error').count()) > 0) {
    throw new Error(`${sample}: calibration refused - ${await page.getByTestId('calibration-error').innerText()}`);
  }
}

async function autoLegend(sample: string) {
  await page.getByTestId('mode-legend').click();
  await page.getByTestId('legend-auto-detect').click();
  const deadline = Date.now() + 60000;
  for (;;) {
    const rects = JSON.parse((await page.getByTestId('masked-areas').getAttribute('data-rects')) ?? '[]') as { kind?: string }[];
    if (rects.some((r) => r.kind === 'legend')) break;
    if (Date.now() > deadline) throw new Error(`${sample}: Auto detect legend found no legend`);
    await page.waitForTimeout(300);
  }
}

async function autoExtract(): Promise<string[]> {
  await page.getByTestId('mode-data-extraction').click();
  await page.getByTestId('auto-extract-all').click();
  await page.getByTestId('auto-extract-said').waitFor({ timeout: 120000 });
  await page.waitForTimeout(600);
  return page.getByTestId('auto-extract-said').locator('[data-testid^="auto-extract-said-"]').allInnerTexts();
}

describe.runIf(GUIDE)('user guide figures', () => {
  beforeAll(() => {
    mkdirSync(OUT, { recursive: true });
  });
  afterEach(async () => {
    if (app) await app.close().catch(() => undefined);
  });

  it('quick start: the stress-strain curve, detected, calibrated and auto-extracted', async () => {
    await detectAxes('xy-stress-strain', 'xy', 'y2');
    await shot('guide-qs-detected');
    await calibrate('xy-stress-strain');
    const said = await autoExtract();
    console.log('quick start said:', said);
    expect(said[0]).toMatch(/^Series 1: 1 line, \d+ points$/);
    await shot('guide-qs-extracted');
  }, 300000);

  it('auto-extract: four series in one ink, told apart by their line style', async () => {
    await detectAxes('xy-dashed-release', 'xy', 'y2');
    await calibrate('xy-dashed-release');
    await autoLegend('xy-dashed-release');
    await shot('guide-legend');
    const said = await autoExtract();
    console.log('auto-extract said:', said);
    expect(said.filter((t) => /^Formulation [A-D]: 1 line/.test(t)).length).toBe(4);
    await shot('guide-autoextract');
  }, 300000);

  // ⚑ the hero, on the guide's cover and in its Interface chapter, and copied to the website as docs/assets/shot-hero.png,
  // since 2026-11-09: the dash-coded figure left five pieces to check
  it('hero: four blends in four colours, legend detected and every series read, nothing to check', async () => {
    await detectAxes('xy-multiseries-modulus', 'xy', 'y2');
    await calibrate('xy-multiseries-modulus');
    await autoLegend('xy-multiseries-modulus');
    const said = await autoExtract();
    console.log('hero said:', said);
    expect(said.filter((t) => /^Blend [A-D]: 1 line/.test(t)).length).toBe(4);
    expect(await page.getByTestId('places-to-check').locator('li').count()).toBe(0);
    await page.getByTestId('mode-pan').click();
    await shot('guide-hero');
  }, 300000);

  it('grouped bars: categories detected, names offered and used, every series read', async () => {
    await detectAxes('bar-grouped-viability', 'bar', 'c2');
    await calibrate('bar-grouped-viability');
    await page.getByTestId('name-offer-use').waitFor({ timeout: 60000 });
    await shot('guide-bar-categories');
    await page.getByTestId('name-offer-use').click();
    await page.waitForTimeout(500);
    await page.getByTestId('category-read').click();
    await autoLegend('bar-grouped-viability');
    const said = await autoExtract();
    console.log('bars said:', said);
    await page.getByTestId('mode-pan').click();
    await shot('guide-bar');
  }, 300000);

  it('hatched bars: whole bars from the detector, no legend', async () => {
    await detectAxes('bar-hatched-extraction-yield', 'bar', 'c2');
    await calibrate('bar-hatched-extraction-yield');
    await page.getByTestId('name-offer-use').waitFor({ timeout: 60000 });
    await page.getByTestId('name-offer-use').click();
    await page.waitForTimeout(400);
    await page.getByTestId('category-read').click();
    const said = await autoExtract();
    console.log('hatched said:', said);
    await page.getByTestId('mode-pan').click();
    await shot('guide-hatched');
  }, 300000);
});


/**
 * AN AGENT AT WORK (v2.8), for the website's New in 2.8 and the guide's agents chapter.
 *
 * ⚑ A real agent session over the real server, not a staged strip: every tool call below is one an agent makes, and
 * each frame waits for the screen to show what the call did. The person's one part is the one the strip asks for:
 * pressing Calibrate after checking the points.
 *
 * Usage:
 *   AGENT_SHOTS=1 SHOT_OUT=/tmp/agent npx vitest run ui/__tests__/websiteShots.e2e.test.ts
 */
const AGENT = process.env['AGENT_SHOTS'] === '1';

describe.runIf(AGENT)('an agent at work', () => {
  beforeAll(() => {
    mkdirSync(OUT, { recursive: true });
  });
  afterEach(async () => {
    if (app) await app.close().catch(() => undefined);
  });

  it('the modulus figure: the agent detects, the person calibrates, a round waits, the agent points', async () => {
    const SAMPLE = 'xy-multiseries-modulus';
    const folder = mkdtempSync(path.join(os.tmpdir(), 'plottracer-shot-agent-'));
    copyFileSync(path.join(REPO_ROOT, 'samples', `${SAMPLE}.png`), path.join(folder, 'modulus.png'));
    await launch(null);
    // Settings ▸ Agents, as a person turns it on
    await page.getByTestId('settings-trigger').click();
    await page.getByTestId('setting-agentsEnabled').check();
    await page.getByTestId('setting-agents-address').waitFor({ state: 'visible', timeout: 10000 });
    const url = ((await page.getByTestId('setting-agents-address').textContent()) ?? '').trim();
    const token = /Bearer ([0-9a-f]+)/.exec((await page.getByTestId('setting-agents-config').textContent()) ?? '')![1]!;
    await app.evaluate(({ dialog }, p) => { dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [p] }); }, folder);
    await page.getByTestId('setting-agentFolder-choose').click();
    await expect.poll(async () => (await page.getByTestId('setting-agentFolder').textContent()) ?? '').toBe(folder);
    // ⚑ rounds of 3, so the round that waits holds the three steps this figure takes: detect, legend, extract
    await page.getByTestId('setting-agentRoundSize').fill('3');
    await page.getByTestId('setting-agentRoundSize').blur();
    // the way a person leaves a card: a click outside it, on the status bar
    await page.mouse.click(10, 930);
    await page.getByTestId('settings-panel').waitFor({ state: 'detached' });

    const rpc = async (body: unknown, session?: string) => fetch(url, {
      method: 'POST',
      headers: {
        'content-type': 'application/json', accept: 'application/json, text/event-stream', authorization: `Bearer ${token}`,
        ...(session ? { 'mcp-session-id': session } : {}),
      },
      body: JSON.stringify(body),
    });
    const init = await rpc({ jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'Claude Code', version: '1' } } });
    const mcp = init.headers.get('mcp-session-id')!;
    let id = 10;
    const call = async (name: string, args: unknown = {}) => {
      const j = await (await rpc({ jsonrpc: '2.0', id: id++, method: 'tools/call', params: { name, arguments: args } }, mcp)).json();
      const r = j.result as { isError?: boolean; content: { type: string; text?: string }[] };
      const text = r.content.filter((c) => c.type === 'text').map((c) => c.text).join('\n');
      if (r.isError) throw new Error(`${name}: ${text}`);
      return text;
    };

    // the agent opens the figure and detects the axes; then the strip waits for the person
    await call('open_figure', { path: 'modulus.png' });
    await call('capture_figure');
    await call('set_graph_type', { type: 'xy' });
    await call('detect_axes');
    await expect.poll(async () => (await page.getByTestId('agent-strip').textContent()) ?? '', { timeout: 60000 }).toMatch(/press Calibrate/);
    await shot('shot-agent-check');

    // the person checks the points and presses Calibrate, as the strip asks
    await page.getByTestId('run-calibration').click();
    await expect.poll(async () => call('get_state'), { timeout: 20000 }).toMatch(/Calibration: done/);

    // the agent reads the legend and extracts every series: the round is full, so it waits for the person
    await call('detect_legend');
    await call('auto_extract');
    await page.getByTestId('agent-approve').waitFor({ timeout: 20000 });
    await shot('shot-agent-round');

    // the person approves and folds the card (Pan); then the agent points at two places. In this order because a
    // click takes the agent's marks down.
    await page.getByTestId('agent-approve').click();
    await page.getByTestId('mode-pan').click();
    const state = await call('get_state');
    const [, w, h] = /, (\d+) × (\d+) pixels\./.exec(state)!.map(Number) as number[];
    // ⚠️ the marks are placed through the sample's truth anchors, which are in the figure's own pixels; a capture that
    // cropped would put them elsewhere, so the frame is refused rather than taken
    expect([w, h]).toEqual([900, 700]);
    const truth = JSON.parse(readFileSync(path.join(REPO_ROOT, 'samples', `${SAMPLE}.truth.json`), 'utf8')) as {
      calibration: { anchors: Record<'x1' | 'x2' | 'y2', { px: number; py: number; value: number }> };
    };
    const { x1, x2, y2 } = truth.calibration.anchors;
    const px = (x: number, y: number) => ({
      x: Math.round(x1.px + ((x - x1.value) / (x2.value - x1.value)) * (x2.px - x1.px)),
      y: Math.round(x1.py + (y / y2.value) * (y2.py - x1.py)),
    });
    await call('point_out', { marks: [
      { at: px(100, 1462), say: 'Blend A at 100 °C, the stiffest blend there' },
      { at: px(100, 691), say: 'Blend D at 100 °C, about half of Blend A' },
    ] });
    await page.getByTestId('agent-marks').waitFor({ timeout: 10000 });
    await shot('shot-agent-marks');
  }, 300000);
});
