/**
 * What an agent may DO in PlotTracer (v2.7 phase 2, docs/v2.8-mcp-cases.md
 * M6-M13). Each tool goes through the same model a click goes through - the
 * session, and the Workspace's own handlers for the things only it holds (Find
 * lines, the mask, the export) - so an agent meets the same guards and refusals
 * a person does.
 *
 * ⚑ M9a: every tool that reads or changes points names its series. There is no
 * "active series" an agent could be on by accident; the series it acts on is
 * made the selected one on screen, so the person sees which line it works on.
 *
 * ⚑ M11: one call that changes the figure is ONE entry on the shared Undo
 * history, and a call that changes nothing records none.
 */
import type { CalibrationSession, CalibratedAxes } from '../../../engine/calibrationSession.js';
import { dataExtractionToolGreyed, type ToolMode } from '../../../engine/toolMode.js';
import { autoExtractAllGreyed, shapesCounted } from '../../../engine/autoExtract.js';
import { box, CHALLENGE_REFUSAL, pixelResolution, describeSeries, graphTypesList, NOT_CALIBRATED, planView, SEEING_TOOLS, type AgentSeries, type AgentStateInput, type AgentTool, type ViewPlan } from './agentTools.js';
import { POINT_OUT_TOOL, type PointResolver } from './agentMarks.js';
import { curveFitReport, runCurveFit, setCurveFitState, type CurveFitModelId } from '../../../engine/curveFitPanel.js';
import { geometrySummary, runGeometry, setGeometryState } from '../../../engine/geometryPanel.js';
import { FIT_MODELS } from '../../../algorithms/nonlinearFit.js';
import { CURVE_FIT_MAX_DEGREE } from '../../../algorithms/curveFit.js';
import type { AnyAxes } from '../../../core/plotData.js';
import { AREA_NEEDS_THREE } from '../../../engine/measureCapture.js';

type Session = CalibrationSession<CalibratedAxes>;

export type ToolContent = { type: 'text'; text: string } | { type: 'image'; data: string; mimeType: string };
export interface ToolResult {
  content: ToolContent[];
  isError?: boolean;
}

export const USER_CHANGED = 'The user has changed the figure since your last step; call get_state.';

/** Everything the window lends the agent's tools. Workspace implements it; the
 * tests implement it over a real session. */
export interface AgentDoingHost {
  getState: () => AgentStateInput;
  renderRegion: (plan: Extract<ViewPlan, { scale: number }> & { marks?: boolean }) => string | null;
  session: () => Session;
  /** Place a data point exactly as a click on the canvas would, in the active
   * series, without recording an undo entry (the step does that once). */
  placeLikeClick: (x: number, y: number) => void;
  /** Record the step just made as ONE undo entry, remembered as the agent's. */
  commitStep: (label: string) => void;
  /** The agent's own undo (M11). */
  undoAgentStep: () => { undone: string } | 'user-changed' | 'none' | 'busy';
  /** Show these points as the selection on screen, in this series. */
  showSelection: (series: number, points: readonly number[]) => void;
  /** M7: the screen says an agent is waiting for the calibration. */
  waitingForCalibration: () => void;
  /** Wait until the screen shows the latest change, so a picture is current. */
  afterRender: () => Promise<void>;
  findLines: (colour: string, at?: readonly [number, number]) => Promise<{ text: string; error?: boolean }>;
  /** The ink colour under a figure pixel, as Find lines' own pipette reads it. */
  inkAt: (x: number, y: number) => string | null;
  maskArea: (rect: { x: number; y: number; width: number; height: number }) => string | null;
  /** The export text; 'active' is the active series alone, 'all' every series. */
  exportText: (format: AgentExportFormat, scope: 'active' | 'all') => { content: string } | { error: string };
  /** Writes into the chosen folder, if saving is allowed (checked by the main process). */
  saveFile: (name: string, content: string) => Promise<{ path: string } | { error: string }>;
  settings: () => { decimalComma: boolean; fullPrecision: boolean; agentMayCalibrate?: boolean };
  /** v2.8: one of the 2.7 cards' actions, done as its button does it; answered with what the card or the tips bar says. */
  card: (action: CardAction) => Promise<{ text: string; error?: boolean }>;
  /** v2.8 C5: the Measure tool's clicks, recorded as one measurement; the text is the Measurements card's row. */
  measure: (kind: MeasureKind, points: readonly { x: number; y: number }[]) => { text: string; error?: boolean };
  /** v2.8 C7: the Measure card's Set scale. */
  setScale: (from: { x: number; y: number }, to: { x: number; y: number }, distance: number, unit: string) => { text: string; error?: boolean };
}

type Region = { x: number; y: number; width: number; height: number };

/** The 2.7 cards' actions an agent may take (docs/v2.8-mcp-cases.md A5 to A19), each one button. */
export type CardAction =
  | { kind: 'capture'; region: Region | null }
  | { kind: 'graph-type'; id: string }
  | { kind: 'data-area'; region: Region }
  | { kind: 'detect-axes' }
  | { kind: 'calibrate' }
  | { kind: 'detect-legend' }
  | { kind: 'mark-legend'; region: Region }
  | { kind: 'auto-extract' }
  | { kind: 'colour-trace'; colour: string; shape: 'curve' | 'scatter' }
  | { kind: 'fill-region'; at: { x: number; y: number } }
  | { kind: 'erase'; region: Region }
  | { kind: 'use-category-names' };

export const AGENT_EXPORT_FORMATS = ['csv', 'tsv', 'json'] as const;
export type AgentExportFormat = (typeof AGENT_EXPORT_FORMATS)[number];

// ── the tools ────────────────────────────────────────────────────────────────

const SERIES_PROP = {
  description: 'The series to work on: its number from get_state (counted from 1, as on screen), or its exact name. Required - there is no current series.',
  oneOf: [{ type: 'integer', minimum: 1 }, { type: 'string' }],
};
const POINT_XY = {
  type: 'object',
  properties: { x: { type: 'number' }, y: { type: 'number' } },
  required: ['x', 'y'],
  additionalProperties: false,
};
const REGION = {
  type: 'object',
  description: 'A rectangle in figure pixels.',
  properties: { x: { type: 'number' }, y: { type: 'number' }, width: { type: 'number' }, height: { type: 'number' } },
  required: ['x', 'y', 'width', 'height'],
  additionalProperties: false,
};
const INDICES = { type: 'array', items: { type: 'integer', minimum: 1 }, description: 'Point numbers, as list_points gives them (counted from 1, as on screen).' };

/** v2.8 C1: the Curve Fit card's Model list, in its order. */
export const CURVE_MODELS: readonly string[] = ['polynomial', ...FIT_MODELS.map((m) => m.id)];
export const MEASURE_KINDS = ['distance', 'angle', 'area', 'slope', 'colour'] as const;
export type MeasureKind = (typeof MEASURE_KINDS)[number];
/** v2.8 C6: how many pixels each kind takes, and the refusal in the card's hint's words. */
const MEASURE_PIXELS: Record<MeasureKind, { count: number; refusal: string }> = {
  distance: { count: 2, refusal: 'A distance takes 2 pixels: point A, then point B.' },
  angle: { count: 3, refusal: 'An angle takes 3 pixels: the vertex, then the two arms.' },
  area: { count: 3, refusal: AREA_NEEDS_THREE },
  slope: { count: 2, refusal: 'A slope takes 2 pixels: two points on the line.' },
  colour: { count: 1, refusal: 'A colour takes 1 pixel.' },
};

/** How many points list_points shows when not asked for a count: a page, not the whole series (qwen36 asked for 242). */
const LIST_POINTS_DEFAULT = 50;

