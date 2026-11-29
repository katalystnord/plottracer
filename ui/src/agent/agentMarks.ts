import { box, type AgentTool } from './agentTools.js';

export { marksStateLine } from './agentTools.js';

/**
 * The agent points at things on the figure (docs/v2.8-mcp-cases.md, "The agent
 * points at things", P1 to P11): numbered magenta marks the person and the
 * agent can both refer to. Pointing is looking, not a step: no undo, nothing
 * recorded.
 *
 * The agent is told the limits before it tries (the description and schema)
 * and why when it is refused (P10), and a refused call shows nothing, so the
 * agent never believes the person sees a mark they do not.
 */

/** One digit per number, and few enough to tell apart (P9, David 2026-11-28). */
export const MAX_MARKS = 9;

type XY = { x: number; y: number };
type Rect = { x: number; y: number; width: number; height: number };

/** `of` names the data point a mark was put on, when the agent named one. */
export type AgentMark = { n: number; say: string } & ({ at: XY; region?: undefined; of?: string } | { region: Rect; at?: undefined; of?: undefined });

/** Finds a data point's pixel for a mark that names one (series and number, as list_points counts). */
export type PointResolver = (series: unknown, point: unknown) => { at: XY; of: string } | { error: string };

const XY_SCHEMA = {
  type: 'object',
  description: 'A spot, in figure pixels.',
  properties: { x: { type: 'number' }, y: { type: 'number' } },
  required: ['x', 'y'],
  additionalProperties: false,
};
const RECT_SCHEMA = {
  type: 'object',
  description: 'A rectangle, in figure pixels.',
  properties: { x: { type: 'number' }, y: { type: 'number' }, width: { type: 'number' }, height: { type: 'number' } },
  required: ['x', 'y', 'width', 'height'],
  additionalProperties: false,
};

export const POINT_OUT_TOOL: AgentTool = {
  name: 'point_out',
  description:
    `Point the person at things on the figure, so you both can name them. Point at what you have checked: a data point (point: its series and number, as list_points gives them; the mark goes on that point's own pixel), a place to check from get_state, or a pixel you read in a close-up; a mark on an impression misleads the person. Each mark gets a number from 1 in the order given and shows on the figure as a magenta badge (a rectangle as magenta corners with its badge at the top-left), and your sentence for it shows by its number in the agent strip. You may show at most ${MAX_MARKS} marks, each a data point (point), a spot (at) or a rectangle (region) in figure pixels inside the figure, whose size get_state gives. A call outside these limits is refused whole and shows nothing. A new call replaces the marks up. The person takes them down with a key press, a click or switching window; get_state says whether they are still up. Looking, not a step: nothing is recorded or undone.`,
  inputSchema: {
    type: 'object',
    properties: {
      marks: {
        type: 'array',
        minItems: 1,
        maxItems: MAX_MARKS,
        items: {
          type: 'object',
          properties: {
            point: {
              type: 'object',
              description: 'A data point: its series (number or name) and its number, as list_points counts them.',
              properties: { series: { oneOf: [{ type: 'integer', minimum: 1 }, { type: 'string' }] }, point: { type: 'integer', minimum: 1 } },
              required: ['series', 'point'],
              additionalProperties: false,
            },
            at: XY_SCHEMA,
            region: RECT_SCHEMA,
            say: { type: 'string', description: 'What this mark is about, in a short sentence for the person.' },
          },
          required: ['say'],
          additionalProperties: false,
        },
      },
    },
    required: ['marks'],
    additionalProperties: false,
  },
};

const num = (v: unknown): number | undefined => (typeof v === 'number' && Number.isFinite(v) ? v : undefined);

function readXY(v: unknown): XY | null {
  if (!v || typeof v !== 'object') return null;
  const o = v as Record<string, unknown>;
  const x = num(o.x), y = num(o.y);
  return x === undefined || y === undefined ? null : { x, y };
}

