/**
 * What an agent is told (v2.7, docs/v2.8-mcp-cases.md). The window gathers the
 * facts (useAgentBridge); the pure functions here decide the words and the
 * picture, so they can be tested without one.
 *
 * ⚑ The agent is Parallel Universe David's machine cousin: it can use only what
 * a tool description or a tool result tells it. So the descriptions say what
 * the agent may NOT do as plainly as what it may, and every result names the
 * series it is about (M9a).
 */

export interface AgentTool {
  name: string;
  description: string;
  inputSchema: { type: 'object'; properties: Record<string, unknown>; required?: string[]; additionalProperties?: boolean };
}

// ── the shapes every tool's arguments share ─────────────────────────────────
// ⚑ One spelling each, so the agent reads a pixel, a rectangle or a series the
// same way in every tool, and the tool list it reads first stays short (David,
// 2026-11-29). The conventions are said once, in get_state's description, and
// only the tool's own object refuses unknown keys: nothing reads the nested ones.

/** A figure pixel: x to the right, y down from the top-left corner. */
export const PIXEL = { type: 'object', properties: { x: { type: 'number' }, y: { type: 'number' } }, required: ['x', 'y'] } as const;
/** A rectangle in figure pixels. */
export const RECT = {
  type: 'object',
  properties: { x: { type: 'number' }, y: { type: 'number' }, width: { type: 'number' }, height: { type: 'number' } },
  required: ['x', 'y', 'width', 'height'],
} as const;
/** A series by its number (from 1, as on screen; resolveSeries refuses one that does not exist) or its exact name. */
export const SERIES = { type: ['integer', 'string'] } as const;
/** One series or several. */
export const SERIES_LIST = { type: ['integer', 'string', 'array'], items: SERIES, minItems: 1 } as const;
/** Point numbers, as list_points gives them. */
export const POINT_NUMBERS = { type: 'array', items: { type: 'integer', minimum: 1 } } as const;
export const NO_ARGS: AgentTool['inputSchema'] = { type: 'object', properties: {}, additionalProperties: false };

/** The tools that only LOOK (M4, M5). The doing tools are in agentDoing.ts. */
export const SEEING_TOOLS: readonly AgentTool[] = [
  {
    name: 'get_state',
    description:
      'Where the work stands: the open figure and its size (for a PDF, drawn or a picture, which decides whether Find lines reads its drawing), the graph type, whether the user has calibrated it (if not, the step on screen), the prompt the user sees, every series (number, name, colour, points, level) and the places to check. Call it first, and when a tool says the figure changed. Everywhere, a pixel is a figure pixel (x right, y down from its top-left), and series and points are numbered from 1 as on screen; there is no current series, so name it each time.',
    inputSchema: NO_ARGS,
  },
  {
    name: 'view_figure',
    description:
      'A picture of the figure as PlotTracer shows it, with its marks (calibration, points, lines, places to check): the whole figure, or a region at the zoom you ask (picture pixels per figure pixel, e.g. 4; reduced if too large). Marks magnify with the figure and can cover the ink at a high zoom; marks: false shows the figure alone, as the eye button does. Never moves the user\'s view.',
    inputSchema: {
      type: 'object',
      properties: { region: RECT, zoom: { type: 'number' }, marks: { type: 'boolean' } },
      additionalProperties: false,
    },
  },
];

// ── get_state ────────────────────────────────────────────────────────────────

export interface AgentSeries {
  /** Position in the series list, from 0. The agent sees and names it from 1,
   * the way the screen counts ("Series 1"), so the two never disagree. */
  index: number;
  name: string;
  colour: [number, number, number];
  pointCount: number;
  level: { value: number; source: string } | null;
  selected: boolean;
  /** What the series holds when its record is not points (bars, bins, a
   * heatmap's cells) - said in place of the point count. */
  record?: string | null;
  /** What Find lines read off the line's printed label, offered beside its Level. */
  labelRead?: { text: string; value: number | null; refused: string | null } | null;
  /** v2.8 C4: the series' curve fit, as its equation, when it has one. */
  curveFit?: string | null;
  /** v2.8 C9: geometry is on for the series (its summary, one line). */
  geometry?: string | null;
}