export const DOING_TOOLS: readonly AgentTool[] = [
  {
    name: 'list_folder',
    description: 'The figures in the folder the user chose for agents in Settings (images, PDF, TIFF). Only these can be opened.',
    inputSchema: { type: 'object', properties: {}, additionalProperties: false },
  },
  {
    name: 'open_figure',
    description: 'Open a figure from the folder the user chose for agents (a name from list_folder); for a PDF or a multi-page TIFF, the page to open (1 when left out). It replaces what is open, so it is refused while the user has unsaved work. Then the walk: capture_figure, set_graph_type, detect_axes, and the user checks the points and presses Calibrate; until then the tools that change data are refused.',
    inputSchema: { type: 'object', properties: { path: { type: 'string', description: 'A file name from list_folder.' }, page: { type: 'integer', minimum: 1 } }, required: ['path'], additionalProperties: false },
  },
  {
    name: 'capture_figure',
    description: 'Capture figure, the walk\'s first step: makes the whole figure, or the region you give, the figure to calibrate and trace on. A region crops to it (one figure out of a page with several). PlotTracer then suggests a graph type (get_state). Refused once the user has calibrated.',
    inputSchema: { type: 'object', properties: { region: REGION }, additionalProperties: false },
  },
  {
    name: 'set_graph_type',
    description: 'Pick the graph type, as the graph type picker does, by id (get_state lists them, with the one PlotTracer suggests). The user checks it with the calibration. Refused once the user has calibrated.',
    inputSchema: { type: 'object', properties: { type: { type: 'string' } }, required: ['type'], additionalProperties: false },
  },
  {
    name: 'mark_data_area',
    description: 'Mark the data area, as the calibration card\'s drag does: the rectangle inside the axes where the data is drawn. The automatic tools search only inside it. detect_axes marks it too.',
    inputSchema: { type: 'object', properties: { region: REGION }, required: ['region'], additionalProperties: false },
  },
  {
    name: 'detect_axes',
    description: 'Automatic axis detection, as the calibration card\'s button does: PlotTracer finds the axes, places the calibration points on the labelled ticks with the values read from their labels, and marks the data area. You never place calibration points yourself. The points are left for the user to check, and the figure is calibrated only when the user presses Calibrate; until then the tools that change data are refused. On a bar chart the category names read from the labels are offered after Calibrate (use_category_names). Refused once the user has calibrated.',
    inputSchema: { type: 'object', properties: {}, additionalProperties: false },
  },
  {
    name: 'calibrate',
    description: 'The calibration card\'s Calibrate button, after detect_axes: calibrates the figure from the points Automatic axis detection placed. Only when the user has switched on Agents may calibrate without me (Settings ▸ Agents); otherwise the user checks the points and presses Calibrate. A calibration you press is reported as not checked by a person, so look at the points first (view_figure on the axes). Refused once the figure is calibrated.',
    inputSchema: { type: 'object', properties: {}, additionalProperties: false },
  },
  {
    name: 'detect_legend',
    description: 'Legend ▸ Auto detect legend: PlotTracer finds the legend and lays it over the figure; every reader leaves it out, and auto_extract reads its entries to name the series.',
    inputSchema: { type: 'object', properties: {}, additionalProperties: false },
  },
  {
    name: 'mark_legend',
    description: 'Legend ▸ Mark legend: the rectangle round the figure\'s legend, in figure pixels. Every reader leaves it out, and auto_extract reads its entries to name the series.',
    inputSchema: { type: 'object', properties: { region: REGION }, required: ['region'], additionalProperties: false },
  },
  {
    name: 'auto_extract',
    description: 'Data extraction ▸ Auto-extract all series: every series the legend names is read with the tool that suits it, into a series of that name (series in one ink are told apart by line style or marker); with no legend, the series are the inks in the data area (the bar colours on a bar chart). Returns the card\'s report, one line per series, and the places to check. One step: undo takes it all back, and running it again replaces what it found.',
    inputSchema: { type: 'object', properties: {}, additionalProperties: false },
  },
  {
    name: 'colour_trace',
    description: 'Data extraction ▸ Colour trace: everything of one colour inside the data area, as a curve or as scattered points (touching markers are taken apart into one point each); on a bar chart, the whole bars of that colour. Give the colour as #rrggbb, or a figure pixel to take it from.',
    inputSchema: {
      type: 'object',
      properties: { colour: { type: 'string', pattern: '^#[0-9a-fA-F]{6}$' }, at: POINT_XY, shape: { enum: ['curve', 'scatter'] } },
      additionalProperties: false,
    },
  },
  {
    name: 'fill_region',
    description: 'Data extraction ▸ Fill a region: everything connected to the pixel at, in its colour, inside the data area, read as a curve into the series named, as a click with the tool picked does. One step. On a type where the card greys it, the refusal says why.',
    inputSchema: {
      type: 'object',
      properties: { series: SERIES_PROP, at: POINT_XY },
      required: ['series', 'at'],
      additionalProperties: false,
    },
  },
  {
    name: 'erase',
    description: 'The Eraser: everything inside the rectangle goes, in every series, as the Eraser\'s drag does; a bar, a box or an error bar goes whole. delete_points takes one series only.',
    inputSchema: { type: 'object', properties: { region: REGION }, required: ['region'], additionalProperties: false },
  },
  {
    name: 'use_category_names',
    description: 'Bar charts: take the category names PlotTracer read from the labels, as the calibration card\'s Use them does. get_state shows them when they are offered.',
    inputSchema: { type: 'object', properties: {}, additionalProperties: false },
  },
  {
    name: 'add_series',
    description: 'Add a new, empty series, as + Add beside the series list does, and name it (as the user typing the name). One series per curve or data set in the figure.',
    inputSchema: { type: 'object', properties: { name: { type: 'string' } }, required: ['name'], additionalProperties: false },
  },
  {
    name: 'rename_series',
    description: 'Rename a series, as the user typing in its name box. A name another series has is refused.',
    inputSchema: { type: 'object', properties: { series: SERIES_PROP, name: { type: 'string' } }, required: ['series', 'name'], additionalProperties: false },
  },
  {
    name: 'remove_series',
    description: 'Remove one or more whole series and their points, as Delete beside the series name does. One call is one step, so pass every series that goes together (for example the stray pieces Find lines found on another line). The ids after a removed series shift.',
    inputSchema: {
      type: 'object',
      properties: { series: { description: 'A series number or name, or a list of them.', oneOf: [SERIES_PROP.oneOf[0], SERIES_PROP.oneOf[1], { type: 'array', items: { oneOf: SERIES_PROP.oneOf }, minItems: 1 }] } },
      required: ['series'],
      additionalProperties: false,
    },
  },
  {
    name: 'list_points',
    description: 'The points of one series: each point\'s number, its figure pixel (x right, y down from the top-left corner), its values on the calibrated axes, and what PlotTracer measured about it (bridged across a gap, shared by touching lines, interpolated). Point numbers change when points are added or removed; list again after a change. It lists 50 at a time unless you ask for more (count), since every point listed fills your context; from pages on.',
    inputSchema: { type: 'object', properties: { series: SERIES_PROP, from: { type: 'integer', minimum: 1 }, count: { type: 'integer', minimum: 1 } }, required: ['series'], additionalProperties: false },
  },
  {
    name: 'place_points',
    description: 'Place points in a series, each recorded exactly as the user clicking that figure pixel. One call is one step on the Undo history, so pass all the points that belong together. Returns the values each point got and a close-up picture with the new points ringed - look at it to check they sit on the line.',
    inputSchema: { type: 'object', properties: { series: SERIES_PROP, points: { type: 'array', items: POINT_XY, minItems: 1 } }, required: ['series', 'points'], additionalProperties: false },
  },
  {
    name: 'place_guide_points',
    description: 'Lay guide points along ONE curve, as Data extraction ▸ Follow guide points does: each is recorded as the user clicking that figure pixel with Follow guide points on, and PlotTracer draws a smooth curve through them, filling in the points between. Use it for a curve Find lines breaks up (dotted, dashed, crossed). The guide points are measured; the points between them come from the drawn curve, not from the ink, so put a guide point wherever the curve bends. Give them in order along the curve; one call is one step. Returns the guide points and a close-up.',
    inputSchema: { type: 'object', properties: { series: SERIES_PROP, points: { type: 'array', items: POINT_XY, minItems: 1 } }, required: ['series', 'points'], additionalProperties: false },
  },
  {
    name: 'move_point',
    description: 'Move one point of a series to another figure pixel, as dragging it would. Returns its new values and a close-up picture.',
    inputSchema: { type: 'object', properties: { series: SERIES_PROP, point: { type: 'integer', minimum: 1 }, to: POINT_XY }, required: ['series', 'point', 'to'], additionalProperties: false },
  },
  {
    name: 'select_points',
    description: 'Select points of a series on screen, by number or by a rectangle, so the user sees which ones you mean. Changes no data.',
    inputSchema: { type: 'object', properties: { series: SERIES_PROP, points: INDICES, region: REGION }, required: ['series'], additionalProperties: false },
  },
  {
    name: 'delete_points',
    description: 'Delete points of a series, by number or every point of that series inside a rectangle. A found line with a stretch cut out of its middle becomes two lines, as on screen.',
    inputSchema: { type: 'object', properties: { series: SERIES_PROP, points: INDICES, region: REGION }, required: ['series'], additionalProperties: false },
  },
  {
    name: 'split_line',
    description: 'Split a line in two at one of its points, as Data extraction ▸ Split a line does (a closed line opens there). The second part becomes a new series.',
    inputSchema: { type: 'object', properties: { series: SERIES_PROP, point: { type: 'integer', minimum: 1 } }, required: ['series', 'point'], additionalProperties: false },
  },
  {
    name: 'join_lines',
    description: 'Join another line onto this one at their nearest ends; the gap between them is bridged and marked bridged. The other series is removed, so ids after it shift.',
    inputSchema: { type: 'object', properties: { series: SERIES_PROP, other: SERIES_PROP }, required: ['series', 'other'], additionalProperties: false },
  },
  {
    name: 'move_to_line',
    description: 'Move points of one line to another line, each slotted in where it sits along it.',
    inputSchema: { type: 'object', properties: { series: SERIES_PROP, points: INDICES, to: SERIES_PROP }, required: ['series', 'points', 'to'], additionalProperties: false },
  },
  {
    name: 'set_level',
    description: 'Contour plots only: set the level a contour line stands for, as the user typing it into the line\'s Level box. Pass null to clear it.',
    inputSchema: { type: 'object', properties: { series: SERIES_PROP, level: { type: ['number', 'null'] } }, required: ['series', 'level'], additionalProperties: false },
  },
  {
    name: 'use_label_read',
    description: 'Contour plots: take the level Find lines read off a line\'s printed label, as the Use button beside the line\'s Level does. It is recorded as read from the label (measured), not as typed. get_state shows which lines have a read on offer.',
    inputSchema: { type: 'object', properties: { series: { description: 'A series number or name, or a list of them.', oneOf: [SERIES_PROP.oneOf[0], SERIES_PROP.oneOf[1], { type: 'array', items: { oneOf: SERIES_PROP.oneOf }, minItems: 1 }] } }, required: ['series'], additionalProperties: false },
  },
  {
    name: 'find_lines',
    description: 'XY and contour plots: find every line of one colour inside the data area, as Data extraction ▸ Find lines does. Give the colour as #rrggbb, or a figure pixel ON a line to take the colour from. A second run replaces the lines the last one found (not ones the user worked on). With this_line_only and at, it is Find this line: only the line through that pixel is found and added, and the lines already there stay. Returns what the card says: lines found, gaps bridged, places to check.',
    inputSchema: {
      type: 'object',
      properties: { colour: { type: 'string', pattern: '^#[0-9a-fA-F]{6}$' }, at: POINT_XY, this_line_only: { type: 'boolean' } },
      additionalProperties: false,
    },
  },
  {
    name: 'mask_area',
    description: 'Mark a rectangle as holding no data (a printed label, an arrow, an inset), as Legend ▸ Mask an area does: it is laid over the figure and every reader leaves it out, and Find lines bridges a line across it. Mark the legend itself with detect_legend or mark_legend.',
    inputSchema: { type: 'object', properties: { region: REGION }, required: ['region'], additionalProperties: false },
  },
  {
    name: 'export',
    description: 'The extracted data, handed back as text in the same shape PlotTracer writes to a file (csv, tsv or json), shaped by the user\'s choices (decimal comma, full precision). Every series unless you name one. With save_as, it is also written into the folder chosen in Settings, if the user lets agents save.',
    inputSchema: {
      type: 'object',
      properties: {
        format: { enum: [...AGENT_EXPORT_FORMATS] },
        series: { description: 'One series to export (its number or name); every series when left out.', oneOf: SERIES_PROP.oneOf },
        save_as: { type: 'string', description: 'A file name inside the chosen folder.' },
      },
      required: ['format'],
      additionalProperties: false,
    },
  },
  // v2.8 C1 to C9 (David 2026-11-29: "and measurements in the image too? Why not?"): the analysis cards
  {
    name: 'curve_fit',
    description: 'Curve Fit ▸ Run, on XY graphs: fits a model to the series named, stores the fit on that series and draws it, as the card does. One step. The result is the card\'s output: the equation, R², RMS and n, and the card\'s warning when a fit did not settle. x_min and x_max restrict the fit to that x-range, as the card\'s restrict box does.',
    inputSchema: {
      type: 'object',
      properties: {
        series: SERIES_PROP,
        model: { type: 'string', enum: CURVE_MODELS, description: 'The card\'s Model list.' },
        degree: { type: 'integer', minimum: 1, maximum: CURVE_FIT_MAX_DEGREE, description: 'For polynomial only (the card\'s Degree): 1 is a straight line.' },
        x_min: { type: 'number' },
        x_max: { type: 'number' },
      },
      required: ['series', 'model'],
      additionalProperties: false,
    },
  },
  {
    name: 'clear_curve_fit',
    description: 'Curve Fit ▸ Clear: removes the fit from the series named. One step.',
    inputSchema: { type: 'object', properties: { series: SERIES_PROP }, required: ['series'], additionalProperties: false },
  },
  {
    name: 'geometry',
    description: 'Geometry ▸ Compute, on XY graphs: arc length, area and curvature of the series named, kept live as the series changes, as the card does. closed treats the series as a closed curve (the card\'s Closed curve box). One step.',
    inputSchema: { type: 'object', properties: { series: SERIES_PROP, closed: { type: 'boolean' } }, required: ['series'], additionalProperties: false },
  },
  {
    name: 'clear_geometry',
    description: 'Geometry ▸ Clear, for the series named. One step.',
    inputSchema: { type: 'object', properties: { series: SERIES_PROP }, required: ['series'], additionalProperties: false },
  },
  {
    name: 'measure',
    description: 'The Measure tool: records a measurement in the Measurements card and draws it, as clicks with the tool do; each pixel snaps to a data point close by, as a click does. Pixels in the order the card asks: distance, point A then point B; angle, the vertex then the two arms; area, the corners (3 or more), closed as Finish does; slope, two points (needs calibrated XY axes; in the axes\' units); colour, one pixel (its colour, and its value where a colour key is calibrated). Distances and areas are in pixels until set_scale gives a unit. One step.',
    inputSchema: {
      type: 'object',
      properties: {
        kind: { type: 'string', enum: ['distance', 'angle', 'area', 'slope', 'colour'] },
        points: { type: 'array', items: POINT_XY, minItems: 1 },
      },
      required: ['kind', 'points'],
      additionalProperties: false,
    },
  },
  {
    name: 'set_scale',
    description: 'Measure ▸ Set scale: two pixels a known distance apart, that distance and its unit (mm, µm, ...). Distances and areas then read in that unit, those already taken included. One step.',
    inputSchema: {
      type: 'object',
      properties: { from: POINT_XY, to: POINT_XY, distance: { type: 'number', exclusiveMinimum: 0 }, unit: { type: 'string' } },
      required: ['from', 'to', 'distance', 'unit'],
      additionalProperties: false,
    },
  },
  {
    name: 'undo',
    description: 'Take back your own latest step. Refused if the user has changed the figure since, so you never undo their work.',
    inputSchema: { type: 'object', properties: {}, additionalProperties: false },
  },
];