function readRect(v: unknown): Rect | null {
  if (!v || typeof v !== 'object') return null;
  const o = v as Record<string, unknown>;
  const [x, y, width, height] = [num(o.x), num(o.y), num(o.width), num(o.height)];
  if (x === undefined || y === undefined || width === undefined || height === undefined || width <= 0 || height <= 0) return null;
  return { x, y, width, height };
}

/** The marks asked for, numbered, or why none is shown. */
export function readMarks(args: unknown, figure: { width: number; height: number }, resolvePoint?: PointResolver): { marks: AgentMark[] } | { error: string } {
  const list = args && typeof args === 'object' ? (args as Record<string, unknown>).marks : undefined;
  if (!Array.isArray(list) || list.length === 0) {
    return { error: `marks needs 1 to ${MAX_MARKS} marks, each with at (a spot) or region (a rectangle) and say; nothing is shown.` };
  }
  if (list.length > MAX_MARKS) {
    return { error: `${list.length} marks is more than the ${MAX_MARKS} the person can tell apart; nothing is shown.` };
  }
  const { width: W, height: H } = figure;
  const inside = (x: number, y: number) => x >= 0 && y >= 0 && x <= W && y <= H;
  const marks: AgentMark[] = [];
  for (const [i, raw] of list.entries()) {
    const n = i + 1;
    const o = (raw && typeof raw === 'object' ? raw : {}) as Record<string, unknown>;
    const say = typeof o.say === 'string' ? o.say.trim() : '';
    if (o.point !== undefined) {
      const p = (o.point && typeof o.point === 'object' ? o.point : {}) as Record<string, unknown>;
      if (!say || o.at !== undefined || o.region !== undefined || !resolvePoint) {
        return { error: `Mark ${n} needs one of point, at or region, and say (its sentence); nothing is shown.` };
      }
      const found = resolvePoint(p.series, p.point);
      if ('error' in found) return { error: `Mark ${n}: ${found.error} Nothing is shown.` };
      marks.push({ n, at: found.at, of: found.of, say });
      continue;
    }
    const at = o.at === undefined ? null : readXY(o.at);
    const region = o.region === undefined ? null : readRect(o.region);
    if (!say || (at === null) === (region === null) || (o.at !== undefined && o.region !== undefined)) {
      return { error: `Mark ${n} needs either at (a spot) or region (a rectangle), not both, and say (its sentence); nothing is shown.` };
    }
    const fits = at ? inside(at.x, at.y) : inside(region!.x, region!.y) && inside(region!.x + region!.width, region!.y + region!.height);
    if (!fits) return { error: `Mark ${n} is outside the figure (x 0 to ${W}, y 0 to ${H}); nothing is shown.` };
    marks.push(at ? { n, at, say } : { n, region: region!, say });
  }
  return { marks };
}

const where = (m: AgentMark) =>
  m.at ? `${m.of ? `${m.of}, ` : ''}at pixel (${Math.round(m.at.x)}, ${Math.round(m.at.y)})` : box(m.region);

/** What the agent is told after its marks went up (P5). */
export function pointOutResult(marks: readonly AgentMark[]): string {
  const lines = [
    `The person sees ${marks.length} ${marks.length === 1 ? 'mark' : 'marks'} on the figure, numbered in magenta, and your sentences in the agent strip:`,
    ...marks.map((m) => `  ${m.n}. ${where(m)}: "${m.say}"`),
    'They stay up until the person presses a key, clicks, or switches window; a pan or a zoom leaves them up. A new point_out replaces them. get_state says whether they are still up.',
  ];
  return lines.join('\n');
}

/** The agent strip's line while marks are up (P5): the sentences live here, the figure carries only numbers. */
export function stripMarksText(marks: readonly AgentMark[]): { head: string; items: string; hint: string } {
  return {
    head: `The agent is pointing at ${marks.length} ${marks.length === 1 ? 'thing' : 'things'} on the figure.`,
    items: marks.map((m) => `${m.n}. ${m.say}`).join(' · '),
    // gate 4: the way to take them down is on screen, not tribal knowledge
    hint: 'A key press or a click takes them down; a pan or a zoom leaves them up.',
  };
}
