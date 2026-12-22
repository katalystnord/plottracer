import { test } from 'vitest';
import { Dataset } from '../../../core/dataset';
import { clearErrorRelationsTo, errorSeriesFor, getErrorRelation, hasErrorSeries, resolveErrorTarget, retargetErrorRelations } from '../../../engine/errorRelation';
import { Golden, rng } from './_golden';

const rt = (v: unknown) => JSON.parse(JSON.stringify(v));

test('golden: engine/error_relation', () => {
  const g = new Golden('engine_error_relation');
  const r = rng(205);
  const pick = <T,>(xs: T[]): T => xs[Math.floor(r() * xs.length)]!;
  const names = ['A', 'B', ' A ', 'C', 'Series 1', '', '  '];
  const roles: unknown[] = ['upper', 'lower', 'left', 'right', 'Upper', 'up', null, 3];
  const relation = (): unknown => {
    const x = r();
    if (x < 0.25) return undefined;
    if (x < 0.3) return pick([null, 'upper', 5, ['upper', 'A']]);
    const o: Record<string, unknown> = {};
    const role = pick(roles), of = r() < 0.85 ? pick(names) : pick([null, 4, undefined]);
    if (role !== undefined) o.role = role;
    if (of !== undefined) o.of = of;
    return o;
  };
  const build = (specs: { name: string; meta: Record<string, unknown> }[]) =>
    specs.map((s) => { const d = new Dataset(); d.name = s.name; d.setMetadata(s.meta); return d; });
  const state = (ds: Dataset[]) => ds.map((d) => ({ name: d.name, meta: d.getMetadata(), relation: getErrorRelation(d) }));
  for (let i = 0; i < 250; i++) {
    const specs = Array.from({ length: 1 + Math.floor(r() * 4) }, () => {
      const rel = relation();
      return { name: pick(names), meta: rt(rel === undefined ? { other: 1 } : { errorRelation: rel, other: 1 }) };
    });
    const target = pick(names);
    g.add('getErrorRelation', [specs[0]], () => getErrorRelation(build(specs.slice(0, 1))[0]!));
    g.add('hasErrorSeries', [specs, target], () => hasErrorSeries(build(specs), target));
    g.add('errorSeriesFor', [specs, target], () => {
      const ds = build(specs);
      return errorSeriesFor(ds, target).map((f) => ({ index: ds.indexOf(f.dataset), role: f.role }));
    });
    const to = pick(names);
    g.add('retargetErrorRelations', [specs, target, to], () => { const ds = build(specs); retargetErrorRelations(ds, target, to); return state(ds); });
    g.add('clearErrorRelationsTo', [specs, target], () => { const ds = build(specs); clearErrorRelationsTo(ds, target); return state(ds); });
  }
  for (let i = 0; i < 100; i++) {
    const infos = Array.from({ length: Math.floor(r() * 4) }, (_, k) => ({ index: k * 2 + Math.floor(r() * 2), name: pick(names) }));
    const target = r() < 0.2 ? null : pick(names);
    const active = Math.floor(r() * 5);
    g.add('resolveErrorTarget', [infos, target, active], () => resolveErrorTarget(infos, target, active));
  }
  g.write();
});
