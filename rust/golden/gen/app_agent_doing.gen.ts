/** What an agent is answered: runs of tool calls over a real session, with the host the way Workspace.tsx has it. */
import { test } from 'vitest';
import { Golden } from './_golden';
import { CalibrationSession, type CalibratedAxes } from '../../../engine/calibrationSession.js';
import { ALL_AXES_TYPE_CONFIGS } from '../../../engine/axesTypeConfigs.js';
import { History } from '../../../engine/history.js';
import { buildExportJson, buildExportSections } from '../../../engine/exportAssembly.js';
import { renderTable } from '../../../engine/tableFormats.js';
import { formatCurveFitEquation, getCurveFitState } from '../../../engine/curveFitPanel.js';
import { geometrySummary, getGeometryState, runGeometry } from '../../../engine/geometryPanel.js';
import { describeState, pixelResolution, planView, type AgentStateInput } from '../../../ui/src/agent/agentTools.js';
import { AgentStepLog, doAgentTool, markPointResolver, recordCount, type AgentDoingHost } from '../../../ui/src/agent/agentDoing.js';
import { pointOutResult, readMarks, stripMarksText } from '../../../ui/src/agent/agentMarks.js';

type Session = CalibrationSession<CalibratedAxes>;
type Click = [number, number, string[]];
interface Run {
  config: string;
  clicks: Click[];
  lines?: [number, number][][];
  calls: [string, Record<string, unknown>][];
}

const W = 500, H = 300;

function start(r: Run): Session {
  const s = new CalibrationSession<CalibratedAxes>(ALL_AXES_TYPE_CONFIGS.find((c) => c.id === r.config) as never);
  s.setImageHeight(H);
  for (const [x, y, values] of r.clicks) {
    s.handleCalibrationClick(x, y);
    if (values.length) s.confirmCalibrationValues(values);
  }
  if (r.clicks.length && !s.runCalibration()) throw new Error(`${r.config}: ${s.getCalibrationError()}`);
  if (r.lines) s.addFoundLines(r.lines.map((l) => l.map(([x, y]) => ({ x, y, role: null }))));
  return s;
}

function host(s: Session): AgentDoingHost {
  type Doc = { state: ReturnType<Session['captureState']> };
  const history = new History<Doc>({ state: s.captureState() });
  const log = new AgentStepLog<Doc>();
  return {
    getState: (): AgentStateInput => ({
      figure: { fileName: 'fig.png', width: W, height: H },
      graphType: s.getConfig().label,
      calibrated: s.getAxes() !== null,
      step: null,
      tip: 'Click a point.',
      series: s.getDatasetInfos().map((d) => {
        const level = s.getContourLevel(d.index);
        const ds = s.getDatasets()[d.index]!;
        const ax = s.getAxes();
        const fit = getCurveFitState(ds), geo = getGeometryState(ds);
        const run = geo && ax ? runGeometry(ds, ax as never, geo.closed) : null;
        return {
          index: d.index, name: d.name, colour: d.color, pointCount: d.pointCount, record: recordCount(s, d.index),
          level: level ? { value: level.value, source: level.source } : null, selected: d.active, labelRead: s.getLabelRead(d.index),
          curveFit: fit ? formatCurveFitEquation(fit) : null,
          geometry: run ? ('error' in run ? run.error : geometrySummary(run.geometry).replace(/\n/g, ', ')) : null,
        };
      }),
      resolution: s.getAxes() && s.getConfig().axesKind === 'xy' ? pixelResolution(s.getAxes() as never, { x: W / 2, y: H / 2 }) : null,
      places: [],
      captured: true,
      challenge: false,
      graphTypes: ALL_AXES_TYPE_CONFIGS.map((c) => ({ id: c.id, label: c.label, suggested: false })),
    }),
    renderRegion: () => 'data:image/png;base64,AAAA',
    session: () => s,
    placeLikeClick: (x, y) => { s.addDataPoint(x, y); },
    curveFitChanged: () => undefined,
    commitStep: (label) => {
      history.commit({ state: s.captureState() });
      log.record(history.getPresent(), label);
    },
    undoAgentStep: () => {
      const c = log.check(history.getPresent());
      if (c === 'none' || c === 'user-changed') return c;
      const d = history.undo();
      if (d) s.restoreState(d.state);
      log.pop();
      return { undone: c.label };
    },
    showSelection: (series) => { s.setActiveDataset(series); },
    waitingForCalibration: () => undefined,
    afterRender: async () => undefined,
    findLines: async () => ({ text: '' }),
    inkAt: () => '#ffffff',
    maskArea: () => null,
    exportText: (format, scope) => {
      const a = { session: s, axes: s.getAxes()!, configId: s.getConfig().id, scope, precision: 'auto' as const, measures: [] };
      return { content: format === 'json' ? buildExportJson(a as never) : renderTable(buildExportSections(a as never), format, { decimalComma: false }) };
    },
    saveFile: async () => ({ error: 'no' }),
    settings: () => ({ decimalComma: false, fullPrecision: false, agentMayCalibrate: false }),
    card: async () => ({ text: '' }),
    measure: () => ({ text: '' }),
    setScale: () => ({ text: '' }),
  };
}