/** Every tool an agent can find, in the order tools/list gives them. */
export const AGENT_TOOLS: readonly AgentTool[] = [...SEEING_TOOLS, POINT_OUT_TOOL, ...DOING_TOOLS];

/** The tools that add or change data, refused before the figure is calibrated (M7). */
/** Undo waits while Find lines is reading, for the person and the agent alike. */
export const FIND_LINES_BUSY = 'Find lines is still reading the figure, so nothing was undone. Call undo again when it has finished.';

export const NEEDS_CALIBRATION: ReadonlySet<string> = new Set([
  'add_series', 'rename_series', 'remove_series', 'place_points', 'place_guide_points', 'move_point', 'select_points', 'delete_points', 'split_line', 'join_lines', 'move_to_line',
  'set_level', 'use_label_read', 'find_lines', 'mask_area', 'export', 'auto_extract', 'curve_fit', 'clear_curve_fit', 'geometry', 'clear_geometry', 'colour_trace', 'fill_region', 'erase', 'use_category_names',
]);

/** v2.8 A17: the steps before Calibrate, which are the user's once they have pressed it (M7, M13). */
export const BEFORE_CALIBRATE: ReadonlySet<string> = new Set(['capture_figure', 'set_graph_type', 'detect_axes', 'calibrate']);
/** v2.8 A21: calibrate, refused while the user approves the calibration. */
export const AGENT_MAY_NOT_CALIBRATE =
  'The user approves the calibration: they check the points and press Calibrate. (Settings ▸ Agents ▸ Agents may calibrate without me lets you press it.)';