export interface AgentStateInput {
  figure: { fileName: string | null; width: number; height: number; page?: { page: number; count: number } } | null;
  graphType: string;
  calibrated: boolean;
  /** The calibration walk's current step, while it is not done. */
  step: { index: number; count: number; label: string } | null;
  /** The sentence in the bottom tips bar - the same words the user reads. */
  tip: string | null;
  series: readonly AgentSeries[];
  places: readonly { kind: string; at: readonly [number, number]; text: string }[];
  /** M14 (R9): how the agent is working - in rounds or automatic, and whether it waits. */
  working?: string | null;
  /** The calibration points the user has placed, in walk order, with what they
   * typed for each - so an agent can catch a typo such as 1.2 for 12. */
  calibration?: readonly AgentCalibPoint[];
  /** The tools the user has on screen, read off the left rail in its order,
   * so an agent can point the user to one (role-play 2026-10-12). */
  screenTools?: readonly { name: string; greyed: string | null; choices?: readonly string[]; greyedChoices?: readonly { name: string; reason: string }[] }[];
  /** What one figure pixel is worth on the axes (pixelResolution), where they are two numbers. */
  resolution?: string | null;
  /** v2.8 C9: the Measurements card's rows, newest first as the card lists them, and the scale when set. */
  measurements?: readonly { kind: string; value: string; note?: string }[];
  measureScale?: string | null;
  /** v2.8 P11: the agent's last marks (point_out), and whether the person has taken them down. */
  marks?: { count: number; up: boolean } | null;
  /** v2.7 V21: the calibration card's line on what the figure is (drawn, a
   * picture, partly each), in its own words; absent for a plain picture. */
  figureKind?: string | null;
  /** v2.8 A3: whether the figure has been captured (Capture figure, the walk's first step). */
  captured?: boolean;
  /** v2.8 A3, A16: the graph types, by id, with the one PlotTracer suggests for this figure. */
  graphTypes?: readonly { id: string; label: string; suggested: boolean }[];
  /** v2.8 A4: the data area, in figure pixels, once marked. */
  dataArea?: { x: number; y: number; width: number; height: number } | null;
  /** v2.8 A6: the legend's rectangle, once marked or detected. */
  legend?: { x: number; y: number; width: number; height: number } | null;
  /** v2.8 A13: a Trace Challenge round is being played. */
  challenge?: boolean;
  /** v2.8 A22: who pressed Calibrate - the user, or an agent (with Agents may calibrate without me). */
  calibratedBy?: 'user' | 'agent';
  /** v2.8 A19: the category names read from the labels, offered as the card's Use them offers them. */
  categoryNamesOffered?: readonly string[] | null;
}

export interface AgentCalibPoint {
  label: string;
  px: number;
  py: number;
  values: readonly { label: string; value: string }[];
}

const r1 = (v: number) => Math.round(v * 10) / 10;
function describeCalibPoints(points: readonly AgentCalibPoint[]): string {
  return points
    .map((p) => `${p.label} at pixel (${r1(p.px)}, ${r1(p.py)})${p.values.map((v) => `, ${v.label} = ${v.value}`).join('')}`)
    .join('; ');
}

export const NOT_CALIBRATED =
  'This figure is not calibrated yet. Run detect_axes to place its calibration points (capture_figure and set_graph_type first, if get_state says they are not done); the user then checks the points and presses Calibrate in PlotTracer. Or ask the user to calibrate it. Then call get_state.';

/** v2.8 A13: the reason the card's greyed tools give during a Trace Challenge round (engine/toolMode.ts BY_HAND_REASON). */
export const CHALLENGE_REFUSAL = 'The Trace Challenge is traced by hand.';

/** A rectangle in figure pixels, as every agent result gives one. */
export const box = (r: { x: number; y: number; width: number; height: number }) =>
  `x ${Math.round(r.x)} to ${Math.round(r.x + r.width)}, y ${Math.round(r.y)} to ${Math.round(r.y + r.height)}`;

/** The graph types as set_graph_type takes them: id, the picker's name, and PlotTracer's suggestion. */
export function graphTypesList(types: readonly { id: string; label: string; suggested: boolean }[]): string {
  return types.map((t) => `${t.id} (${t.label}${t.suggested ? ', suggested' : ''})`).join(', ');
}

const hex = ([r, g, b]: readonly [number, number, number]) =>
  `#${[r, g, b].map((c) => Math.round(c).toString(16).padStart(2, '0')).join('')}`;

