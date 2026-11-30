import { describe, expect, it } from 'vitest';
import { CalibrationSession, type CalibratedAxes } from '../../../engine/calibrationSession.js';
import { BAR_AXES_CONFIG, CATEGORICAL_LINE_CONFIG, CONTOUR_AXES_CONFIG, HEATMAP_AXES_CONFIG, XY_AXES_CONFIG } from '../../../engine/axesTypeConfigs.js';
import { walkCategoryAxis } from '../../../engine/__tests__/helpers/categoryWalk.js';
import { History } from '../../../engine/history.js';
import type { LinePoint } from '../../../engine/lineEdits.js';
import { NOT_CALIBRATED, describeSeries, describeState, pixelResolution, type AgentStateInput } from '../agent/agentTools.js';
import { CURVE_FIT_NO_R2, CURVE_FIT_NOT_CONVERGED, curveFitReport, getCurveFitState } from '../../../engine/curveFitPanel.js';
import { getGeometryState } from '../../../engine/geometryPanel.js';
import { isStep } from '../agent/agentRounds.js';
import { LOOKING } from '../agent/useAgentBridge.js';
import {
  AGENT_TOOLS,
  AgentStepLog,
  NEEDS_CALIBRATION,
  USER_CHANGED,
  recordCount,
  doAgentTool,
  resolveSeries,
  seriesList,
  AGENT_MAY_NOT_CALIBRATE,
  detectAxesNothing,
  DOING_TOOLS,
  FIND_LINES_BUSY,
  type AgentDoingHost,
  type CardAction,
  type ToolResult,
} from '../agent/agentDoing.js';

// What an agent may DO (v2.7 phase 2, docs/v2.8-mcp-cases.md M6-M13), driven
// through the tool dispatcher over a REAL session, so a place or a cut is the
// model's own, not a stand-in's.

type Session = CalibrationSession<CalibratedAxes>;

function calibrate(config: unknown): Session {
  const s = new CalibrationSession<CalibratedAxes>(config as never);
  for (const [px, py, v] of [[100, 250, '0'], [400, 250, '10'], [100, 250, '0'], [100, 100, '10']] as const) {
    s.handleCalibrationClick(px, py);
    s.confirmCalibrationValues([v]);
  }
  expect(s.runCalibration()).toBe(true);
  return s;
}

const line = (pts: [number, number][]): LinePoint[] => pts.map(([x, y]) => ({ x, y, role: null }));