const XY: Click[] = [[100, 250, ['0']], [400, 250, ['10']], [100, 250, ['0']], [100, 100, ['10']]];
const two: [number, number][][] = [[[120, 200], [160, 201.5], [200, 200], [240, 190]], [[120, 150], [160, 150], [200, 150.25]]];
const runs: Record<string, Run> = {
  uncalibrated: {
    config: 'xy', clicks: [], calls: [
      ['list_points', { series: 1 }], ['place_points', { series: 1, points: [{ x: 1, y: 2 }] }], ['undo', {}], ['calibrate', {}], ['set_graph_type', { type: 'pye' }], ['set_graph_type', { type: 7 }],
      ['mark_data_area', {}], ['mark_data_area', { region: { x: 10, y: 10, width: 600, height: 5 } }], ['capture_figure', { region: { x: 1, y: 2 } }], ['export', { format: 'csv' }], ['find_lines', {}],
      ['measure', { kind: 'length', points: [] }], ['measure', { kind: 'distance', points: [{ x: 1, y: 1 }] }], ['measure', { kind: 'angle', points: [{ x: 1, y: 1 }, { x: 900, y: 1 }] }],
      ['measure', { kind: 'colour', points: [] }], ['measure', { kind: 'area', points: [{ x: 1, y: 1 }] }], ['measure', { kind: 'slope', points: [{ x: 1, y: 1 }] }], ['set_scale', { from: { x: 1, y: 1 } }],
    ],
  },
  lines: {
    config: 'xy', clicks: XY, lines: two, calls: [
      ['place_points', { points: [{ x: 300, y: 200 }] }], ['place_points', { series: 7, points: [{ x: 300, y: 200 }] }], ['place_points', { series: 1.5, points: [] }], ['place_points', { series: true, points: [] }],
      ['place_points', { series: 1, points: [] }], ['place_points', { series: 1, points: [{ x: 10, y: 10 }, { x: 501, y: 10 }] }], ['place_points', { series: 1, points: [{ x: 10 }] }],
      ['place_points', { series: 'Series 2', points: [{ x: 300, y: 150 }] }], ['place_points', { series: ' Series 1 ', points: [{ x: 180, y: 205 }, { x: 300.5, y: 180.123456789 }] }],
      ['place_points', { series: 'Nobody', points: [] }], ['place_points', { series: '', points: [] }],
      ['list_points', { series: 1 }], ['list_points', { series: 1, from: 3, count: 2 }], ['list_points', { series: 1, from: 99 }], ['list_points', { series: 1, count: -1 }], ['list_points', { series: 1, count: 1.5 }],
      ['list_points', { series: 1, from: 0 }],
      ['move_point', { series: 1, point: 1, to: { x: 121, y: 222 } }], ['move_point', { series: 1, point: 99, to: { x: 1, y: 1 } }], ['move_point', { series: 1, point: 'x', to: { x: 1, y: 1 } }], ['move_point', { series: 1, point: 1 }],
      ['move_point', { series: 1, point: 1, to: { x: 121, y: 222 } }],
      ['select_points', { series: 1, points: [3, 1, 2, 3] }], ['select_points', { series: 1, points: [1], region: {} }], ['select_points', { series: 1 }], ['select_points', { series: 1, points: [0] }],
      ['select_points', { series: 1, points: [1, 77, 78] }], ['select_points', { series: 1, region: { x: 100, y: 100, width: 100, height: 200 } }], ['select_points', { series: 1, region: { x: 0, y: 0, width: 0, height: 2 } }],
      ['select_points', { series: 1, region: { x: 0, y: 0, width: 1, height: 1 } }],
      ['delete_points', { series: 1, points: [2] }], ['delete_points', { series: 1, region: { x: 0, y: 0, width: 1, height: 1 } }], ['undo', {}], ['undo', {}],
      ['split_line', { series: 1, point: 2 }], ['split_line', { series: 1, point: 1 }], ['split_line', { series: 1, point: 44 }], ['join_lines', { series: 1, other: 1 }], ['join_lines', { series: 1, other: 2 }], ['join_lines', { series: 1 }],
      ['move_to_line', { series: 1, points: [1], to: 2 }], ['move_to_line', { series: 1, points: [1], to: 1 }], ['move_to_line', { series: 1, points: [], to: 2 }], ['move_to_line', { series: 1, points: [2] }],
      ['set_level', { series: 1, level: 5 }], ['use_label_read', { series: 1 }],
      ['add_series', { name: ' Blend B ' }], ['add_series', { name: 'Blend B' }], ['add_series', {}], ['rename_series', { series: 1, name: 'Blend A' }], ['rename_series', { series: 1, name: 'Blend A ' }],
      ['rename_series', { series: 1, name: 'Blend B' }], ['rename_series', { series: 1, name: ' ' }],
      ['place_guide_points', { series: 'Blend B', points: [{ x: 150, y: 220 }, { x: 250, y: 180 }, { x: 350, y: 120 }] }], ['list_points', { series: 'Blend B', count: 3 }], ['move_point', { series: 'Blend B', point: 2, to: { x: 160, y: 200 } }],
      ['remove_series', { series: [1, 2, 1] }], ['remove_series', { series: [1, 9] }], ['undo', {}], ['remove_series', { series: 2 }],
      ['export', { format: 'xlsx' }], ['export', { format: 'csv' }], ['export', { format: 'json', series: 1 }], ['export', { format: 'tsv', series: 1 }], ['export', { format: 'csv', save_as: '' }], ['export', { format: 'csv', save_as: 4 }],
      ['find_lines', { colour: 'red' }], ['find_lines', { at: { x: 900, y: 1 } }], ['find_lines', {}], ['find_lines', { colour: '#ff0000', this_line_only: true }], ['mask_area', {}], ['colour_trace', { colour: 'red' }],
      ['fill_region', { series: 1 }], ['calibrate', {}], ['detect_axes', {}], ['use_category_names', {}].slice(0, 2) as [string, Record<string, unknown>],
    ].filter(([n]) => n !== 'use_category_names') as Run['calls'],
  },
  analysis: {
    config: 'xy', clicks: XY, lines: [[[120, 200], [160, 190], [200, 175], [240, 150], [280, 120]]], calls: [
      ['curve_fit', { series: 1, model: 'polynomial', degree: 1 }], ['curve_fit', { series: 1, model: 'polynomial', degree: 2, x_min: 1, x_max: 5 }], ['curve_fit', { series: 1, model: 'polynomial' }],
      ['curve_fit', { series: 1, model: 'polynomial', degree: 0 }], ['curve_fit', { series: 1, model: 'polynomial', degree: 1.5 }], ['curve_fit', { series: 1, model: 'polynomial', degree: 10 }], ['curve_fit', { series: 1, model: 'spline' }],
      ['curve_fit', { series: 1, model: 'exponential', degree: 99 }], ['curve_fit', { series: 1, model: 'polynomial', x_min: 1 }], ['curve_fit', { series: 1, model: 'polynomial', degree: 9 }], ['curve_fit', { model: 'polynomial' }],
      ['geometry', { series: 1 }], ['geometry', { series: 1, closed: true }], ['list_points', { series: 1, count: 1 }], ['clear_geometry', { series: 1 }], ['clear_curve_fit', { series: 1 }], ['undo', {}], ['list_points', { series: 1, count: 1 }],
      ['add_series', { name: 'Empty' }], ['curve_fit', { series: 2, model: 'polynomial' }], ['geometry', { series: 2 }],
    ],
  },
  contour: {
    config: 'contour', clicks: XY, lines: two, calls: [
      ['set_level', { series: 1, level: 0.5 }], ['set_level', { series: 1, level: 0.5 }], ['set_level', { series: 1 }], ['set_level', { series: 1, level: null }], ['set_level', { series: 1, level: null }], ['use_label_read', { series: 1 }],
      ['use_label_read', { series: [1, 5] }], ['curve_fit', { series: 1, model: 'polynomial' }], ['geometry', { series: 1 }], ['place_points', { series: 1, points: [{ x: 300, y: 190 }] }], ['list_points', { series: 2 }],
    ],
  },
  categorical: {
    config: 'categorical', clicks: [], calls: [['place_points', { series: 1, points: [{ x: 1, y: 1 }] }], ['find_lines', { colour: '#000000' }]],
  },
};