export function describeSeries(s: AgentSeries): string {
  const level = s.level ? `level ${s.level.value} (${s.level.source})` : 'no level';
  const lr = s.labelRead;
  const offered = !lr
    ? ''
    : lr.value !== null && !(s.level?.source === 'label' && s.level.value === lr.value)
      ? `, its label reads "${lr.text}" = ${lr.value} (offered; use_label_read takes it)`
      : lr.value === null
        ? `, its label ${lr.text ? `read as "${lr.text}"` : 'could not be read'} was not used${lr.refused ? ` - ${lr.refused}` : ''}`
        : '';
  const holds = s.record ?? `${s.pointCount} ${s.pointCount === 1 ? 'point' : 'points'}`;
  const fit = s.curveFit ? `, curve fit ${s.curveFit}` : '';
  const geo = s.geometry ? `, geometry: ${s.geometry}` : '';
  return `[${s.index + 1}] "${s.name}" - ${holds}, ${level}${offered}, colour ${hex(s.colour)}${fit}${geo}${s.selected ? ', selected on screen' : ''}`;
}

export function describeState(st: AgentStateInput): string {
  if (!st.figure) {
    return 'No figure is open in PlotTracer. Open one with open_figure (list_folder shows what you may open), or ask the user to open one.';
  }
  const lines: string[] = [];
  const page = st.figure.page ? `, page ${st.figure.page.page} of ${st.figure.page.count}` : '';
  lines.push(`Figure: ${st.figure.fileName ?? 'unnamed'}${page}, ${st.figure.width} × ${st.figure.height} pixels.`);
  if (st.figureKind) lines.push(`The calibration card says: "${st.figureKind}"`);
  if (st.challenge) lines.push(`A Trace Challenge round is being played. ${CHALLENGE_REFUSAL} Your tools that change data are refused until it ends.`);
  if (st.captured === false) {
    lines.push('The figure is not captured yet: capture_figure makes it (or a region of it) the figure to calibrate and trace on, as Capture figure does.');
  }
  lines.push(`Graph type: ${st.graphType}.`);
  if (!st.calibrated && st.graphTypes?.length) lines.push(`Graph types: ${graphTypesList(st.graphTypes)}. set_graph_type picks one.`);
  if (st.dataArea !== undefined) {
    lines.push(st.dataArea ? `Data area: ${box(st.dataArea)}. The automatic tools search only inside it.` : 'Data area: not marked (mark_data_area, or detect_axes finds it).');
  }
  if (st.legend !== undefined) {
    lines.push(st.legend ? `Legend: marked, ${box(st.legend)}; every reader leaves it out, and auto_extract reads its entries.` : 'Legend: not marked (detect_legend, or mark_legend).');
  }
  if (st.categoryNamesOffered?.length) {
    lines.push(`Category names offered (read from the labels): ${st.categoryNamesOffered.map((n) => `"${n}"`).join(', ')}. use_category_names takes them.`);
  }
  const placed = st.calibration ?? [];
  if (st.calibrated && st.calibratedBy === 'agent') {
    lines.push(`Calibration: done by the agent, not checked by a person.${placed.length ? ` The points Automatic axis detection placed: ${describeCalibPoints(placed)}.` : ''}`);
  } else if (st.calibrated) {
    lines.push(`Calibration: done (by the user).${placed.length ? ` The points they placed: ${describeCalibPoints(placed)}.` : ''}`);
  } else {
    const step = st.step ? ` The walk is on step ${st.step.index + 1} of ${st.step.count}: "${st.step.label}".` : '';
    const sofar = placed.length ? ` Placed so far: ${describeCalibPoints(placed)}.` : '';
    lines.push(`Calibration: not done.${step}${sofar} ${NOT_CALIBRATED}`);
  }
  if (st.calibrated && st.resolution) lines.push(st.resolution);
  if (st.working) lines.push(st.working);
  const marks = marksStateLine(st.marks ?? null);
  if (marks) lines.push(marks);
  if (st.tip) lines.push(`On screen now: "${st.tip}"`);
  if (st.screenTools?.length) {
    // v2.8 A11: a card's greyed tools too, each with the reason its hover gives
    const greys = (t: { greyedChoices?: readonly { name: string; reason: string }[] }) =>
      t.greyedChoices?.length ? `, and greys ${t.greyedChoices.map((g) => `${g.name} ("${g.reason}")`).join(', ')}` : '';
    const tools = st.screenTools.map((t) => `${t.name}${t.choices?.length ? `, whose card offers ${t.choices.join(', ')}${greys(t)}` : ''}${t.greyed ? `, greyed: "${t.greyed}"` : ''}`);
    lines.push(`The user's tools on screen (the left rail, top to bottom): ${tools.join('; ')}.`);
  }
  lines.push(`Series (${st.series.length}):`);
  for (const s of st.series) lines.push(`  ${describeSeries(s)}`);
  if (st.measurements?.length) {
    lines.push(`Measurements (${st.measurements.length}, newest first, as the Measurements card lists them):`);
    for (const m of st.measurements) lines.push(`  - ${m.kind}: ${m.value}${m.note ? ` (${m.note})` : ''}`);
  }
  if (st.measureScale) lines.push(`Measure scale: ${st.measureScale}.`);
  if (st.places.length) {
    lines.push(`Places to check (${st.places.length}):`);
    for (const p of st.places) lines.push(`  - ${p.kind} at (${Math.round(p.at[0])}, ${Math.round(p.at[1])}): ${p.text}`);
  }
  return lines.join('\n');
}