/** A host over a real session, its undo history kept the way Workspace keeps it. */
function host(session: Session, opts: { calibrated?: boolean; challenge?: boolean; captured?: boolean; mayCalibrate?: boolean } = {}) {
  const history = new History<string>(JSON.stringify(session.captureState()));
  const log = new AgentStepLog<string>();
  const seen = { commits: 0, waiting: 0, selection: null as null | { series: number; points: readonly number[] }, rendered: 0, scope: '', cards: [] as CardAction[], measured: [] as { kind: string; points: readonly { x: number; y: number }[] }[], scaled: [] as unknown[], curveFitChanged: 0 as number | undefined };
  const userEdit = () => {
    history.commit(JSON.stringify(session.captureState()) + '#user');
  };
  const h: AgentDoingHost = {
    getState: (): AgentStateInput => ({
      figure: { fileName: 'fig.png', width: 500, height: 300 },
      graphType: session.getConfig().label,
      calibrated: opts.calibrated ?? session.getAxes() !== null,
      step: null,
      tip: 'Click a point.',
      series: session.getDatasetInfos().map((d) => ({
        index: d.index, name: d.name, colour: d.color, pointCount: d.pointCount, level: session.getContourLevel(d.index), selected: d.active,
        labelRead: session.getLabelRead(d.index),
      })),
      places: [],
      captured: opts.captured ?? true,
      challenge: opts.challenge ?? false,
      graphTypes: [{ id: 'xy', label: 'XY', suggested: true }, { id: 'bar', label: 'Bar', suggested: false }],
    }),
    renderRegion: () => { seen.rendered++; return 'data:image/png;base64,AAAA'; },
    session: () => session,
    placeLikeClick: (x, y) => { session.addDataPoint(x, y); },
    curveFitChanged: () => { seen.curveFitChanged = (seen.curveFitChanged ?? 0) + 1; },
    commitStep: (label) => {
      const snap = JSON.stringify(session.captureState()) + `#${seen.commits}`;
      history.commit(snap);
      log.record(snap, label);
      seen.commits++;
    },
    undoAgentStep: () => {
      const c = log.check(history.getPresent());
      if (c === 'none' || c === 'user-changed') return c;
      const snap = history.undo();
      if (snap) session.restoreState(JSON.parse(snap.replace(/#.*$/, '')));
      log.pop();
      return { undone: c.label };
    },
    showSelection: (series, points) => { seen.selection = { series, points }; },
    waitingForCalibration: () => { seen.waiting++; },
    afterRender: async () => undefined,
    findLines: async (colour, at) => ({ text: at ? `found the line of ${colour} at ${at.join(',')}` : `found lines of ${colour}` }),
    inkAt: () => '#112233',
    maskArea: () => null,
    exportText: (format, scope) => { seen.scope = scope; return { content: format === 'json' ? '{}' : 'x,y\n1,2' }; },
    saveFile: async () => ({ error: 'Saving is off in Settings.' }),
    settings: () => ({ decimalComma: false, fullPrecision: false, agentMayCalibrate: opts.mayCalibrate ?? false }),
    card: async (action) => { seen.cards.push(action); return { text: `the card did ${action.kind}` }; },
    measure: (kind, points) => { seen.measured.push({ kind, points }); return { text: `${kind} measured` }; },
    setScale: (from, to, distance, unit) => { seen.scaled.push({ from, to, distance, unit }); return { text: 'scale set' }; },
  };
  return { h, seen, history, userEdit };
}

const textOf = (r: ToolResult | null) => (r?.content ?? []).filter((c) => c.type === 'text').map((c) => (c as { text: string }).text).join('\n');

describe('M9a: the right series, always named', () => {
  const two = () => {
    const s = calibrate(XY_AXES_CONFIG);
    s.addFoundLines([line([[120, 200], [160, 200], [200, 200]]), line([[120, 150], [160, 150], [200, 150]])]);
    return s;
  };

  it('M9a: a point tool without a series is refused, and the refusal lists every series by id, name, colour and count', async () => {
    const { h } = host(two());
    const r = await doAgentTool('place_points', { points: [{ x: 300, y: 200 }] }, h);
    expect(r?.isError).toBe(true);
    expect(textOf(r)).toMatch(/Name the series/);
    expect(textOf(r)).toMatch(/\[1\] "Series 1" - 3 points, no level, colour #[0-9a-f]{6}/);
    expect(textOf(r)).toMatch(/\[2\] "Series 2" - 3 points/);
  });

  it('M9a: an unknown series id is refused, with the list', async () => {
    const { h } = host(two());
    const r = await doAgentTool('place_points', { series: 7, points: [{ x: 300, y: 200 }] }, h);
    expect(r?.isError).toBe(true);
    expect(textOf(r)).toMatch(/There is no series 7/);
    expect(textOf(r)).toMatch(/\[2\] "Series 2"/);
  });

  it('M9a: a name two series share is refused as ambiguous', () => {
    const series = [
      { index: 0, name: 'Data', colour: [0, 0, 0] as [number, number, number], pointCount: 1, level: null, selected: true },
      { index: 1, name: 'Data', colour: [9, 9, 9] as [number, number, number], pointCount: 2, level: null, selected: false },
    ];
    expect(resolveSeries('Data', series)).toMatchObject({ error: expect.stringMatching(/2 series are called "Data"/) });
  });

  it('M9a: a series may be named by its exact name when only one has it', () => {
    const { h } = host(two());
    expect(resolveSeries('Series 2', h.getState().series)).toEqual({ index: 1 });
    expect(resolveSeries(2, h.getState().series)).toEqual({ index: 1 });
  });

  it('M9a: every result names the series it acted on, and that series becomes the selected one on screen', async () => {
    const s = two();
    const { h, seen } = host(s);
    const r = await doAgentTool('place_points', { series: 2, points: [{ x: 300, y: 150 }] }, h);
    expect(r?.isError).toBeFalsy();
    expect(textOf(r)).toMatch(/series \[2\] "Series 2" \(now 4 points\)/);
    expect(s.getActiveDatasetIndex()).toBe(1);
    expect(seen.selection?.series).toBe(1);
  });

  it('M9a: after a step that adds or removes series, the result lists the new ids', async () => {
    const { h } = host(two());
    const r = await doAgentTool('split_line', { series: 1, point: 2 }, h);
    expect(r?.isError).toBeFalsy();
    expect(textOf(r)).toMatch(/The series ids have changed/);
    expect(textOf(r)).toMatch(/\[3\]/);
  });

  it('M9a: series and points are counted from 1, as the screen counts them', async () => {
    const s = two();
    const { h } = host(s);
    const t = textOf(await doAgentTool('list_points', { series: 1 }, h));
    expect(t).toMatch(/^\[1\] "Series 1"/);
    expect(t).toMatch(/\n {2}1: pixel \(120, 200\)/);
    expect(textOf(await doAgentTool('list_points', { series: 0 }, h))).toMatch(/There is no series 0/);
  });

  it('M9a: add_series makes a named, empty series and selects it; rename_series renames one', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    const { h, seen } = host(s);
    const r = await doAgentTool('add_series', { name: 'Blend B' }, h);
    expect(textOf(r)).toMatch(/Added series \[2\] "Blend B" \(now 0 points\)/);
    expect(s.getActiveDatasetIndex()).toBe(1);
    expect(textOf(await doAgentTool('rename_series', { series: 1, name: 'Blend A' }, h))).toMatch(/Renamed "Series 1" to series \[1\] "Blend A"/);
    const taken = await doAgentTool('add_series', { name: 'Blend A' }, h);
    expect(taken?.isError).toBe(true);
    expect(s.getDatasetInfos()).toHaveLength(2);
    expect(seen.commits).toBe(2);
  });

  it('M9: remove_series takes away several series in one step and lists the new ids', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    s.addFoundLines([line([[120, 200], [160, 200]]), line([[120, 150], [160, 150]]), line([[120, 100], [160, 100]])]);
    const { h, seen } = host(s);
    const r = await doAgentTool('remove_series', { series: [2, 'Series 3'] }, h);
    expect(textOf(r)).toMatch(/Removed "Series 2", "Series 3"/);
    expect(textOf(r)).toMatch(/\[1\] "Series 1"/);
    expect(s.getDatasetInfos().map((d) => d.name)).toEqual(['Series 1']);
    expect(seen.commits).toBe(1);
    const bad = await doAgentTool('remove_series', { series: [1, 9] }, h);
    expect(textOf(bad)).toMatch(/Nothing was removed/);
    expect(s.getDatasetInfos()).toHaveLength(1);
  });

  it('M9a: every tool that reads or changes points requires its series', () => {
    for (const name of ['rename_series', 'remove_series', 'list_points', 'place_points', 'move_point', 'select_points', 'delete_points', 'split_line', 'join_lines', 'move_to_line', 'set_level']) {
      const tool = AGENT_TOOLS.find((t) => t.name === name);
      expect(tool, name).toBeDefined();
      expect(tool!.inputSchema.required, name).toContain('series');
    }
  });
});

describe('M7: the person calibrates', () => {
  it('M7: on an uncalibrated figure every tool that adds or changes data is refused with the calibrate message, and the screen is told an agent waits', async () => {
    const s = new CalibrationSession<CalibratedAxes>(XY_AXES_CONFIG as never);
    const { h, seen } = host(s, { calibrated: false });
    for (const name of NEEDS_CALIBRATION) {
      const r = await doAgentTool(name, { series: 1, points: [{ x: 1, y: 1 }], format: 'csv', region: { x: 0, y: 0, width: 5, height: 5 } }, h);
      expect(r?.isError, name).toBe(true);
      expect(textOf(r), name).toBe(NOT_CALIBRATED);
    }
    expect(seen.waiting).toBe(NEEDS_CALIBRATION.size);
  });

  // ⚑ David, 2026-11-09, reopening Q4 and Q5 now that 2.7 detects: an agent may run Automatic axis detection and pick
  // the graph type; the user approves by pressing Calibrate, or, with Agents may calibrate without me, the agent presses
  // it (A21). What stays: no tool places a calibration point by hand, so a calibration rests on PlotTracer's own
  // detection, never on an agent's guess (A18, A23).
  it('M7 / A17, A18, A21: no tool places a calibration point by hand; set_graph_type, detect_axes and calibrate are the only ways in', () => {
    const names = AGENT_TOOLS.map((t) => t.name);
    expect(names.filter((n) => /calibrat|graph_type|axes/i.test(n)).sort()).toEqual(['calibrate', 'detect_axes', 'set_graph_type']);
  });
});

describe('M9: the agent places, selects and moves points', () => {
  it('M9: place_points records each point as a click would - in the series, at the pixel, with its values', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    const { h } = host(s);
    const r = await doAgentTool('place_points', { series: 1, points: [{ x: 250, y: 175 }, { x: 400, y: 100 }] }, h);
    expect(r?.isError).toBeFalsy();
    const pts = s.getDatasets()[0]!.getAllPixels();
    expect(pts.map((p) => [p.x, p.y])).toEqual([[250, 175], [400, 100]]);
    expect(textOf(r)).toMatch(/\(5, 5\)/);
    expect(textOf(r)).toMatch(/\(10, 10\)/);
    expect(textOf(r)).toMatch(/recorded as clicks/);
  });

  it('M9: every place or move returns a close-up picture with the new points ringed', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    const { h, seen } = host(s);
    const r = await doAgentTool('place_points', { series: 1, points: [{ x: 250, y: 175 }] }, h);
    expect(r?.content.some((c) => c.type === 'image')).toBe(true);
    expect(seen.selection).toEqual({ series: 0, points: [0] });
    const m = await doAgentTool('move_point', { series: 1, point: 1, to: { x: 260, y: 175 } }, h);
    expect(m?.content.some((c) => c.type === 'image')).toBe(true);
    expect(s.getDatasets()[0]!.getPixel(0).x).toBe(260);
    expect(seen.rendered).toBe(2);
  });

  it('M9: a point outside the figure is refused and nothing is placed', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    const { h, seen } = host(s);
    const r = await doAgentTool('place_points', { series: 1, points: [{ x: 250, y: 175 }, { x: 900, y: 10 }] }, h);
    expect(r?.isError).toBe(true);
    expect(textOf(r)).toMatch(/Point 2 is not a figure pixel/);
    expect(s.getDatasets()[0]!.getCount()).toBe(0);
    expect(seen.commits).toBe(0);
  });

  it('M9: select_points shows the selection on screen and changes no data', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    s.addFoundLines([line([[120, 200], [160, 200], [200, 200], [240, 200]])]);
    const { h, seen } = host(s);
    const r = await doAgentTool('select_points', { series: 1, region: { x: 150, y: 190, width: 60, height: 20 } }, h);
    expect(textOf(r)).toMatch(/Selected 2 of the 4 points/);
    expect(seen.selection).toEqual({ series: 0, points: [1, 2] });
    expect(seen.commits).toBe(0);
  });

  it('M9: the corrections work through the model - delete in a rectangle, cut, join, move to another line', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    s.addFoundLines([line([[120, 200], [160, 200], [200, 200], [240, 200]]), line([[260, 200], [300, 200]]), line([[120, 150], [160, 150]])]);
    const { h } = host(s);
    expect((await doAgentTool('join_lines', { series: 1, other: 2 }, h))?.isError).toBeFalsy();
    expect(s.getDatasetInfos()).toHaveLength(2);
    expect((await doAgentTool('move_to_line', { series: 2, points: [1], to: 1 }, h))?.isError).toBeFalsy();
    expect(s.getDatasetInfos()[1]!.pointCount).toBe(1);
    const del = await doAgentTool('delete_points', { series: 1, region: { x: 150, y: 190, width: 60, height: 20 } }, h);
    expect(textOf(del)).toMatch(/Deleted 2 points/);
  });

  it('M9: list_points gives each point its number, pixel, values and what was measured about it', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    s.addFoundLines([[{ x: 100, y: 250, role: null }, { x: 250, y: 175, role: 'bridged' }]]);
    const { h } = host(s);
    const t = textOf(await doAgentTool('list_points', { series: 1 }, h));
    expect(t).toMatch(/1: pixel \(100, 250\) → \(0, 0\)/);
    expect(t).toMatch(/2: pixel \(250, 175\) → \(5, 5\), bridged/);
  });
});