export const CALIBRATION_IS_THE_USERS =
  "The figure is calibrated, and the calibration is the user's now: ask the user if it needs changing.";

/**
 * v2.8 A18: detect_axes fixed no calibration point. The card's sentence, word for word, then what the agent can do
 * about it: no tool places a calibration point (A23) or ticks a card option, so the user does it.
 */
export function detectAxesNothing(cardSays: string, dataArea: Region | null): string {
  const area = dataArea ? ` The data area is still marked: ${box(dataArea)}.` : '';
  const next = /Horizontal bars/.test(cardSays)
    ? ' No tool ticks Horizontal bars: ask the user to do it, then run detect_axes again.'
    : ' No tool places a calibration point: ask the user to calibrate the figure by hand, then call get_state.';
  return `The card says: "${cardSays}"${area}${next}`;
}

/** v2.8 A11: the agent's tools that are a Data extraction card tool, refused where the card greys it. */
const CARD_TOOL: Readonly<Record<string, ToolMode>> = {
  find_lines: 'find-lines',
  colour_trace: 'color-trace',
  fill_region: 'segment-fill',
  place_guide_points: 'interpolate',
  place_points: 'place-point',
  split_line: 'cut',
};

/** v2.8 A13: what an agent may still do while a Trace Challenge round is played (looking, and its own undo). */
const DURING_CHALLENGE: ReadonlySet<string> = new Set(['list_folder', 'list_points', 'select_points', 'export', 'undo']);

// ── M9a: which series ────────────────────────────────────────────────────────

export function seriesList(series: readonly AgentSeries[]): string {
  if (!series.length) return 'There are no series.';
  return `The series are:\n${series.map((s) => `  ${describeSeries(s)}`).join('\n')}`;
}

export function resolveSeries(arg: unknown, series: readonly AgentSeries[], what = 'series'): { index: number } | { error: string } {
  if (arg === undefined || arg === null || arg === '') {
    return { error: `Name the ${what}: pass its number from get_state. ${seriesList(series)}` };
  }
  if (typeof arg === 'number') {
    // the agent counts from 1, as the screen does
    if (Number.isInteger(arg) && series.some((s) => s.index === arg - 1)) return { index: arg - 1 };
    return { error: `There is no series ${arg}. ${seriesList(series)}` };
  }
  if (typeof arg === 'string') {
    const want = arg.trim();
    const hits = series.filter((s) => s.name.trim() === want);
    if (hits.length === 1) return { index: hits[0]!.index };
    if (hits.length > 1) {
      return { error: `${hits.length} series are called "${want}", so the name does not say which. Pass its number. ${seriesList(series)}` };
    }
    return { error: `No series is called "${want}". ${seriesList(series)}` };
  }
  return { error: `${what} has to be a series number or a series name. ${seriesList(series)}` };
}

// ── helpers ──────────────────────────────────────────────────────────────────

const text = (t: string): ToolResult => ({ content: [{ type: 'text', text: t }] });
const refuse = (t: string): ToolResult => ({ isError: true, content: [{ type: 'text', text: t }] });

function num(v: unknown): number | undefined {
  return typeof v === 'number' && Number.isFinite(v) ? v : undefined;
}

function readXY(v: unknown): { x: number; y: number } | null {
  if (!v || typeof v !== 'object') return null;
  const o = v as Record<string, unknown>;
  const x = num(o.x), y = num(o.y);
  return x === undefined || y === undefined ? null : { x, y };
}

function readRegion(v: unknown): { x: number; y: number; width: number; height: number } | null {
  if (!v || typeof v !== 'object') return null;
  const o = v as Record<string, unknown>;
  const [x, y, width, height] = [num(o.x), num(o.y), num(o.width), num(o.height)];
  if (x === undefined || y === undefined || width === undefined || height === undefined || width <= 0 || height <= 0) return null;
  return { x, y, width, height };
}

/** Point numbers as the agent gives them (from 1, as on screen) → indices. */
function readIndices(v: unknown): number[] | null {
  if (!Array.isArray(v) || !v.every((i) => typeof i === 'number' && Number.isInteger(i) && i >= 1)) return null;
  return [...new Set((v as number[]).map((i) => i - 1))];
}

/** One point number (from 1) → its index, or undefined. */
function readPoint(v: unknown): number | undefined {
  return typeof v === 'number' && Number.isInteger(v) && v >= 1 ? v - 1 : undefined;
}

/** How the agent sees a series and a point: counted from 1, as on screen. */
const sid = (index: number) => `[${index + 1}]`;
const pno = (index: number) => index + 1;

const fmt = (v: number) => (Number.isInteger(v) ? String(v) : String(+v.toPrecision(6)));

function valuesText(data: readonly (number | undefined)[] | null): string {
  if (!data) return 'no values';
  return `(${data.map((d) => (d === undefined || !Number.isFinite(d) ? '?' : fmt(d))).join(', ')})`;
}

interface PointView { x: number; y: number; data: (number | undefined)[] | null; role: string | null }

/** v2.8 (David 2026-11-29): a mark that names a data point lands on that point's pixel, numbered as list_points numbers it. */
export function markPointResolver(host: AgentDoingHost): PointResolver {
  return (series, point) => {
    const s = resolveSeries(series, host.getState().series);
    if ('error' in s) return s;
    const pts = pointsOf(host.session(), s.index);
    const k = readPoint(point);
    const p = k === undefined ? undefined : pts[k];
    const which = `series ${sid(s.index)} "${host.getState().series[s.index]?.name ?? ''}"`;
    if (!p) return { error: `There is no point ${String(point)} in ${which}, which has ${pts.length}.` };
    return { at: { x: p.x, y: p.y }, of: `point ${pno(k!)} of ${which}` };
  };
}

function pointsOf(session: Session, index: number): PointView[] {
  const ds = session.getDatasets()[index];
  if (!ds) return [];
  const axes = session.getAxes();
  const roles = session.getDataPointRolesFor(index);
  return ds.getAllPixels().map((p, k) => {
    const r = p.metadata?.['role'];
    const lineRole = r === 'bridged' || r === 'shared' ? r : null;
    return {
      x: p.x,
      y: p.y,
      data: axes ? (axes.pixelToData(p.x, p.y) as (number | undefined)[]) : null,
      role: lineRole ?? roles[k] ?? null,
    };
  });
}

function seriesNow(host: AgentDoingHost, index: number): AgentSeries | undefined {
  return host.getState().series.find((s) => s.index === index);
}

function named(host: AgentDoingHost, index: number): string {
  const s = seriesNow(host, index);
  if (!s) return `series ${sid(index)}`;
  const record = recordCount(host.session(), s.index) ?? `${s.pointCount} ${s.pointCount === 1 ? 'point' : 'points'}`;
  return `series ${sid(s.index)} "${s.name}" (now ${record})`;
}

/** A close-up around these figure pixels, at a zoom that makes a point's
 * placement checkable (M9). */
export function closeUpPlan(points: readonly { x: number; y: number }[], imageWidth: number, imageHeight: number) {
  const xs = points.map((p) => p.x), ys = points.map((p) => p.y);
  const margin = 30;
  let x0 = Math.min(...xs) - margin, x1 = Math.max(...xs) + margin;
  let y0 = Math.min(...ys) - margin, y1 = Math.max(...ys) + margin;
  const minSide = 80;
  if (x1 - x0 < minSide) { const c = (x0 + x1) / 2; x0 = c - minSide / 2; x1 = c + minSide / 2; }
  if (y1 - y0 < minSide) { const c = (y0 + y1) / 2; y0 = c - minSide / 2; y1 = c + minSide / 2; }
  const side = Math.max(x1 - x0, y1 - y0);
  const zoom = Math.max(1, Math.min(4, 640 / side));
  return planView({ imageWidth, imageHeight, region: { x: x0, y: y0, width: x1 - x0, height: y1 - y0 }, zoom });
}

async function withCloseUp(host: AgentDoingHost, words: string, points: readonly { x: number; y: number }[]): Promise<ToolResult> {
  const fig = host.getState().figure;
  if (!fig || !points.length) return text(words);
  await host.afterRender();
  const plan = closeUpPlan(points, fig.width, fig.height);
  if ('error' in plan) return text(words);
  const url = host.renderRegion(plan);
  if (!url) return text(words);
  return {
    content: [
      { type: 'text', text: words },
      { type: 'image', data: url.slice(url.indexOf(',') + 1), mimeType: 'image/png' },
      { type: 'text', text: `Close-up: figure pixels x ${plan.x} to ${plan.x + plan.width}, y ${plan.y} to ${plan.y + plan.height}, at zoom ${+plan.scale.toFixed(3)}. The points this step touched are ringed as selected.` },
    ],
  };
}