const pointing: [string, unknown][] = [
  ['good', { marks: [{ at: { x: 10.4, y: 20.6 }, say: ' here ' }, { region: { x: 1.2, y: 2, width: 30, height: 40.7 }, say: 'this box' }, { point: { series: 1, point: 2 }, say: 'that point' }] }],
  ['none', {}], ['empty', { marks: [] }], ['ten', { marks: Array.from({ length: 10 }, () => ({ at: { x: 1, y: 1 }, say: 'x' })) }], ['mute', { marks: [{ at: { x: 1, y: 1 } }] }],
  ['both', { marks: [{ at: { x: 1, y: 1 }, region: { x: 1, y: 1, width: 1, height: 1 }, say: 'x' }] }], ['outside', { marks: [{ at: { x: 1, y: 1 }, say: 'x' }, { at: { x: 501, y: 1 }, say: 'x' }] }],
  ['no-point', { marks: [{ point: { series: 1, point: 99 }, say: 'x' }] }], ['no-series', { marks: [{ point: { series: 9, point: 1 }, say: 'x' }] }], ['point-and-at', { marks: [{ point: { series: 1, point: 1 }, at: { x: 1, y: 1 }, say: 'x' }] }],
];

test('app_agent_doing', async () => {
  const g = new Golden('app_agent_doing');
  for (const [name, r] of Object.entries(runs)) {
    const s = start(r);
    const h = host(s);
    const answers: unknown[] = [];
    for (const [tool, args] of r.calls) {
      const a = await doAgentTool(tool, args, h);
      answers.push({ refused: a?.isError === true, content: (a?.content ?? []).map((c) => (c.type === 'text' ? c.text : '[picture]')) });
    }
    const points = s.getDatasets().map((d) => d.getAllPixels().map((p) => [p.x, p.y]));
    g.add('run', { name, ...r }, () => ({ answers, points }));
  }
  const s = start(runs['lines']!);
  const h = host(s);
  for (const [name, args] of pointing) {
    g.add('point_out', { name, args }, () => {
      const r = readMarks(args as never, { width: W, height: H }, markPointResolver(h));
      return 'error' in r ? { error: r.error } : { text: pointOutResult(r.marks), strip: stripMarksText(r.marks) };
    });
  }
  for (const [w, hh, region, zoom] of [
    [500, 300, undefined, undefined], [4000, 300, undefined, undefined], [500, 300, { x: 10.5, y: 20.2, width: 50, height: 40 }, 4], [500, 300, { x: -10, y: -20, width: 50, height: 40 }, undefined],
    [500, 300, { x: 600, y: 20, width: 50, height: 40 }, undefined], [500, 300, undefined, 40], [500, 300, undefined, 0.1], [30, 20, undefined, undefined], [500, 300, { x: 1, y: 1, width: 1000, height: 1000 }, 2],
  ] as const) {
    g.add('plan', [w, hh, region ?? null, zoom ?? null], () => planView({ imageWidth: w, imageHeight: hh, ...(region ? { region } : {}), ...(zoom !== undefined ? { zoom } : {}) }));
  }
  const rich: AgentStateInput = {
    ...h.getState(),
    figure: { fileName: 'paper.pdf', width: 900, height: 700, page: { page: 2, count: 5 } },
    captured: true,
    figureKind: 'This figure is a picture.',
    calibratedBy: 'agent',
    places: [{ kind: 'bridge', at: [10.4, 20.6], text: 'A gap was bridged.' }] as never,
    working: 'Working mode: automatic.',
    measurements: [{ kind: 'distance', value: '300 px', note: 'set a scale for real units' }, { kind: 'slope', value: 'slope 2' }],
    measureScale: '1 px = 0.1 mm',
    calibration: [{ label: 'X1', px: 100.04, py: 250, values: [{ label: 'X1', value: '0' }] }, { label: 'Y2', px: 100, py: 100, values: [] }],
    screenTools: [{ name: 'Pan', greyed: null }, { name: 'Data extraction', greyed: null, choices: ['Place points'], greyedChoices: [{ name: 'Find lines', reason: 'no.' }] }, { name: 'Curve Fit', greyed: 'Curve Fit (8)' }],
    dataArea: { x: 1, y: 2, width: 30, height: 40 },
    legend: { x: 5, y: 6, width: 7, height: 8 },
    categoryNamesOffered: ['A', 'B'],
    marks: { count: 2, up: true },
  };
  const state = (name: string, st: AgentStateInput) => g.add('state', name, () => describeState(st));
  state('rich', rich);
  state('marks-down', { ...rich, marks: { count: 1, up: false }, challenge: true, legend: null, dataArea: null, categoryNamesOffered: null, calibratedBy: 'user', measurements: [], measureScale: null, places: [] });
  state('uncaptured', { ...rich, captured: false, calibrated: false, calibration: [], step: { index: 0, count: 4, label: 'X1' }, series: [], marks: null });
  state('walking', { ...rich, calibrated: false, step: { index: 1, count: 4, label: 'X2' }, marks: null, legend: null, dataArea: null, graphTypes: [{ id: 'xy', label: 'XY', suggested: true }] });
  state('nothing', { ...rich, figure: null, captured: false, calibrated: false, calibration: [], screenTools: [], marks: null, working: null, figureKind: null });
  g.write();
});