describe('M11: one step, one Undo entry; the agent never undoes the user', () => {
  it('M11: one tool call is one undo entry, however many points it places', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    const { h, seen } = host(s);
    await doAgentTool('place_points', { series: 1, points: [{ x: 200, y: 200 }, { x: 250, y: 175 }, { x: 300, y: 150 }] }, h);
    expect(seen.commits).toBe(1);
  });

  it('M11: the agent\'s undo takes back its own latest step while it is still the newest', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    const { h } = host(s);
    await doAgentTool('place_points', { series: 1, points: [{ x: 200, y: 200 }, { x: 250, y: 175 }] }, h);
    const r = await doAgentTool('undo', {}, h);
    expect(textOf(r)).toMatch(/Undid your last step: Placed 2 points in "Series 1"/);
    expect(s.getDatasets()[0]!.getCount()).toBe(0);
  });

  it('M11: the agent\'s undo is refused once the user has changed the figure since', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    const { h, userEdit } = host(s);
    await doAgentTool('place_points', { series: 1, points: [{ x: 200, y: 200 }] }, h);
    userEdit();
    const r = await doAgentTool('undo', {}, h);
    expect(r?.isError).toBe(true);
    expect(textOf(r)).toBe(USER_CHANGED);
    expect(s.getDatasets()[0]!.getCount()).toBe(1);
  });

  it('M11: a call that changes nothing records no step', async () => {
    const s = calibrate(CONTOUR_AXES_CONFIG);
    s.addFoundLines([line([[120, 200], [160, 200]])]);
    const { h, seen } = host(s);
    await doAgentTool('set_level', { series: 1, level: 3 }, h);
    await doAgentTool('set_level', { series: 1, level: 3 }, h);
    expect(seen.commits).toBe(1);
  });
});

describe('M13 / M10 / M8', () => {
  it('M13: a level the agent supplies is recorded exactly as a typed one', async () => {
    const s = calibrate(CONTOUR_AXES_CONFIG);
    s.addFoundLines([line([[120, 200], [160, 200]])]);
    const { h } = host(s);
    const r = await doAgentTool('set_level', { series: 1, level: 0.5 }, h);
    expect(textOf(r)).toMatch(/recorded as typed/);
    expect(s.getContourLevel(0)).toMatchObject({ value: 0.5, source: 'typed' });
  });

  it('M8 / M12: a label read Find lines offers is shown, and use_label_read records it as read from the label, not typed', async () => {
    const s = calibrate(CONTOUR_AXES_CONFIG);
    s.addFoundLines([line([[120, 200], [160, 200]]), line([[120, 150], [160, 150]])]);
    s.setLabelRead(0, { text: '3', value: 3, refused: null, at: [140, 200] });
    s.setLabelRead(1, { text: '?', value: null, refused: 'it is not a number', at: [140, 150] });
    const { h, seen } = host(s);
    const listed = seriesList(h.getState().series);
    expect(listed).toMatch(/\[1\] "Series 1" - 2 points, no level, its label reads "3" = 3 \(offered; use_label_read takes it\)/);
    expect(listed).toMatch(/\[2\] "Series 2" - 2 points, no level, its label read as "\?" was not used - it is not a number/);
    const r = await doAgentTool('use_label_read', { series: 1 }, h);
    expect(textOf(r)).toMatch(/recorded as read from the label/);
    expect(s.getContourLevel(0)).toMatchObject({ value: 3, source: 'label' });
    expect((await doAgentTool('use_label_read', { series: 2 }, h))?.isError).toBe(true);
    expect(seen.commits).toBe(1);
  });

  it('M13: set_level on a type with no levels is refused', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    const { h } = host(s);
    const r = await doAgentTool('set_level', { series: 1, level: 1 }, h);
    expect(textOf(r)).toMatch(/has no levels/);
  });

  it('M10: export hands the record back as data and says which Settings shaped it', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    const { h } = host(s);
    const r = await doAgentTool('export', { format: 'csv' }, h);
    expect(r?.isError).toBeFalsy();
    expect(textOf(r)).toMatch(/Shaped by the user's choices in PlotTracer \(the Export menu and Settings\): rounded to the figure's own resolution, decimal point/);
    expect(textOf(r)).toContain('x,y\n1,2');
  });

  it('M10: export gives every series unless one is named, and says which it holds', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    s.addDataset('Blend B');
    const { h, seen } = host(s);
    expect(textOf(await doAgentTool('export', { format: 'csv' }, h))).toMatch(/The record of every series \("Series 1", "Blend B"\)/);
    expect(seen.scope).toBe('all');
    expect(textOf(await doAgentTool('export', { format: 'csv', series: 'Series 1' }, h))).toMatch(/The record of series \[1\] "Series 1" alone/);
    expect(seen.scope).toBe('active');
    expect(s.getActiveDatasetIndex()).toBe(0);
  });

  it('M10: saving with may-save off is refused, and the data still comes back', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    const { h } = host(s);
    const r = await doAgentTool('export', { format: 'csv', save_as: 'out.csv' }, h);
    expect(r?.isError).toBe(true);
    expect(textOf(r)).toMatch(/Saving is off in Settings/);
    expect(textOf(r)).toContain('x,y\n1,2');
  });

  it('M8: find_lines takes the colour from a pixel on a line when no colour is given', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    const { h } = host(s);
    const r = await doAgentTool('find_lines', { at: { x: 200, y: 200 } }, h);
    expect(textOf(r)).toMatch(/found lines of #112233/);
  });
});

