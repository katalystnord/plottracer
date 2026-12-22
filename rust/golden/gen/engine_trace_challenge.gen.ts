import { test } from 'vitest';
import {
  anchorList, calibrationInputsFromAnchors, challengeRevealFor, DEFAULT_GRADE_PLAN, derivedTupleItems, drawGradedRounds, drawRounds, pieRevealRays,
  roundsPerGame, scoreCompletedRound, seededRng, singleAnchor, spiderAxisRanges, spiderPointAt, spiderUserPoints, truthAxisRanges, truthBarValues,
  truthBoxValues, truthHistogramPoints, truthPieValues, truthSeriesPoints, truthSpiderPoints, truthValueRange, valueToPy,
  type ChallengeExample, type ChallengeFamily, type ChallengeGrade, type ChallengeScoredTupleRow, type ChallengeSessionReader, type ChallengeTruth,
} from '../../../engine/traceChallenge';
import { CHALLENGE_META } from '../../../ui/src/challengeExamples';
import { Golden, rng } from './_golden';

const FAMILIES: ChallengeFamily[] = ['curve', 'scatter', 'histogram', 'bar', 'box', 'spider', 'pie'];

/** What the session's four reads return, as data. */
interface Reads {
  datasets: (number[] | null)[][];
  bins: ([number, number, number] | null)[];
  spider: (number | null)[] | null;
  rows: ChallengeScoredTupleRow[];
}
const readerOf = (r: Reads): ChallengeSessionReader => ({
  getAllDatasetsData: () => r.datasets.map((ds) => ({ points: ds.map((data) => ({ data })) })),
  getHistogramBins: () => r.bins.map((b) => (b ? { binStart: b[0], binEnd: b[1], value: b[2] } : null)),
  getSpiderTable: () => ({ columns: r.spider ? [{ values: r.spider }] : [] }),
  getTupleRows: () => r.rows,
});