function inFigure(host: AgentDoingHost, p: { x: number; y: number }): boolean {
  const fig = host.getState().figure;
  return !!fig && p.x >= 0 && p.y >= 0 && p.x <= fig.width && p.y <= fig.height;
}

/** After a step that adds or removes series, ids may have shifted: say so with
 * the whole list, so the agent never acts on a stale id. */
function idsChanged(host: AgentDoingHost, before: number): string {
  const after = host.getState().series;
  return after.length === before ? '' : `\nThe series ids have changed. ${seriesList(after)}`;
}

// ── the dispatcher ───────────────────────────────────────────────────────────

/** Answer one of the doing tools, or null when `name` is not one of them. */
/**
 * A tuple type's record, counted the way it is recorded: a bar is two corner
 * clicks, a box five, so "8 points" for four bars told the agent nothing true
 * (role-play 2026-10-12). Null for the types whose record IS points.
 */
export function recordCount(session: CalibrationSession<CalibratedAxes>, index: number): string | null {
  const shape = session.getExportShape();
  if (shape !== 'tuples' && shape !== 'bins') return null;
  const noun = session.getConfig().tupleNoun ?? 'box';
  const whole = wholeShapes(session, index);
  const half = session.getTupleRows(index).length - whole;
  const clicks = session.getDatasets()[index]?.getCount() ?? 0;
  return `${shapesCounted(whole, noun)}${half ? `, and ${half} more half placed` : ''} (${clicks} ${clicks === 1 ? 'click' : 'clicks'})`;
}

/** How many of a series' shapes (bars, bins, boxes) have every corner placed. */
export function wholeShapes(session: CalibrationSession<CalibratedAxes>, index: number): number {
  return session.getTupleRows(index).filter((r) => r.points.every((p) => p !== null)).length;
}