describe('role-play 2026-10-12: an agent hears a type\'s record, not its raw clicks', () => {
  const bar = (): Session => {
    const s = new CalibrationSession<CalibratedAxes>(BAR_AXES_CONFIG as never);
    s.handleCalibrationClick(300, 250);
    s.confirmCalibrationValues(['0']);
    s.handleCalibrationClick(300, 50);
    s.confirmCalibrationValues(['10']);
    walkCategoryAxis(s as never, { from: { x: 50, y: 250 }, to: { x: 450, y: 250 } });
    expect(s.runCalibration()).toBe(true);
    return s;
  };

  it('a bar chart counts bars: four corner clicks are 2 bars, and a lone corner is a bar half placed', () => {
    const s = bar();
    for (const [x, y] of [[60, 150], [140, 250], [160, 100], [240, 250], [260, 120]] as const) s.addDataPoint(x, y);
    expect(recordCount(s, 0)).toBe('2 bars, and 1 more half placed (5 clicks)');
  });

  it('place_points on a bar chart lists the clicks by pixel only, then the bars as PlotTracer records them', async () => {
    const s = bar();
    const { h, seen } = host(s);
    const r = textOf(await doAgentTool('place_points', { series: 1, points: [{ x: 60, y: 150 }, { x: 140, y: 250 }] }, h));
    expect(r).toContain('Placed 2 clicks in series [1] "Series 1" (now 1 bar (2 clicks))');
    expect(r).toContain('click 2: pixel (140, 250)');
    expect(r).not.toMatch(/→/);
    expect(r).toContain('As PlotTracer records them now:\nx,y\n1,2');
    expect(seen.scope).toBe('active');
  });

  it('a flat type keeps its points', () => {
    const s = calibrate(XY_AXES_CONFIG);
    s.addDataPoint(150, 200);
    expect(recordCount(s, 0)).toBeNull();
  });
});

describe('role-play 2026-10-12: Guide points, offered to an agent as the screen offers it', () => {
  it('place_guide_points lays the guide points and PlotTracer draws the curve between them, as Auto-extract ▸ Guide points does', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    const { h, seen } = host(s);
    const r = await doAgentTool('place_guide_points', { series: 1, points: [{ x: 120, y: 200 }, { x: 200, y: 150 }, { x: 280, y: 180 }] }, h);
    expect(r?.isError).toBeFalsy();
    const pts = s.getDatasets()[0]!.getAllPixels();
    expect(pts.filter((p) => p.metadata?.['role'] === 'anchor')).toHaveLength(3);
    expect(pts.filter((p) => p.metadata?.['role'] === 'interpolated').length).toBeGreaterThan(0);
    const t = textOf(r);
    expect(t).toMatch(/^Laid 3 guide points in series \[1\] "Series 1" \(now \d+ points\): PlotTracer drew the curve through them, so the \d+ points between them come from that curve, not from the ink\./);
    expect(t).toContain('guide point 2: pixel (200, 150)');
    expect(seen.commits).toBe(1);
  });

  it('is refused where the screen does not offer Guide points (a bar chart), saying so', async () => {
    const s = new CalibrationSession<CalibratedAxes>(BAR_AXES_CONFIG as never);
    s.handleCalibrationClick(300, 250);
    s.confirmCalibrationValues(['0']);
    s.handleCalibrationClick(300, 50);
    s.confirmCalibrationValues(['10']);
    walkCategoryAxis(s as never, { from: { x: 50, y: 250 }, to: { x: 450, y: 250 } });
    expect(s.runCalibration()).toBe(true);
    const { h } = host(s);
    const r = await doAgentTool('place_guide_points', { series: 1, points: [{ x: 60, y: 150 }, { x: 140, y: 200 }] }, h);
    expect(r?.isError).toBe(true);
    // v2.8 A11: in the words the card's greyed Follow guide points gives on hover
    expect(textOf(r)).toBe('A bar is recorded by its ends, and a fill or a guide curve gives a shape\u2019s middle. Colour trace reads every bar of one colour whole; Place points marks one by hand.');
    expect(s.getDatasets()[0]!.getAllPixels()).toHaveLength(0);
  });

  it('it is listed among the tools, and it is a step', () => {
    expect(AGENT_TOOLS.map((t) => t.name)).toContain('place_guide_points');
  });
});

describe('role-play 2026-10-12: Find this line, offered to an agent', () => {
  it('find_lines with this_line_only and at finds only the line through that pixel', async () => {
    const { h } = host(calibrate(XY_AXES_CONFIG));
    expect(textOf(await doAgentTool('find_lines', { at: { x: 150, y: 200 }, this_line_only: true }, h))).toContain('found the line of #112233 at 150,200');
  });
  it('this_line_only without at is refused, saying what it needs', async () => {
    const { h } = host(calibrate(XY_AXES_CONFIG));
    const r = await doAgentTool('find_lines', { colour: '#112233', this_line_only: true }, h);
    expect(r?.isError).toBe(true);
    expect(textOf(r)).toMatch(/this_line_only needs at/);
  });
});

// ── v2.8: the server follows the 2.7 workflow (docs/v2.8-mcp-cases.md, A1 to A19) ──

describe('v2.8: an agent does what a card does, in the card\'s words', () => {
  it('A1: no tool description names a control 2.7 removed or renamed', () => {
    const retired = [/plot box/i, /Auto-extract ▸/, /Image ▸ Mask/, /painted out/i, /\bCut\b/];
    for (const t of AGENT_TOOLS) for (const r of retired) expect(t.description, `${t.name}: ${r}`).not.toMatch(r);
    const names = AGENT_TOOLS.map((t) => t.name);
    expect(names).toContain('split_line');
    expect(names).not.toContain('cut_line');
    expect(AGENT_TOOLS.find((t) => t.name === 'place_guide_points')!.description).toMatch(/Data extraction ▸ Follow guide points/);
    expect(AGENT_TOOLS.find((t) => t.name === 'mask_area')!.description).toMatch(/Legend ▸ Mask an area/);
  });

  it('A2: a masked area is said to be laid over the figure and left out by every reader', () => {
    expect(AGENT_TOOLS.find((t) => t.name === 'mask_area')!.description).toMatch(/laid over the figure.*every reader leaves it out/);
  });

  it('A3: before the calibration, a data tool is refused, and told it may run detect_axes for the user to check and Calibrate', async () => {
    const { h } = host(new CalibrationSession<CalibratedAxes>(XY_AXES_CONFIG as never));
    for (const name of ['auto_extract', 'colour_trace', 'erase', 'place_points', 'find_lines']) {
      const r = await doAgentTool(name, { series: 1, colour: '#112233', shape: 'curve', region: { x: 1, y: 1, width: 5, height: 5 }, points: [{ x: 1, y: 1 }] }, h);
      expect(r?.isError, name).toBe(true);
      expect(textOf(r), name).toBe(NOT_CALIBRATED);
    }
    expect(NOT_CALIBRATED).toMatch(/detect_axes/);
    expect(NOT_CALIBRATED).toMatch(/presses Calibrate/);
  });

  it('A3: get_state says the walk in order: capture, the graph type with the suggested one, then the calibration', async () => {
    const { h } = host(new CalibrationSession<CalibratedAxes>(XY_AXES_CONFIG as never), { captured: false });
    const said = describeState(h.getState());
    expect(said).toMatch(/not captured yet.*capture_figure/s);
    expect(said).toMatch(/Graph types:.*xy \(XY, suggested\).*bar \(Bar\)/s);
  });

  it('A13: during a Trace Challenge round every tool that changes data is refused, and get_state says a round is played', async () => {
    const { h, seen } = host(calibrate(XY_AXES_CONFIG), { challenge: true });
    for (const name of ['place_points', 'find_lines', 'auto_extract', 'colour_trace', 'erase', 'detect_legend', 'add_series']) {
      const r = await doAgentTool(name, { series: 1, name: 'x', colour: '#112233', shape: 'curve', region: { x: 1, y: 1, width: 5, height: 5 }, points: [{ x: 1, y: 1 }] }, h);
      expect(r?.isError, name).toBe(true);
      expect(textOf(r), name).toBe('The Trace Challenge is traced by hand.');
    }
    expect(seen.cards).toEqual([]);
    expect(describeState(h.getState())).toMatch(/Trace Challenge round is being played/);
  });
});

