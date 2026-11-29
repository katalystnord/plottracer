import { describe, expect, it } from 'vitest';
import { AGENT_TOOLS } from '../agent/agentDoing.js';
import { isStep } from '../agent/agentRounds.js';
import { describeState, type AgentStateInput } from '../agent/agentTools.js';
import { MAX_MARKS, marksStateLine, pointOutResult, readMarks, stripMarksText } from '../agent/agentMarks.js';

// The agent points at things on the figure (docs/v2.8-mcp-cases.md, "The agent
// points at things: marks on the figure", P1 to P11).

const FIGURE = { width: 800, height: 600 };

describe('agent marks', () => {
  it('P1: the agent\'s spots and rectangles are numbered from 1 in the order given', () => {
    const r = readMarks({ marks: [
      { at: { x: 10, y: 20 }, say: 'this tick' },
      { region: { x: 100, y: 100, width: 50, height: 40 }, say: 'this legend' },
    ] }, FIGURE);
    expect(r).toEqual({ marks: [
      { n: 1, at: { x: 10, y: 20 }, say: 'this tick' },
      { n: 2, region: { x: 100, y: 100, width: 50, height: 40 }, say: 'this legend' },
    ] });
  });

  it('P7: a spot outside the figure is refused, naming the mark and the figure\'s bounds', () => {
    const r = readMarks({ marks: [
      { at: { x: 10, y: 20 }, say: 'a' },
      { at: { x: 10, y: 20 }, say: 'b' },
      { at: { x: 10, y: 20 }, say: 'c' },
      { at: { x: 900, y: 20 }, say: 'd' },
    ] }, FIGURE);
    expect(r).toEqual({ error: 'Mark 4 is outside the figure (x 0 to 800, y 0 to 600); nothing is shown.' });
  });

  it('P7: a rectangle reaching past the figure is refused too', () => {
    const r = readMarks({ marks: [{ region: { x: 780, y: 10, width: 50, height: 10 }, say: 'a' }] }, FIGURE);
    expect(r).toEqual({ error: 'Mark 1 is outside the figure (x 0 to 800, y 0 to 600); nothing is shown.' });
  });

  it('P9: more than 9 marks is refused whole, naming the limit', () => {
    const marks = Array.from({ length: 12 }, (_, i) => ({ at: { x: i, y: i }, say: `m${i}` }));
    expect(MAX_MARKS).toBe(9);
    expect(readMarks({ marks }, FIGURE)).toEqual({ error: '12 marks is more than the 9 the person can tell apart; nothing is shown.' });
  });

  it('P10: a mark needs a spot or a rectangle, not both, and a sentence; the refusal says so', () => {
    expect(readMarks({ marks: [{ at: { x: 1, y: 1 }, region: { x: 1, y: 1, width: 2, height: 2 }, say: 'a' }] }, FIGURE))
      .toEqual({ error: 'Mark 1 needs either at (a spot) or region (a rectangle), not both, and say (its sentence); nothing is shown.' });
    expect(readMarks({ marks: [{ at: { x: 1, y: 1 } }] }, FIGURE))
      .toEqual({ error: 'Mark 1 needs either at (a spot) or region (a rectangle), not both, and say (its sentence); nothing is shown.' });
    expect(readMarks({ marks: [] }, FIGURE)).toEqual({ error: 'marks needs 1 to 9 marks, each with at (a spot) or region (a rectangle) and say; nothing is shown.' });
  });

  it('P10: point_out\'s description and schema say the limits before the agent tries', () => {
    const tool = AGENT_TOOLS.find((t) => t.name === 'point_out');
    expect(tool).toBeDefined();
    const marks = tool!.inputSchema.properties.marks as { maxItems: number; minItems: number };
    expect(marks.maxItems).toBe(9);
    expect(marks.minItems).toBe(1);
    expect(tool!.description).toMatch(/at most 9/);
    expect(tool!.description).toMatch(/inside the figure/);
    expect(tool!.description).toMatch(/get_state/);
  });

  it('P5: the result lists each mark by number with where it is and its sentence', () => {
    const text = pointOutResult([
      { n: 1, at: { x: 10.4, y: 20 }, say: 'this tick' },
      { n: 2, region: { x: 100, y: 100, width: 50, height: 40 }, say: 'this legend' },
    ]);
    expect(text).toBe(
      'The person sees 2 marks on the figure, numbered in magenta, and your sentences in the agent strip:\n' +
      '  1. at pixel (10, 20): "this tick"\n' +
      '  2. x 100 to 150, y 100 to 140: "this legend"\n' +
      'They stay up until the person presses a key, clicks, or switches window; a pan or a zoom leaves them up. A new point_out replaces them. get_state says whether they are still up.'
    );
  });

  it('P5: the strip says how many things the agent points at, and each sentence by number', () => {
    expect(stripMarksText([{ n: 1, at: { x: 1, y: 2 }, say: 'this tick' }, { n: 2, at: { x: 3, y: 4 }, say: 'that one' }, { n: 3, at: { x: 3, y: 4 }, say: 'and this' }]))
      .toEqual({ head: 'The agent is pointing at 3 things on the figure.', items: '1. this tick · 2. that one · 3. and this', hint: 'A key press or a click takes them down; a pan or a zoom leaves them up.' });
    expect(stripMarksText([{ n: 1, at: { x: 1, y: 2 }, say: 'this tick' }]).head).toBe('The agent is pointing at 1 thing on the figure.');
  });

  it('P11: get_state says whether the agent\'s marks are up or taken down by the person', () => {
    expect(marksStateLine(null)).toBeNull();
    expect(marksStateLine({ count: 3, up: true })).toBe('Your marks on the figure: 3, up.');
    expect(marksStateLine({ count: 3, up: false })).toBe('Your marks on the figure: taken down by the person.');
    const st: AgentStateInput = { figure: { fileName: 'f.png', ...FIGURE }, graphType: 'XY', calibrated: true, step: null, tip: null, series: [], places: [], marks: { count: 2, up: false } };
    expect(describeState(st)).toContain('Your marks on the figure: taken down by the person.');
  });

  it('P8: pointing is looking, not a step', () => {
    expect(isStep('point_out')).toBe(false);
  });

  // David 2026-11-29: qwen36's first marks sat on no data point; a mark can name one, and lands on its pixel
  it('a mark can name a data point (series and number), and it is put on that point\'s own pixel', () => {
    const resolve = (series: unknown, point: unknown) =>
      series === 1 && point === 12 ? { at: { x: 232, y: 106 }, of: 'point 12 of series [1] "Blend A"' } : { error: 'There is no point 99 in series [1] "Blend A", which has 242.' };
    const r = readMarks({ marks: [{ point: { series: 1, point: 12 }, say: 'this one' }] }, FIGURE, resolve);
    expect(r).toEqual({ marks: [{ n: 1, at: { x: 232, y: 106 }, of: 'point 12 of series [1] "Blend A"', say: 'this one' }] });
    expect(pointOutResult((r as { marks: never[] }).marks)).toContain('  1. point 12 of series [1] "Blend A", at pixel (232, 106): "this one"');
    expect(readMarks({ marks: [{ point: { series: 1, point: 99 }, say: 'x' }] }, FIGURE, resolve)).toEqual({ error: 'Mark 1: There is no point 99 in series [1] "Blend A", which has 242. Nothing is shown.' });
  });

  it('point_out asks the agent to point at what it has checked', () => {
    const d = AGENT_TOOLS.find((t) => t.name === 'point_out')!.description;
    expect(d).toMatch(/what you have checked/);
    expect(d).toMatch(/list_points/);
  });
});