export async function doAgentTool(name: string, rawArgs: unknown, host: AgentDoingHost): Promise<ToolResult | null> {
  if (!DOING_TOOLS.some((t) => t.name === name)) return null;
  const args = (rawArgs && typeof rawArgs === 'object' ? rawArgs : {}) as Record<string, unknown>;
  const state = host.getState();
  if (name === 'undo') {
    const r = host.undoAgentStep();
    if (r === 'user-changed') return refuse(USER_CHANGED);
    if (r === 'none') return refuse('You have no step left to undo.');
    if (r === 'busy') return refuse(FIND_LINES_BUSY);
    return text(`Undid your last step: ${r.undone}.`);
  }
  if (state.challenge && !DURING_CHALLENGE.has(name)) return refuse(CHALLENGE_REFUSAL);
  if (!state.figure) return refuse('No figure is open in PlotTracer. Ask the user to open one.');
  if (BEFORE_CALIBRATE.has(name) && state.calibrated) return refuse(CALIBRATION_IS_THE_USERS);
  if (NEEDS_CALIBRATION.has(name) && !state.calibrated) {
    host.waitingForCalibration();
    return refuse(NOT_CALIBRATED);
  }
  const session = host.session();
  // ⚑ v2.8 A11: a tool the card greys is refused with the card's hover reason, word for word, before anything runs
  const cardTool = CARD_TOOL[name];
  const greyed = name === 'auto_extract'
    ? autoExtractAllGreyed(session.getConfig(), { byHand: !!state.challenge })
    : cardTool ? dataExtractionToolGreyed(cardTool, session.getConfig(), { byHand: !!state.challenge }) : null;
  if (greyed) return refuse(greyed);
  const which = (key = 'series', what = 'series') => resolveSeries(args[key], state.series, what);

  // v2.8: the 2.7 cards' actions, each as its button does it (docs/v2.8-mcp-cases.md A5 to A19)
  const card = async (action: CardAction): Promise<ToolResult> => {
    const r = await host.card(action);
    return r.error ? refuse(r.text) : text(r.text);
  };
  const regionArg = (): Region | null => readRegion(args['region']);
  const NEEDS_REGION = 'Give the rectangle as region: { x, y, width, height } in figure pixels (x right, y down from the top-left corner).';
  switch (name) {
    case 'capture_figure': {
      if (args['region'] !== undefined && !regionArg()) return refuse(NEEDS_REGION);
      return card({ kind: 'capture', region: regionArg() });
    }
    case 'set_graph_type': {
      const types = state.graphTypes ?? [];
      const id = typeof args['type'] === 'string' ? args['type'].trim().toLowerCase() : '';
      const t = types.find((g) => g.id === id || g.label.toLowerCase() === id);
      if (!t) return refuse(`There is no graph type "${String(args['type'] ?? '')}". The types are: ${graphTypesList(types)}.`);
      return card({ kind: 'graph-type', id: t.id });
    }
    case 'mark_data_area':
    case 'mark_legend':
    case 'erase': {
      const r = regionArg();
      if (!r) return refuse(NEEDS_REGION);
      if (!inFigure(host, { x: r.x, y: r.y }) || !inFigure(host, { x: r.x + r.width, y: r.y + r.height })) {
        return refuse(`That rectangle is not inside the figure, which is ${state.figure.width} × ${state.figure.height} pixels.`);
      }
      return card(name === 'mark_data_area' ? { kind: 'data-area', region: r } : name === 'mark_legend' ? { kind: 'mark-legend', region: r } : { kind: 'erase', region: r });
    }
    case 'detect_axes':
      return card({ kind: 'detect-axes' });
    case 'calibrate':
      if (!host.settings().agentMayCalibrate) return refuse(AGENT_MAY_NOT_CALIBRATE);
      return card({ kind: 'calibrate' });
    case 'detect_legend':
      return card({ kind: 'detect-legend' });
    case 'auto_extract':
      return card({ kind: 'auto-extract' });
    case 'use_category_names':
      return card({ kind: 'use-category-names' });
    case 'colour_trace': {
      const at = readXY(args['at']);
      const colour = typeof args['colour'] === 'string' && /^#[0-9a-f]{6}$/i.test(args['colour']) ? args['colour'].toLowerCase() : at ? host.inkAt(at.x, at.y) : null;
      if (!colour) return refuse('Give the colour as #rrggbb, or at: a figure pixel on the ink to take it from.');
      return card({ kind: 'colour-trace', colour, shape: args['shape'] === 'scatter' ? 'scatter' : 'curve' });
    }
    case 'fill_region': {
      const s = which();
      if ('error' in s) return refuse(s.error);
      const at = readXY(args['at']);
      if (!at || !inFigure(host, at)) return refuse('at has to be a figure pixel {x, y} inside the figure, on the region to fill.');
      session.setActiveDataset(s.index);
      const before = new Set(pointsOf(session, s.index).map((p) => `${p.x},${p.y}`));
      const r = await host.card({ kind: 'fill-region', at });
      if (r.error) return refuse(r.text);
      const all = pointsOf(session, s.index);
      const added = all.flatMap((p, k) => (before.has(`${p.x},${p.y}`) ? [] : [k]));
      host.showSelection(s.index, added);
      return withCloseUp(host, `${r.text}\nInto ${named(host, s.index)}.`, added.map((k) => all[k]!));
    }
    case 'add_series': {
      const name = typeof args.name === 'string' ? args.name.trim() : '';
      if (!name) return refuse('name has to be the series\' name.');
      const before = session.getActiveDatasetIndex();
      const index = session.addDataset();
      const refusal = session.renameDataset(index, name);
      if (refusal) {
        session.removeDataset(index);
        session.setActiveDataset(before);
        return refuse(`${refusal} ${seriesList(host.getState().series)}`);
      }
      host.commitStep(`Added series "${name}"`);
      return text(`Added ${named(host, index)}. It is the selected series on screen. ${seriesList(host.getState().series)}`);
    }

    case 'rename_series': {
      const s = which();
      if ('error' in s) return refuse(s.error);
      const name = typeof args.name === 'string' ? args.name.trim() : '';
      if (!name) return refuse('name has to be the new name.');
      const old = seriesNow(host, s.index)!.name;
      if (old.trim() === name) return text(`${named(host, s.index)} already has that name.`);
      const refusal = session.renameDataset(s.index, name);
      if (refusal) return refuse(refusal);
      session.setActiveDataset(s.index);
      host.commitStep(`Renamed "${old}" to "${name}"`);
      return text(`Renamed "${old}" to ${named(host, s.index)}.`);
    }

    case 'remove_series': {
      const asked = Array.isArray(args.series) ? args.series : [args.series];
      const picked: number[] = [];
      for (const one of asked) {
        const r = resolveSeries(one, state.series);
        if ('error' in r) return refuse(`${r.error}\nNothing was removed.`);
        if (!picked.includes(r.index)) picked.push(r.index);
      }
      const names = picked.map((i) => `"${seriesNow(host, i)!.name}"`);
      const keep = session.getDatasets()[session.getActiveDatasetIndex()];
      // highest first, so the indices still to remove stay where they are
      for (const i of [...picked].sort((x, y) => y - x)) session.removeDataset(i);
      const ai = keep ? session.getDatasets().indexOf(keep) : -1;
      host.showSelection(ai >= 0 ? ai : session.getActiveDatasetIndex(), []);
      host.commitStep(`Removed ${names.join(', ')}`);
      return text(`Removed ${names.join(', ')}.\nThe series ids have changed. ${seriesList(host.getState().series)}`);
    }

    case 'list_points': {
      const s = which();
      if ('error' in s) return refuse(s.error);
      const pts = pointsOf(session, s.index);
      const from = (readPoint(args.from) ?? 0);
      const count = num(args.count) ?? LIST_POINTS_DEFAULT;
      const shown = pts.slice(from, from + count);
      const lines = shown.map((p, k) => `  ${pno(from + k)}: pixel (${fmt(p.x)}, ${fmt(p.y)}) → ${valuesText(p.data)}${p.role ? `, ${p.role}` : ''}`);
      const more = from + shown.length < pts.length ? `\n(${pts.length - from - shown.length} more; pass from: ${pno(from + shown.length)} to see them.)` : '';
      const ax = session.getAxes();
      const area = session.getDataArea();
      const fig = state.figure!;
      const res = ax && session.getConfig().axesKind === 'xy'
        ? pixelResolution(ax as never, area ? { x: area.x + area.width / 2, y: area.y + area.height / 2 } : { x: fig.width / 2, y: fig.height / 2 })
        : null;
      return text(`${describeSeries(seriesNow(host, s.index)!)}${res ? `\n${res}` : ''}\n${lines.join('\n') || '  (no points)'}${more}`);
    }

    case 'place_points': {
      const s = which();
      if ('error' in s) return refuse(s.error);
      if (!Array.isArray(args.points) || !args.points.length) return refuse('points has to be a list of {x, y} figure pixels, at least one.');
      const pts = args.points.map(readXY);
      const bad = pts.findIndex((p) => !p || !inFigure(host, p));
      if (bad >= 0) {
        const fig = state.figure;
        return refuse(`Point ${bad + 1} is not a figure pixel: each point needs x and y as numbers inside the figure, which is ${fig.width} × ${fig.height}. Nothing was placed.`);
      }
      session.setActiveDataset(s.index);
      const before = session.getDatasets()[s.index]!.getCount();
      for (const p of pts as { x: number; y: number }[]) host.placeLikeClick(p.x, p.y);
      const after = session.getDatasets()[s.index]!.getCount();
      if (after === before) {
        return refuse(`PlotTracer did not take these points. The screen says: "${state.tip ?? ''}". Call get_state.`);
      }
      // the new points, found by their pixels (a point placed into a line is
      // slotted where it belongs, so it is not always last)
      const all = pointsOf(session, s.index);
      const placedAt: number[] = [];
      for (const p of pts as { x: number; y: number }[]) {
        const k = all.findIndex((q, i) => !placedAt.includes(i) && q.x === p.x && q.y === p.y);
        if (k >= 0) placedAt.push(k);
      }
      host.commitStep(`Placed ${after - before} ${after - before === 1 ? 'point' : 'points'} in "${seriesNow(host, s.index)?.name ?? ''}"`);
      host.showSelection(s.index, placedAt);
      const took = after - before;
      const record = recordCount(session, s.index);
      if (record !== null) {
        // ⚑ A click on a tuple type is one corner or member of a record, not a
        // reading of its own: its own coordinates read like a value (a baseline
        // corner "→ 0.088"), so the record itself is what the agent is shown.
        const clicks = placedAt.map((k, i) => `  click ${i + 1}: pixel (${fmt(all[k]!.x)}, ${fmt(all[k]!.y)})`);
        const out = host.exportText('csv', 'active');
        const recorded = 'error' in out ? '' : `\nAs PlotTracer records them now:\n${out.content}`;
        return withCloseUp(
          host,
          `Placed ${took} ${took === 1 ? 'click' : 'clicks'} in ${named(host, s.index)}:\n${clicks.join('\n')}${recorded}`,
          placedAt.map((k) => all[k]!)
        );
      }
      const rows = placedAt.map((k) => `  ${pno(k)}: pixel (${fmt(all[k]!.x)}, ${fmt(all[k]!.y)}) → ${valuesText(all[k]!.data)}`);
      const shifted = placedAt.length < took ? `\n${took - placedAt.length} point(s) were moved onto the axis they belong to, as a click would be; list_points shows where.` : '';
      return withCloseUp(
        host,
        `Placed ${took} ${took === 1 ? 'point' : 'points'} in ${named(host, s.index)}, recorded as clicks:\n${rows.join('\n')}${shifted}`,
        placedAt.map((k) => all[k]!)
      );
    }

    case 'place_guide_points': {
      const s = which();
      if ('error' in s) return refuse(s.error);
      if (!Array.isArray(args.points) || !args.points.length) return refuse('points has to be a list of {x, y} figure pixels, at least one.');
      const pts = args.points.map(readXY);
      const bad = pts.findIndex((p) => !p || !inFigure(host, p));
      if (bad >= 0) {
        const fig = state.figure;
        return refuse(`Point ${bad + 1} is not a figure pixel: each point needs x and y as numbers inside the figure, which is ${fig.width} × ${fig.height}. Nothing was placed.`);
      }
      session.setActiveDataset(s.index);
      const isGuide = (p: { metadata?: unknown }) => (p.metadata as Record<string, unknown> | undefined)?.['role'] === 'anchor';
      const before = session.getDatasets()[s.index]!.getAllPixels().filter(isGuide).length;
      for (const p of pts as { x: number; y: number }[]) session.addAnchorPoint(p.x, p.y);
      const pixels = session.getDatasets()[s.index]!.getAllPixels();
      const took = pixels.filter(isGuide).length - before;
      if (took === 0) return refuse(`PlotTracer did not take these guide points. The screen says: "${state.tip ?? ''}". Call get_state.`);
      host.commitStep(`Laid ${took} guide ${took === 1 ? 'point' : 'points'} in "${seriesNow(host, s.index)?.name ?? ''}"`);
      const all = pointsOf(session, s.index);
      const guideAt = all.map((_, i) => i).filter((i) => isGuide(pixels[i]!));
      host.showSelection(s.index, guideAt);
      const between = pixels.length - pixels.filter(isGuide).length;
      const rows = (pts as { x: number; y: number }[]).map((p, i) => `  guide point ${i + 1}: pixel (${fmt(p.x)}, ${fmt(p.y)})`);
      return withCloseUp(
        host,
        `Laid ${took} guide ${took === 1 ? 'point' : 'points'} in ${named(host, s.index)}: PlotTracer drew the curve through them, so the ${between} points between them come from that curve, not from the ink.\n${rows.join('\n')}`,
        guideAt.map((k) => all[k]!)
      );
    }

    case 'move_point': {
      const s = which();
      if ('error' in s) return refuse(s.error);
      const k = readPoint(args.point);
      const to = readXY(args.to);
      const pts = pointsOf(session, s.index);
      if (k === undefined || k >= pts.length) return refuse(`${describeSeries(seriesNow(host, s.index)!)} has no point ${String(args.point)}; its points are numbered 1 to ${pts.length}.`);
      if (!to || !inFigure(host, to)) return refuse('to has to be a figure pixel {x, y} inside the figure.');
      session.setActiveDataset(s.index);
      const was = pts[k]!;
      session.updateDataPointPixel(k, to.x, to.y);
      const now = pointsOf(session, s.index)[k]!;
      if (now.x === was.x && now.y === was.y) {
        return refuse(was.role === 'interpolated'
          ? `Point ${pno(k)} is interpolated between guide points, so it cannot be moved; move a guide point instead.`
          : `Point ${pno(k)} did not move.`);
      }
      host.commitStep(`Moved point ${pno(k)} of "${seriesNow(host, s.index)?.name ?? ''}"`);
      host.showSelection(s.index, [k]);
      const snapped = now.x !== to.x || now.y !== to.y ? ` It was kept on the axis it belongs to, as a drag would be, at pixel (${fmt(now.x)}, ${fmt(now.y)}).` : '';
      return withCloseUp(host, `Moved point ${pno(k)} of ${named(host, s.index)} from (${fmt(was.x)}, ${fmt(was.y)}) to (${fmt(now.x)}, ${fmt(now.y)}) → ${valuesText(now.data)}.${snapped}`, [now]);
    }

    case 'select_points': {
      const s = which();
      if ('error' in s) return refuse(s.error);
      const pts = pointsOf(session, s.index);
      const picked = pickPoints(args, pts);
      if ('error' in picked) return refuse(picked.error);
      host.showSelection(s.index, picked.indices);
      return text(`Selected ${picked.indices.length} of the ${pts.length} points of ${named(host, s.index)} on screen: ${summariseIndices(picked.indices.map(pno))}.`);
    }

    case 'delete_points': {
      const s = which();
      if ('error' in s) return refuse(s.error);
      const pts = pointsOf(session, s.index);
      const picked = pickPoints(args, pts);
      if ('error' in picked) return refuse(picked.error);
      if (!picked.indices.length) return refuse(`No point of ${named(host, s.index)} is there, so nothing was deleted.`);
      const seriesBefore = state.series.length;
      const name0 = named(host, s.index);
      session.setActiveDataset(s.index);
      if (session.getLinePoints(s.index)) session.removeLinePoints(picked.indices.map((point) => ({ index: s.index, point })));
      else session.removeDataPoints(picked.indices);
      host.commitStep(`Deleted ${picked.indices.length} ${picked.indices.length === 1 ? 'point' : 'points'} from "${state.series.find((x) => x.index === s.index)?.name ?? ''}"`);
      return text(`Deleted ${picked.indices.length} ${picked.indices.length === 1 ? 'point' : 'points'} from ${name0.replace(/ \(now .*\)$/, '')}.${idsChanged(host, seriesBefore)}`);
    }

    case 'split_line': {
      const s = which();
      if ('error' in s) return refuse(s.error);
      const k = readPoint(args.point);
      const n = session.getLinePoints(s.index)?.length ?? 0;
      if (k === undefined || k >= n) return refuse(`${describeSeries(seriesNow(host, s.index)!)} has no point ${String(args.point)} to cut at.`);
      const seriesBefore = state.series.length;
      const refusal = session.cutLineAt(s.index, k);
      if (refusal) return refuse(refusal);
      session.setActiveDataset(s.index);
      host.commitStep(`Cut "${seriesNow(host, s.index)?.name ?? ''}" at point ${pno(k)}`);
      return text(`Cut ${named(host, s.index)} at point ${pno(k)}.${idsChanged(host, seriesBefore)}`);
    }

    case 'join_lines': {
      const s = which();
      if ('error' in s) return refuse(s.error);
      const o = which('other', 'other line');
      if ('error' in o) return refuse(o.error);
      const keepName = seriesNow(host, s.index)!.name;
      const otherName = seriesNow(host, o.index)!.name;
      const refusal = session.joinLines(s.index, o.index);
      if (refusal) return refuse(refusal);
      host.commitStep(`Joined "${otherName}" onto "${keepName}"`);
      return text(`Joined "${otherName}" onto "${keepName}"; the gap between them is marked bridged.\nThe series ids have changed. ${seriesList(host.getState().series)}`);
    }

    case 'move_to_line': {
      const s = which();
      if ('error' in s) return refuse(s.error);
      const t = which('to', 'line to move to');
      if ('error' in t) return refuse(t.error);
      const idx = readIndices(args.points);
      if (!idx || !idx.length) return refuse('points has to be a list of point numbers from list_points.');
      const moved = session.movePointsToLine(s.index, idx, t.index);
      if (!moved) return refuse('Nothing moved: both have to be lines (not guide-point curves or slotted series), different ones, and the points have to exist.');
      session.setActiveDataset(t.index);
      host.commitStep(`Moved ${moved} ${moved === 1 ? 'point' : 'points'} from "${seriesNow(host, s.index)?.name ?? ''}" to "${seriesNow(host, t.index)?.name ?? ''}"`);
      return text(`Moved ${moved} ${moved === 1 ? 'point' : 'points'} from ${named(host, s.index)} to ${named(host, t.index)}.`);
    }

    case 'set_level': {
      const s = which();
      if ('error' in s) return refuse(s.error);
      if (session.getConfig().id !== 'contour') return refuse(`A ${state.graphType} figure has no levels; set_level is for contour plots.`);
      const level = args.level === null ? null : num(args.level);
      if (level === undefined) return refuse('level has to be a number, or null to clear it.');
      const before = session.getContourLevel(s.index);
      const refusal = session.setContourLevel(s.index, level, 'typed');
      if (refusal) return refuse(refusal);
      const after = session.getContourLevel(s.index);
      if (before?.value === after?.value && before?.source === after?.source) return text(`${named(host, s.index)} already has that level.`);
      session.setActiveDataset(s.index);
      host.commitStep(level === null ? `Cleared the level of "${seriesNow(host, s.index)?.name ?? ''}"` : `Set the level of "${seriesNow(host, s.index)?.name ?? ''}" to ${fmt(level)}`);
      return text(level === null ? `Cleared the level of ${named(host, s.index)}.` : `Set the level of ${named(host, s.index)} to ${fmt(level)}, recorded as typed.`);
    }

    case 'use_label_read': {
      if (session.getConfig().id !== 'contour') return refuse(`A ${state.graphType} figure has no levels; use_label_read is for contour plots.`);
      const asked = Array.isArray(args.series) ? args.series : [args.series];
      const picked: number[] = [];
      for (const one of asked) {
        const r = resolveSeries(one, state.series);
        if ('error' in r) return refuse(`${r.error}\nNo level was taken.`);
        const lr = session.getLabelRead(r.index);
        if (!lr || lr.value === null) {
          return refuse(`${describeSeries(seriesNow(host, r.index)!)} has no label read on offer${lr?.refused ? ` (${lr.refused})` : ''}; set_level types a level instead. No level was taken.`);
        }
        if (!picked.includes(r.index)) picked.push(r.index);
      }
      const changed = picked.filter((i) => {
        const lv = session.getContourLevel(i);
        return !(lv && lv.source === 'label' && lv.value === session.getLabelRead(i)!.value);
      });
      if (!changed.length) return text('Those lines already have their label reads as levels.');
      for (const i of changed) session.setContourLevel(i, session.getLabelRead(i)!.value, 'label');
      session.setActiveDataset(changed[changed.length - 1]!);
      host.commitStep(`Took the label levels of ${changed.map((i) => `"${seriesNow(host, i)?.name ?? ''}"`).join(', ')}`);
      return text(`Took the label read as the level of ${changed.map((i) => `${sid(i)} "${seriesNow(host, i)!.name}" = ${fmt(session.getContourLevel(i)!.value)}`).join(', ')}, recorded as read from the label.`);
    }

    case 'find_lines': {
      let colour = typeof args.colour === 'string' ? args.colour : null;
      if (colour !== null && !/^#[0-9a-fA-F]{6}$/.test(colour)) return refuse('colour has to be #rrggbb.');
      const at = args.at !== undefined ? readXY(args.at) : null;
      if (args.at !== undefined && (!at || !inFigure(host, at))) return refuse('at has to be a figure pixel {x, y} inside the figure.');
      if (colour === null && at) colour = host.inkAt(at.x, at.y);
      if (colour === null) return refuse('Give the lines\' colour as #rrggbb, or at: a figure pixel on a line to take it from.');
      if (args.this_line_only === true && !at) return refuse('this_line_only needs at: a figure pixel on the line to find.');
      const r = await host.findLines(colour.toLowerCase(), args.this_line_only === true && at ? [at.x, at.y] : undefined);
      return r.error ? refuse(r.text) : text(`${r.text}\nColour ${colour.toLowerCase()}. ${seriesList(host.getState().series)}`);
    }

    case 'mask_area': {
      const r = readRegion(args.region);
      if (!r) return refuse('region needs x, y, width and height in figure pixels, with width and height above 0.');
      const refusal = host.maskArea(r);
      if (refusal) return refuse(refusal);
      return text(`Masked x ${fmt(r.x)} to ${fmt(r.x + r.width)}, y ${fmt(r.y)} to ${fmt(r.y + r.height)}: painted out, and Find lines will bridge a line across it.`);
    }

    // v2.8 C1 to C4, C8: the Curve Fit and Geometry cards, through the functions their buttons call
    case 'curve_fit':
    case 'clear_curve_fit':
    case 'geometry':
    case 'clear_geometry': {
      const axes = session.getAxes();
      if (!axes) return refuse(NOT_CALIBRATED);
      const cfg = session.getConfig();
      const curve = name.includes('curve');
      if (curve ? !cfg.supportsCurveFit : !cfg.supportsGeometry) {
        return refuse(`${curve ? 'Curve Fit' : 'Geometry'} is offered on XY graphs only, as its card is; this graph is ${cfg.label}.`);
      }
      const s = which();
      if ('error' in s) return refuse(s.error);
      session.setActiveDataset(s.index);
      const dataset = session.getDataset();
      if (name === 'clear_curve_fit' || name === 'clear_geometry') {
        if (curve) setCurveFitState(dataset, null);
        else setGeometryState(dataset, null);
        host.commitStep(`Cleared the ${curve ? 'curve fit' : 'geometry'} of "${dataset.name}"`);
        return text(`Cleared the ${curve ? 'curve fit on' : 'geometry of'} ${named(host, s.index)}.`);
      }
      if (name === 'geometry') {
        const closed = args.closed === true;
        const run = runGeometry(dataset, axes as unknown as AnyAxes, closed);
        if ('error' in run) return refuse(run.error);
        setGeometryState(dataset, { closed });
        host.commitStep(`Computed the geometry of "${dataset.name}"`);
        return text(`Geometry of ${named(host, s.index)}:\n${geometrySummary(run.geometry)}`);
      }
      const model = args.model;
      if (typeof model !== 'string' || !(CURVE_MODELS as readonly string[]).includes(model)) {
        return refuse(`model has to be one of ${CURVE_MODELS.join(', ')}.`);
      }
      const degree = args.degree === undefined ? 1 : args.degree;
      if (typeof degree !== 'number' || !Number.isInteger(degree) || degree < 1 || degree > CURVE_FIT_MAX_DEGREE) {
        return refuse(`degree has to be a whole number from 1 to ${CURVE_FIT_MAX_DEGREE}.`);
      }
      const xMin = num(args.x_min), xMax = num(args.x_max);
      const restrict = xMin !== undefined || xMax !== undefined;
      const result = runCurveFit(dataset, axes as unknown as AnyAxes, {
        model: model as CurveFitModelId,
        degree,
        restrict,
        ...(xMin !== undefined ? { xMin } : {}),
        ...(xMax !== undefined ? { xMax } : {}),
      });
      if ('error' in result) return refuse(result.error);
      setCurveFitState(dataset, result.curveFit);
      host.commitStep(`Fitted a curve to "${dataset.name}"`);
      return text(`Curve fit on ${named(host, s.index)}:\n${curveFitReport(result.curveFit)}`);
    }

    // v2.8 C5 to C7: the Measure tool, through its own click logic (the host's)
    case 'measure': {
      const kind = args.kind;
      if (typeof kind !== 'string' || !(MEASURE_KINDS as readonly string[]).includes(kind)) {
        return refuse(`kind has to be one of ${MEASURE_KINDS.join(', ')}.`);
      }
      const pts = Array.isArray(args.points) ? args.points.map(readXY) : [];
      const bad = pts.findIndex((p) => !p || !inFigure(host, p));
      if (bad >= 0) {
        const fig = state.figure!;
        return refuse(`Point ${bad + 1} is not a figure pixel: each point needs x and y as numbers inside the figure, which is ${fig.width} × ${fig.height}. Nothing was measured.`);
      }
      const want = MEASURE_PIXELS[kind as MeasureKind];
      if (kind === 'area' ? pts.length < 3 : pts.length !== want.count) return refuse(want.refusal);
      const r = host.measure(kind as MeasureKind, pts as { x: number; y: number }[]);
      return r.error ? refuse(r.text) : text(r.text);
    }

    case 'set_scale': {
      const from = readXY(args.from), to = readXY(args.to);
      if (!from || !to || !inFigure(host, from) || !inFigure(host, to)) return refuse('from and to need x and y as numbers inside the figure.');
      const distance = num(args.distance);
      const unit = typeof args.unit === 'string' ? args.unit : '';
      const r = host.setScale(from, to, distance ?? NaN, unit);
      return r.error ? refuse(r.text) : text(r.text);
    }

    case 'export': {
      const format = args.format;
      if (typeof format !== 'string' || !(AGENT_EXPORT_FORMATS as readonly string[]).includes(format)) {
        return refuse(`format has to be one of ${AGENT_EXPORT_FORMATS.join(', ')}.`);
      }
      let scope: 'active' | 'all' = 'all';
      let which1 = `every series (${state.series.map((x) => `"${x.name}"`).join(', ')})`;
      if (args.series !== undefined) {
        const r = resolveSeries(args.series, state.series);
        if ('error' in r) return refuse(r.error);
        session.setActiveDataset(r.index);
        host.showSelection(r.index, []);
        scope = 'active';
        which1 = `series ${sid(r.index)} "${seriesNow(host, r.index)!.name}" alone`;
      }
      const out = host.exportText(format as AgentExportFormat, scope);
      if ('error' in out) return refuse(out.error);
      const st = host.settings();
      const shaped = `The record of ${which1}. Shaped by the user's choices in PlotTracer (the Export menu and Settings): ${st.fullPrecision ? 'full precision' : 'rounded to the figure\'s own resolution'}${format === 'json' ? '' : st.decimalComma ? ', decimal comma' : ', decimal point'}.`;
      let saved = '';
      if (args.save_as !== undefined) {
        if (typeof args.save_as !== 'string' || !args.save_as.trim()) return refuse('save_as has to be a file name.');
        const r = await host.saveFile(args.save_as, out.content);
        if ('error' in r) return { content: [{ type: 'text', text: `${r.error} The data is below.\n${shaped}` }, { type: 'text', text: out.content }], isError: true };
        saved = ` Saved to ${r.path}.`;
      }
      return { content: [{ type: 'text', text: `${shaped}${saved}` }, { type: 'text', text: out.content }] };
    }
  }
  return null;
}

function pickPoints(args: Record<string, unknown>, pts: readonly PointView[]): { indices: number[] } | { error: string } {
  if (args.points !== undefined && args.region !== undefined) return { error: 'Give points or region, not both.' };
  if (args.points !== undefined) {
    const idx = readIndices(args.points);
    if (!idx) return { error: 'points has to be a list of point numbers from list_points.' };
    const missing = idx.filter((i) => i >= pts.length);
    if (missing.length) return { error: `There is no point ${missing.map(pno).join(', ')}; this series' points are numbered 1 to ${pts.length}.` };
    return { indices: idx.sort((a, b) => a - b) };
  }
  if (args.region !== undefined) {
    const r = readRegion(args.region);
    if (!r) return { error: 'region needs x, y, width and height in figure pixels, with width and height above 0.' };
    const indices: number[] = [];
    pts.forEach((p, k) => {
      if (p.x >= r.x && p.x <= r.x + r.width && p.y >= r.y && p.y <= r.y + r.height) indices.push(k);
    });
    return { indices };
  }
  return { error: 'Give points (numbers from list_points) or region (a rectangle in figure pixels).' };
}

function summariseIndices(idx: readonly number[]): string {
  if (!idx.length) return 'none';
  const runs: string[] = [];
  let a = idx[0]!, b = a;
  for (const i of idx.slice(1)) {
    if (i === b + 1) b = i;
    else { runs.push(a === b ? `${a}` : `${a}-${b}`); a = b = i; }
  }
  runs.push(a === b ? `${a}` : `${a}-${b}`);
  return runs.join(', ');
}

// ── M11: the agent's own undo ────────────────────────────────────────────────

/**
 * The agent's steps, by the history snapshot each one committed. Its undo may
 * take back its latest step only while that snapshot is still the history's
 * present: anything the user did since moved the present on, and then the
 * agent is told so rather than undoing the user's work.
 */
export class AgentStepLog<T> {
  private steps: { snapshot: T; label: string }[] = [];

  record(snapshot: T, label: string): void {
    this.steps.push({ snapshot, label });
  }

  /** What the agent's undo may do, given the history's present. */
  check(present: T): { label: string } | 'user-changed' | 'none' {
    const top = this.steps[this.steps.length - 1];
    if (!top) return 'none';
    return top.snapshot === present ? { label: top.label } : 'user-changed';
  }

  /** The latest step was undone. */
  pop(): void {
    this.steps.pop();
  }

  clear(): void {
    this.steps = [];
  }

  size(): number {
    return this.steps.length;
  }
}