describe('v2.8: the walk, by the agent, the calibration approved by the user', () => {
  const fresh = () => new CalibrationSession<CalibratedAxes>(XY_AXES_CONFIG as never);
  const R = { x: 10, y: 20, width: 300, height: 200 };

  it('A15: capture_figure and mark_data_area are the card\'s Capture figure and data area, one call each', async () => {
    const { h, seen } = host(fresh(), { captured: false });
    expect((await doAgentTool('capture_figure', {}, h))?.isError).toBeFalsy();
    expect((await doAgentTool('capture_figure', { region: R }, h))?.isError).toBeFalsy();
    expect((await doAgentTool('mark_data_area', { region: R }, h))?.isError).toBeFalsy();
    expect(seen.cards).toEqual([{ kind: 'capture', region: null }, { kind: 'capture', region: R }, { kind: 'data-area', region: R }]);
  });

  it('A16: set_graph_type takes a type by id, and an unknown one is refused with the list and the suggestion', async () => {
    const { h, seen } = host(fresh());
    expect((await doAgentTool('set_graph_type', { type: 'bar' }, h))?.isError).toBeFalsy();
    const r = await doAgentTool('set_graph_type', { type: 'radar' }, h);
    expect(r?.isError).toBe(true);
    expect(textOf(r)).toMatch(/xy \(XY, suggested\).*bar \(Bar\)/s);
    expect(seen.cards).toEqual([{ kind: 'graph-type', id: 'bar' }]);
  });

  it('A17: detect_axes is Automatic axis detection, and once the user has pressed Calibrate, the calibration is not the agent\'s to change', async () => {
    const { h, seen } = host(fresh());
    expect((await doAgentTool('detect_axes', {}, h))?.isError).toBeFalsy();
    expect(seen.cards).toEqual([{ kind: 'detect-axes' }]);
    const done = host(calibrate(XY_AXES_CONFIG));
    for (const [name, args] of [['detect_axes', {}], ['set_graph_type', { type: 'bar' }], ['capture_figure', {}]] as const) {
      const r = await doAgentTool(name, args, done.h);
      expect(r?.isError, name).toBe(true);
      expect(textOf(r), name).toMatch(/calibrated.*the user's/);
    }
    expect(done.seen.cards).toEqual([]);
  });

  it('A17: detect_axes is described as leaving the points for the user to check and Calibrate', () => {
    expect(AGENT_TOOLS.find((t) => t.name === 'detect_axes')!.description).toMatch(/presses Calibrate/);
  });
});

describe('v2.8: the Legend and Data extraction cards', () => {
  const R = { x: 10, y: 20, width: 100, height: 50 };

  it('A5, A6: detect_legend and mark_legend are the Legend card\'s Auto detect legend and Mark legend', async () => {
    const { h, seen } = host(new CalibrationSession<CalibratedAxes>(XY_AXES_CONFIG as never));
    expect((await doAgentTool('detect_legend', {}, h))?.isError).toBeFalsy();
    expect((await doAgentTool('mark_legend', { region: R }, h))?.isError).toBeFalsy();
    expect(seen.cards).toEqual([{ kind: 'detect-legend' }, { kind: 'mark-legend', region: R }]);
  });

  it('A7, A8, A10: auto_extract, colour_trace and erase are the Data extraction card\'s, and say what the card says', async () => {
    const { h, seen } = host(calibrate(XY_AXES_CONFIG));
    expect(textOf(await doAgentTool('auto_extract', {}, h))).toBe('the card did auto-extract');
    expect((await doAgentTool('colour_trace', { colour: '#112233', shape: 'scatter' }, h))?.isError).toBeFalsy();
    expect((await doAgentTool('colour_trace', { at: { x: 5, y: 6 } }, h))?.isError).toBeFalsy();
    expect((await doAgentTool('erase', { region: R }, h))?.isError).toBeFalsy();
    expect(seen.cards).toEqual([
      { kind: 'auto-extract' },
      { kind: 'colour-trace', colour: '#112233', shape: 'scatter' },
      { kind: 'colour-trace', colour: '#112233', shape: 'curve' },
      { kind: 'erase', region: R },
    ]);
  });

  it('A10: erase without a rectangle is refused, and nothing is erased', async () => {
    const { h, seen } = host(calibrate(XY_AXES_CONFIG));
    expect((await doAgentTool('erase', {}, h))?.isError).toBe(true);
    expect(seen.cards).toEqual([]);
  });

  it('A19: use_category_names is the card\'s Use them', async () => {
    const { h, seen } = host(calibrate(XY_AXES_CONFIG));
    expect((await doAgentTool('use_category_names', {}, h))?.isError).toBeFalsy();
    expect(seen.cards).toEqual([{ kind: 'use-category-names' }]);
  });
});

describe('v2.8: the fully autonomous route (David, 2026-11-09)', () => {
  const fresh = () => new CalibrationSession<CalibratedAxes>(XY_AXES_CONFIG as never);

  it('A21: with the switch off, calibrate is refused and says how the user approves, and where the switch is', async () => {
    const { h, seen } = host(fresh());
    const r = await doAgentTool('calibrate', {}, h);
    expect(r?.isError).toBe(true);
    expect(textOf(r)).toBe(AGENT_MAY_NOT_CALIBRATE);
    expect(AGENT_MAY_NOT_CALIBRATE).toMatch(/check the points and press Calibrate.*Settings ▸ Agents ▸ Agents may calibrate without me/s);
    expect(seen.cards).toEqual([]);
  });

  it('A21: with the switch on, calibrate is the card\'s Calibrate button', async () => {
    const { h, seen } = host(fresh(), { mayCalibrate: true });
    expect((await doAgentTool('calibrate', {}, h))?.isError).toBeFalsy();
    expect(seen.cards).toEqual([{ kind: 'calibrate' }]);
  });

  it('A21: once the figure is calibrated, calibrate is refused like the other calibration steps', async () => {
    const { h, seen } = host(calibrate(XY_AXES_CONFIG), { mayCalibrate: true });
    const r = await doAgentTool('calibrate', {}, h);
    expect(r?.isError).toBe(true);
    expect(textOf(r)).toMatch(/calibration is the user's/);
    expect(seen.cards).toEqual([]);
  });

  it('A22: get_state says an agent\'s calibration was not checked by a person', () => {
    const { h } = host(calibrate(XY_AXES_CONFIG));
    expect(describeState({ ...h.getState(), calibratedBy: 'agent' })).toMatch(/Calibration: done by the agent, not checked by a person\./);
    expect(describeState({ ...h.getState(), calibratedBy: 'user' })).toMatch(/Calibration: done \(by the user\)/);
  });

  it('A23: still no tool places a calibration point by hand', () => {
    const names = AGENT_TOOLS.map((t) => t.name);
    expect(names.filter((n) => /calibrat|graph_type|axes/i.test(n)).sort()).toEqual(['calibrate', 'detect_axes', 'set_graph_type']);
    expect(AGENT_TOOLS.find((t) => t.name === 'calibrate')!.inputSchema.properties).toEqual({});
  });
});

// ⚑ v2.8 A11, found by Saluki's drives (2026-11-09): on a calibrated Line chart find_lines said "Calibrate the axes
// first" and colour_trace said it "does not apply to a Box Plot / Error Bar series". A tool the card greys is refused
// with the card's own hover reason, word for word, and nothing runs.
describe('v2.8 A11: a tool the card greys is refused in the card\'s words', () => {
  const lineChart = () => {
    const s = new CalibrationSession<CalibratedAxes>(CATEGORICAL_LINE_CONFIG as never);
    s.handleCalibrationClick(300, 250);
    s.confirmCalibrationValues(['0']);
    s.handleCalibrationClick(300, 50);
    s.confirmCalibrationValues(['10']);
    walkCategoryAxis(s as never, { from: { x: 50, y: 250 }, to: { x: 450, y: 250 } });
    expect(s.runCalibration()).toBe(true);
    return host(s);
  };
  const LINES_ONLY = 'Only where lines are the record (XY, Contour).';

  it('A11: on a Line chart, find_lines answers the greyed Find lines\' reason, not "Calibrate the axes first"', async () => {
    const { h } = lineChart();
    const r = await doAgentTool('find_lines', { colour: '#112233' }, h);
    expect(r?.isError).toBe(true);
    expect(textOf(r)).toBe(LINES_ONLY);
  });

  it('A11: on a Line chart, colour_trace answers the greyed Colour trace\'s reason, not the Box Plot one, and the card is not pressed', async () => {
    const { h, seen } = lineChart();
    const r = await doAgentTool('colour_trace', { colour: '#112233' }, h);
    expect(r?.isError).toBe(true);
    expect(textOf(r)).toBe('Auto-extract has nothing to trace here - each category is one click, not a curve or a blob. Place points by hand.');
    expect(seen.cards).toEqual([]);
  });

  it('A11: on a Line chart, split_line answers the greyed Split a line\'s reason', async () => {
    const { h } = lineChart();
    const r = await doAgentTool('split_line', { series: 1, point: 2 }, h);
    expect(r?.isError).toBe(true);
    expect(textOf(r)).toBe(LINES_ONLY);
  });

  it('A11: on a Line chart, auto_extract answers the greyed Auto-extract all series\' reason, and the card is not pressed', async () => {
    const { h, seen } = lineChart();
    const r = await doAgentTool('auto_extract', {}, h);
    expect(r?.isError).toBe(true);
    expect(textOf(r)).toBe('No tool on this card reads a series of this graph type by its colour.');
    expect(seen.cards).toEqual([]);
  });

  it('A11: on a Line chart, place_points still works, as the card\'s Place points does', async () => {
    const { h } = lineChart();
    expect((await doAgentTool('place_points', { series: 1, points: [{ x: 120, y: 200 }] }, h))?.isError).toBeFalsy();
  });

  it('A11: on a heatmap, place_points answers the greyed Place points\' reason, and nothing is placed', async () => {
    const s = new CalibrationSession<CalibratedAxes>(HEATMAP_AXES_CONFIG as never);
    const { h } = host(s, { calibrated: true });
    const r = await doAgentTool('place_points', { series: 1, points: [{ x: 120, y: 200 }] }, h);
    expect(r?.isError).toBe(true);
    expect(textOf(r)).toBe('A heatmap is read from its grid: Read cells, at the end of the calibration card.');
    expect(s.getDatasets()[0]!.getAllPixels()).toHaveLength(0);
  });

  it('A11: get_state lists the card\'s greyed tools with their reasons, beside the ones it offers', () => {
    const { h } = lineChart();
    const text = describeState({
      ...h.getState(),
      screenTools: [{ name: 'Data extraction', greyed: null, choices: ['Place points'], greyedChoices: [{ name: 'Find lines', reason: LINES_ONLY }] }],
    });
    expect(text).toContain(`Data extraction, whose card offers Place points, and greys Find lines ("${LINES_ONLY}")`);
  });
});

// v2.8 A9: fill_region is Data extraction ▸ Fill a region, with a pixel inside the region; one step, the card's result.
describe('v2.8 A9: fill_region is the card\'s Fill a region', () => {
  it('A9: fill_region presses Fill a region at the pixel, into the series named, as a click with the tool picked does', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    s.addDataset();
    const { h, seen } = host(s);
    const r = await doAgentTool('fill_region', { series: 2, at: { x: 120, y: 200 } }, h);
    expect(r?.isError).toBeFalsy();
    expect(seen.cards).toEqual([{ kind: 'fill-region', at: { x: 120, y: 200 } }]);
    expect(s.getActiveDatasetIndex()).toBe(1);
  });

  it('A9: it needs the series and a pixel inside the figure, and the card is not pressed without them', async () => {
    const { h, seen } = host(calibrate(XY_AXES_CONFIG));
    expect((await doAgentTool('fill_region', { at: { x: 120, y: 200 } }, h))?.isError).toBe(true);
    expect((await doAgentTool('fill_region', { series: 1 }, h))?.isError).toBe(true);
    expect((await doAgentTool('fill_region', { series: 1, at: { x: 9000, y: 200 } }, h))?.isError).toBe(true);
    expect(seen.cards).toEqual([]);
  });

  it('A9: before the calibration it is refused like every data tool, and on a bar chart in the greyed tool\'s words', async () => {
    expect(NEEDS_CALIBRATION.has('fill_region')).toBe(true);
    const s = new CalibrationSession<CalibratedAxes>(BAR_AXES_CONFIG as never);
    const { h } = host(s, { calibrated: true });
    const r = await doAgentTool('fill_region', { series: 1, at: { x: 120, y: 200 } }, h);
    expect(textOf(r)).toMatch(/^A bar is recorded by its ends/);
  });

  it('A9: its description names the card and the button', () => {
    expect(AGENT_TOOLS.find((t) => t.name === 'fill_region')?.description).toMatch(/^Data extraction ▸ Fill a region/);
  });
});

// v2.8 A18: given detection finds nothing usable, the result says what the card says, nothing is placed, and the agent
// is told to ask the user to calibrate by hand (no tool places a calibration point, A23)
describe('v2.8 A18: detection that finds nothing usable', () => {
  const NONE = 'No calibration points could be fixed on this figure - place them by hand: click a point’s chip, then the figure.';
  it('A18: the card\'s sentence, word for word, then that the user calibrates it by hand', () => {
    expect(detectAxesNothing(NONE, null)).toBe(`The card says: "${NONE}" No tool places a calibration point: ask the user to calibrate the figure by hand, then call get_state.`);
  });
  it('A18: where the data area was still marked, the result says so, as the card keeps it', () => {
    expect(detectAxesNothing(NONE, { x: 60, y: 30, width: 400, height: 250 })).toMatch(/ The data area is still marked: x 60 to 460, y 30 to 280\./);
  });
  it('A18: bars read the other way round: the card\'s sentence, and the user ticks the box, since no tool does', () => {
    const t = 'The numbers run up the side, so these bars look horizontal: tick Horizontal bars and press Automatic axis detection again.';
    expect(detectAxesNothing(t, null)).toBe(`The card says: "${t}" No tool ticks Horizontal bars: ask the user to do it, then run detect_axes again.`);
  });
});

// The code review of 2026-11-28 (docs/v2.8-mcp-cases.md, "Code review"): each finding, held by a test
describe('code review, 2026-11-28', () => {
  it('every tool that changes the figure is a step, so a full round holds it (fill_region was not)', () => {
    const notSteps = new Set(['list_folder', 'open_figure', 'list_points', 'select_points', 'export', 'undo']);
    for (const t of DOING_TOOLS) if (!notSteps.has(t.name)) expect(isStep(t.name), t.name).toBe(true);
  });

  it('every tool that adds or changes points waits for the calibration (place_guide_points did not)', () => {
    for (const name of ['place_points', 'place_guide_points', 'fill_region', 'colour_trace', 'auto_extract']) expect(NEEDS_CALIBRATION.has(name), name).toBe(true);
  });

  it('only the tools that change nothing skip the queue: select_points and export wait their turn', () => {
    expect([...LOOKING].sort()).toEqual(['get_state', 'list_points', 'point_out', 'view_figure']);
  });

  it('place_points names a refused point counting from 1, as everything else does', async () => {
    const { h } = host(calibrate(XY_AXES_CONFIG));
    const r = await doAgentTool('place_points', { series: 1, points: [{ x: 10, y: 10 }, { x: 99999, y: 10 }] }, h);
    expect(textOf(r)).toMatch(/^Point 2 is not a figure pixel/);
  });

  it('an undo while Find lines is still reading undoes nothing and says so', async () => {
    const { h } = host(calibrate(XY_AXES_CONFIG));
    const r = await doAgentTool('undo', {}, { ...h, undoAgentStep: () => 'busy' });
    expect(r).toEqual({ isError: true, content: [{ type: 'text', text: FIND_LINES_BUSY }] });
  });
});

// v2.8 C1 to C9 (docs/v2.8-mcp-cases.md, "Curve Fit, Measure and Geometry for the agent"; David 2026-11-29)
describe('C1 to C9: the agent fits curves and measures, as the cards do', () => {
  /** Series 1 holds y = x + 1 for x = 0..8 (pixels: x 100 + 30x, y 250 - 15y). */
  const straight = (flat = false) => {
    const s = calibrate(XY_AXES_CONFIG);
    for (let x = 0; x <= 8; x++) s.addDataPoint(100 + 30 * x, 250 - 15 * (flat ? 4 : x + 1));
    return s;
  };

  it('C1/C2: curve_fit is the card\'s Run: the fit is stored on the series, one step, and the result is the card\'s output', async () => {
    const s = straight();
    const { h, seen } = host(s);
    const r = await doAgentTool('curve_fit', { series: 1, model: 'polynomial', degree: 1 }, h);
    expect(r?.isError).toBeFalsy();
    expect(textOf(r)).toMatch(/^Curve fit on series \[1\] "Series 1" \(now 9 points\):\ny = .*x\n/);
    expect(textOf(r)).toMatch(/R² = 1\.00000 · RMS = \S+ · n = 9/);
    expect(getCurveFitState(s.getDatasets()[0]!)).not.toBeNull();
    expect(seen.commits).toBe(1);
  });

  it('C2: the result carries the card\'s sentences when R² has no meaning or the fit did not settle', () => {
    const r = curveFitReport({ model: 'exponential', degree: 1, restrict: false, xMin: null, xMax: null, coefficients: [1, 1], rms: 0.5, n: 4, fitXMin: 0, fitXMax: 1, converged: false });
    expect(r).toContain(CURVE_FIT_NO_R2);
    expect(r).toContain(CURVE_FIT_NOT_CONVERGED);
    expect(r).toContain('R² = - · RMS = 0.50000 · n = 4');
  });

  it('C3: refusals are the card\'s: too few points, a bad x-range, an unknown model, and a type the card is not on', async () => {
    const { h, seen } = host(straight());
    expect(textOf(await doAgentTool('curve_fit', { series: 1, model: 'polynomial', degree: 9 }, h))).toBe('Not enough points for a degree 9 fit - need at least 10, have 9.');
    expect(textOf(await doAgentTool('curve_fit', { series: 1, model: 'polynomial', degree: 1, x_min: 5, x_max: 2 }, h))).toBe('Enter a valid x-range (min less than max).');
    // review 2026-11-30: one bound alone is said as such, and degree is checked only where it means something
    expect(textOf(await doAgentTool('curve_fit', { series: 1, model: 'polynomial', degree: 1, x_min: 2 }, h))).toBe('Give both x_min and x_max to fit part of the series, or neither to fit all of it.');
    expect(textOf(await doAgentTool('curve_fit', { series: 1, model: 'exponential', degree: 0, x_min: 5, x_max: 2 }, h))).toBe('Enter a valid x-range (min less than max).');
    expect(textOf(await doAgentTool('curve_fit', { series: 1, model: 'cubic-spline' }, h))).toMatch(/^model has to be one of polynomial, exponential, power, logarithmic, gaussian, logistic\./);
    expect(seen.commits).toBe(0);
    const bar = host(calibrate(BAR_AXES_CONFIG));
    expect(textOf(await doAgentTool('curve_fit', { series: 1, model: 'polynomial', degree: 1 }, bar.h))).toMatch(/Curve Fit is offered on XY graphs only/);
  });

  it('C4: clear_curve_fit is the card\'s Clear, and get_state names the fit on its series', async () => {
    const s = straight();
    const { h, seen } = host(s);
    await doAgentTool('curve_fit', { series: 1, model: 'polynomial', degree: 1 }, h);
    const fit = getCurveFitState(s.getDatasets()[0]!)!;
    expect(describeSeries({ index: 0, name: 'S', colour: [0, 0, 0], pointCount: 9, level: null, selected: true, curveFit: 'y = 1x + 1' })).toContain(', curve fit y = 1x + 1');
    expect(fit).not.toBeNull();
    const r = await doAgentTool('clear_curve_fit', { series: 1 }, h);
    expect(textOf(r)).toMatch(/^Cleared the curve fit on series \[1\] "Series 1"/);
    expect(getCurveFitState(s.getDatasets()[0]!)).toBeNull();
    expect(seen.commits).toBe(2);
  });

  it('C8: geometry is the card\'s Compute, its result the card\'s summary; clear_geometry is Clear', async () => {
    const s = straight();
    const { h, seen } = host(s);
    const r = await doAgentTool('geometry', { series: 1 }, h);
    expect(textOf(r)).toMatch(/^Geometry of series \[1\] "Series 1" \(now 9 points\):\nArc length = [\d.]+\nArea under curve = [\d.]+\nMax curvature = \S+ at point \d+$/);
    expect(getGeometryState(s.getDatasets()[0]!)).toEqual({ closed: false });
    expect(textOf(await doAgentTool('clear_geometry', { series: 1 }, h))).toMatch(/^Cleared the geometry of series \[1\] "Series 1"/);
    expect(getGeometryState(s.getDatasets()[0]!)).toBeNull();
    expect(seen.commits).toBe(2);
  });

  it('C5/C6: measure takes the pixels the card\'s hint asks for, in its order, and refuses a wrong count in the hint\'s words', async () => {
    const { h, seen } = host(straight());
    expect(textOf(await doAgentTool('measure', { kind: 'distance', points: [{ x: 1, y: 1 }, { x: 5, y: 5 }] }, h))).toBe('distance measured');
    expect(seen.measured[0]).toEqual({ kind: 'distance', points: [{ x: 1, y: 1 }, { x: 5, y: 5 }] });
    expect(textOf(await doAgentTool('measure', { kind: 'distance', points: [{ x: 1, y: 1 }] }, h))).toBe('A distance takes 2 pixels: point A, then point B.');
    expect(textOf(await doAgentTool('measure', { kind: 'angle', points: [{ x: 1, y: 1 }, { x: 2, y: 2 }] }, h))).toBe('An angle takes 3 pixels: the vertex, then the two arms.');
    expect(textOf(await doAgentTool('measure', { kind: 'area', points: [{ x: 1, y: 1 }, { x: 2, y: 2 }] }, h))).toBe('Place at least 3 points to close an area.');
    expect(textOf(await doAgentTool('measure', { kind: 'colour', points: [{ x: 1, y: 1 }, { x: 2, y: 2 }] }, h))).toBe('A colour takes 1 pixel.');
    expect(textOf(await doAgentTool('measure', { kind: 'distance', points: [{ x: 1, y: 1 }, { x: 900, y: 5 }] }, h))).toMatch(/^Point 2 is not a figure pixel/);
    expect(seen.measured).toHaveLength(1);
  });

  it('C5: measuring needs no calibration, as the Measure tool does not (a slope is refused by the tool itself)', async () => {
    const s = new CalibrationSession<CalibratedAxes>(XY_AXES_CONFIG as never);
    const { h, seen } = host(s, { calibrated: false });
    expect(textOf(await doAgentTool('measure', { kind: 'distance', points: [{ x: 1, y: 1 }, { x: 5, y: 5 }] }, h))).toBe('distance measured');
    expect(textOf(await doAgentTool('curve_fit', { series: 1, model: 'polynomial', degree: 1 }, h))).toBe(NOT_CALIBRATED);
    expect(seen.measured).toHaveLength(1);
  });

  it('C7: set_scale takes two pixels, the distance between them and its unit', async () => {
    const { h, seen } = host(straight());
    expect(textOf(await doAgentTool('set_scale', { from: { x: 10, y: 10 }, to: { x: 110, y: 10 }, distance: 5, unit: 'mm' }, h))).toBe('scale set');
    expect(seen.scaled).toEqual([{ from: { x: 10, y: 10 }, to: { x: 110, y: 10 }, distance: 5, unit: 'mm' }]);
  });

  it('every new tool that changes the record is a step', () => {
    for (const n of ['curve_fit', 'clear_curve_fit', 'geometry', 'clear_geometry', 'measure', 'set_scale']) expect(isStep(n), n).toBe(true);
  });
});

// v2.8 (David 2026-11-29, after qwen36 on brick read pixel rounding as a fault): the agent is told what one figure pixel
// is worth on the axes, measured off the calibration
describe('the size of one pixel on the axes', () => {
  it('get_state and list_points say what one figure pixel is in X and in Y, so equal neighbouring values read as the resolution', async () => {
    const s = calibrate(XY_AXES_CONFIG); // pixels 100..400 are 0..10 in X, 250..100 are 0..10 in Y
    for (let x = 0; x < 3; x++) s.addDataPoint(150 + 30 * x, 200);
    expect(pixelResolution(s.getAxes()!, { x: 250, y: 175 })).toBe(
      'One figure pixel is about 0.0333 in X and 0.0667 in Y here, so neighbouring points can read the same value: that is the figure\'s resolution, not a fault.'
    );
    const { h } = host(s);
    expect(textOf(await doAgentTool('list_points', { series: 1 }, h))).toContain('One figure pixel is about 0.0333 in X and 0.0667 in Y');
    const st: AgentStateInput = { figure: { fileName: 'f.png', width: 500, height: 300 }, graphType: 'XY', calibrated: true, step: null, tip: null, series: [], places: [], resolution: 'One figure pixel is about 1 in X.' };
    expect(describeState(st)).toContain('One figure pixel is about 1 in X.');
  });

  it('list_points shows 50 points unless asked for more, and its description says why', async () => {
    const s = calibrate(XY_AXES_CONFIG);
    for (let x = 0; x < 80; x++) s.addDataPoint(101 + 3 * x, 200);
    const { h } = host(s);
    const t = textOf(await doAgentTool('list_points', { series: 1 }, h));
    expect(t).toMatch(/\n {2}50: pixel/);
    expect(t).not.toMatch(/\n {2}51: pixel/);
    expect(t).toContain('(30 more; pass from: 51 to see them.)');
    expect(AGENT_TOOLS.find((x) => x.name === 'list_points')!.description).toMatch(/50 at a time unless you ask for more/);
  });
});

describe('the tool list an agent reads first (David, 2026-11-29: trim it)', () => {
  // Measured before the trim: 25,801 characters, about 7,000 of the 17,000 tokens Pi sends a model first
  const listed = () => JSON.stringify(AGENT_TOOLS.map((t) => ({ name: t.name, description: t.description, inputSchema: t.inputSchema })));

  it('the whole tool list is under 20,000 characters', () => {
    expect(listed().length).toBeLessThan(20_000);
  });

  it('a pixel and a rectangle are written one way in every tool', () => {
    const shapes = new Map<string, Set<string>>();
    const walk = (v: unknown) => {
      if (!v || typeof v !== 'object') return;
      const o = v as Record<string, unknown>;
      const props = o.properties as Record<string, unknown> | undefined;
      const keys = props ? Object.keys(props).sort().join(',') : '';
      const kind = keys === 'x,y' ? 'pixel' : keys === 'height,width,x,y' ? 'rectangle' : null;
      if (kind) (shapes.get(kind) ?? shapes.set(kind, new Set()).get(kind)!).add(JSON.stringify(o));
      for (const c of Object.values(o)) walk(c);
    };
    for (const t of AGENT_TOOLS) walk(t.inputSchema);
    expect(shapes.get('pixel')?.size).toBe(1);
    expect(shapes.get('rectangle')?.size).toBe(1);
  });
});