/**
 * What one figure pixel is worth on each axis, measured off the calibration at
 * a point (David 2026-11-29: qwen36 read three equal neighbouring values as a
 * fault; they were one pixel row). Null where the axes are not two numbers.
 */
export function pixelResolution(axes: { pixelToData(px: number, py: number): readonly (number | null)[] }, at: { x: number; y: number }): string | null {
  const here = axes.pixelToData(at.x, at.y);
  const right = axes.pixelToData(at.x + 1, at.y);
  const down = axes.pixelToData(at.x, at.y + 1);
  const dx = Math.abs((right[0] ?? NaN) - (here[0] ?? NaN));
  const dy = Math.abs((down[1] ?? NaN) - (here[1] ?? NaN));
  if (!(dx > 0) || !(dy > 0) || !Number.isFinite(dx) || !Number.isFinite(dy)) return null;
  const f = (v: number) => String(+v.toPrecision(3));
  return `One figure pixel is about ${f(dx)} in X and ${f(dy)} in Y here, so neighbouring points can read the same value: that is the figure's resolution, not a fault.`;
}

/** P11: whether the agent's marks are still up, so it never refers to one the person took down. */
export function marksStateLine(m: { count: number; up: boolean } | null): string | null {
  if (!m) return null;
  return m.up ? `Your marks on the figure: ${m.count}, up.` : 'Your marks on the figure: taken down by the person.';
}

// ── view_figure ──────────────────────────────────────────────────────────────

/** The longest side a picture may have - what a vision model takes in without
 * shrinking it again, so a zoom the agent asked for is the zoom it sees. */
export const MAX_PICTURE_SIDE = 1568;

export type ViewPlan =
  | { x: number; y: number; width: number; height: number; scale: number; outWidth: number; outHeight: number; note?: string }
  | { error: string };

export function planView(opts: {
  imageWidth: number;
  imageHeight: number;
  region?: { x: number; y: number; width: number; height: number };
  zoom?: number;
}): ViewPlan {
  const { imageWidth: W, imageHeight: H } = opts;
  const r = opts.region ?? { x: 0, y: 0, width: W, height: H };
  const x0 = Math.max(0, Math.floor(r.x));
  const y0 = Math.max(0, Math.floor(r.y));
  const x1 = Math.min(W, Math.ceil(r.x + r.width));
  const y1 = Math.min(H, Math.ceil(r.y + r.height));
  if (!(x1 > x0 && y1 > y0)) {
    return { error: `That region is outside the figure, which is ${W} × ${H} pixels.` };
  }
  const width = x1 - x0;
  const height = y1 - y0;
  const fit = MAX_PICTURE_SIDE / Math.max(width, height);
  const asked = opts.zoom !== undefined && Number.isFinite(opts.zoom) && opts.zoom > 0 ? opts.zoom : Math.min(1, fit);
  const scale = Math.min(asked, fit);
  const note =
    opts.zoom !== undefined && scale < opts.zoom
      ? `The zoom was reduced from ${opts.zoom} to ${+scale.toFixed(2)} to keep the picture within ${MAX_PICTURE_SIDE} pixels; ask for a smaller region to see it closer.`
      : undefined;
  return {
    x: x0,
    y: y0,
    width,
    height,
    scale,
    outWidth: Math.round(width * scale),
    outHeight: Math.round(height * scale),
    ...(note ? { note } : {}),
  };
}