test('golden: engine/traceChallenge', () => {
  const g = new Golden('engine_trace_challenge');
  const r = rng(101);
  const truths: ChallengeTruth[] = [];
  const ref = (t: ChallengeTruth) => {
    let id = truths.indexOf(t);
    if (id < 0) {
      id = truths.length;
      truths.push(t);
      g.add('truth', [id, t], () => t.series.length);
    }
    return { truthRef: id };
  };
  const ex = (family: ChallengeFamily, truth: ChallengeTruth): ChallengeExample => ({ id: 'x', name: 'x', family, grade: 'easy', instruction: '', truth, axesConfigId: 'xy', imageSrc: '' });
  const affine = [1.7, 0.1, -0.05, -2.3, 40, 500];
  const xy = { dataToPixel: (x: number, y: number) => ({ x: affine[0]! * x + affine[1]! * y + affine[4]!, y: affine[2]! * x + affine[3]! * y + affine[5]! }) };

  /** Reads made from the truth: exact, nudged, partial, with strays, empty. */
  const readsFor = (truth: ChallengeTruth, how: number): Reads => {
    const nudge = (v: number) => (how === 1 ? v * (1 + (r() - 0.5) * 0.1) : v);
    const keep = () => how !== 2 || r() < 0.6;
    const s0 = truth.series[0]?.points ?? [];
    const num = (v: unknown) => Number(v);
    const datasets = truth.series.map((s) => s.points.filter(keep).map((p) => (r() < 0.05 ? null : [nudge(num(p.x)), nudge(num(p.y))])));
    if (how === 4) datasets.push([[1, 2], [3, 4]], []);
    const bins = s0.filter(keep).map((p): [number, number, number] | null => (r() < 0.05 ? null : [num(p.binStart), num(p.binEnd), nudge(num(p.value))]));
    const spider = s0.map((p) => (keep() ? nudge(num(p.value)) : r() < 0.5 ? null : NaN));
    const rows: ChallengeScoredTupleRow[] = s0.filter(keep).map((p, i) => {
      const five = ['min', 'q1', 'median', 'q3', 'max'].map((k) => nudge(num(p[k])));
      const px = 100 + 40 * (how === 4 ? s0.length - i : i);
      return {
        points: five.map((v, k) => (how === 2 && r() < 0.1 ? null : { px: px + k * 0.5, data: r() < 0.03 ? null : [v] })),
        derived: r() < 0.05 ? null : nudge(num(p.value)),
      };
    });
    if (how === 5) return { datasets: [], bins: [], spider: null, rows: [] };
    return { datasets, bins, spider, rows };
  };

  const pool = Object.values(CHALLENGE_META);
  // degenerate truths: a pie with total 0, a flat axis, a spider with no spokes, an empty series
  const base = pool[0]!.truth;
  const extra: ChallengeTruth[] = [
    { ...base, axes: { x: { label: 'x', min: 3, max: 3 }, y: { label: 'y', min: 5, max: 5 } } },
    { ...base, axes: undefined, total: 0 },
    { ...base, axes: { y: { label: 'y', min: 0, max: 10 } } },
    { ...pool.find((m) => m.family === 'spider')!.truth, spokes: undefined },
    { ...base, series: [] },
    { ...base, axes: { x: { label: 'x', min: NaN, max: 1 }, y: { label: 'y', min: 0, max: NaN } } },
  ];
  const all: { family: ChallengeFamily; truth: ChallengeTruth }[] = [...pool.map((m) => ({ family: m.family, truth: m.truth })), ...extra.map((t) => ({ family: 'curve' as const, truth: t }))];

  for (const { family, truth } of all) {
    const t = ref(truth);
    const one = (fn: string, f: () => unknown) => g.add(fn, [t], f);
    one('truthValueRange', () => truthValueRange(truth));
    one('truthAxisRanges', () => truthAxisRanges(truth));
    one('truthSeriesPoints', () => truthSeriesPoints(truth));
    one('truthHistogramPoints', () => truthHistogramPoints(truth));
    one('truthBarValues', () => truthBarValues(truth));
    one('truthBoxValues', () => truthBoxValues(truth));
    one('truthSpiderPoints', () => truthSpiderPoints(truth));
    one('spiderAxisRanges', () => spiderAxisRanges(truth));
    one('truthPieValues', () => truthPieValues(truth));
    one('calibrationInputsFromAnchors', () => calibrationInputsFromAnchors(truth.calibration));
    one('pieRevealRays', () => pieRevealRays(truth.calibration.slices ?? []));
    for (const key of [...Object.keys(truth.calibration.anchors), 'missing']) {
      g.add('singleAnchor', [t, key], () => singleAnchor(truth.calibration, key));
      g.add('anchorList', [t, key], () => anchorList(truth.calibration, key));
    }
    for (const v of [0, 1, -3.5, 47, 1e6]) g.add('valueToPy', [t, v], () => valueToPy(truth.calibration, v));
    for (const i of [0, 1, 2, 5, 9]) g.add('spiderPointAt', [t, i, 3.25 * i], () => spiderPointAt(truth.calibration, truth, i, 3.25 * i));
    for (const f of FAMILIES) {
      g.add('challengeRevealFor', [t, f, affine], () => challengeRevealFor(ex(f, truth), xy));
      g.add('challengeRevealFor', [t, f, null], () => challengeRevealFor(ex(f, truth), null));
    }
    for (const f of new Set<ChallengeFamily>([family, ...FAMILIES])) {
      for (const how of [0, 1, 2, 4, 5]) {
        const reads = readsFor(truth, how);
        const secs = Math.round(r() * 1000) / 10;
        g.add('scoreCompletedRound', [reads, f, t, secs], () => scoreCompletedRound(readerOf(reads), ex(f, truth), secs));
      }
    }
    const values = (truth.series[0]?.points ?? []).map((p) => (r() < 0.2 ? null : r() < 0.1 ? Infinity : Number(p.value) * (0.9 + 0.2 * r())));
    g.add('spiderUserPoints', [values, t], () => spiderUserPoints(values, truth));
  }
  // derivedTupleItems on seeded rows
  for (let c = 0; c < 80; c++) {
    const rows: ChallengeScoredTupleRow[] = Array.from({ length: Math.floor(r() * 7) }, () => ({
      points: Array.from({ length: 1 + Math.floor(r() * 3) }, () => (r() < 0.2 ? null : { px: Math.round(r() * 500) })),
      derived: r() < 0.15 ? null : r() < 0.05 ? NaN : Math.round(r() * 1000) / 10,
    }));
    for (const order of ['left-to-right', 'capture'] as const) g.add('derivedTupleItems', [rows, order], () => derivedTupleItems(rows, order));
  }
  // the draw: seeded games over the real pool and over made-up pools and plans
  const grades = pool.map((m) => m.grade);
  for (const seed of [1, 2, 42, 2026, 123456789, 0, 7.5]) {
    const s1 = seededRng(seed);
    g.add('seededRng', [seed, 12], () => Array.from({ length: 12 }, () => s1()));
    g.add('drawGradedRounds', [grades, DEFAULT_GRADE_PLAN, seed], () => drawGradedRounds(grades.map((_, i) => i), (i) => grades[i]!, DEFAULT_GRADE_PLAN, seededRng(seed)));
  }
  for (let c = 0; c < 60; c++) {
    const n = Math.floor(r() * 10);
    const gs: ChallengeGrade[] = Array.from({ length: n }, () => (['easy', 'medium', 'hard'] as const)[Math.floor(r() * 3)]!);
    const plan = { easy: Math.floor(r() * 4), medium: Math.floor(r() * 3), hard: c % 9 === 0 ? -1 : Math.floor(r() * 3) };
    const seed = Math.floor(r() * 1e6);
    g.add('drawGradedRounds', [gs, plan, seed], () => drawGradedRounds(gs.map((_, i) => i), (i) => gs[i]!, plan, seededRng(seed)));
    const target = c % 7 === 0 ? -2 : c % 11 === 0 ? 2.5 : Math.floor(r() * 12);
    g.add('drawRounds', [n, target, seed], () => drawRounds(Array.from({ length: n }, (_, i) => i), target, seededRng(seed)));
    g.add('roundsPerGame', [plan], () => roundsPerGame(plan));
  }
  g.add('roundsPerGame', [DEFAULT_GRADE_PLAN], () => roundsPerGame(DEFAULT_GRADE_PLAN));
  g.write();
});
