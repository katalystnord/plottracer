/*
 * Black-box comparison for the clean-room rewrite (docs/cleanroom/README.md, step 3).
 *
 * Loads two compiled builds of the pure modules (harness/build-engine.sh in plottracer-benchmarks makes one
 * from any checkout), feeds both the same seeded random inputs through the public interface only, and reports
 * every disagreement. Neither side's source is read: this compares outputs, which copies nothing.
 *
 * Usage: node tools/cleanroom-compare.cjs <old-build-dir> <new-build-dir> [cases-per-unit]
 * Run it under more than one time zone (TZ=UTC, TZ=Europe/Stockholm): dates and the chart recorder depend on it.
 */
'use strict';
const path = require('path');
const { pathToFileURL } = require('url');

const [oldDir, newDir, casesArg] = process.argv.slice(2);
const CASES = Number(casesArg || 2000);

// Seeded generator (mulberry32), so a disagreement can be reproduced from the seed and case number.
function rng(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function same(a, b, tol = 1e-9) {
  if (typeof a === 'number' && typeof b === 'number') {
    if (Number.isNaN(a) && Number.isNaN(b)) return true;
    if (a === b) return true;
    return Math.abs(a - b) <= tol * Math.max(1, Math.abs(a), Math.abs(b));
  }
  if (a instanceof Uint8Array || a instanceof Uint8ClampedArray || a instanceof Int32Array) {
    if (!(b && b.length === a.length)) return false;
    for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
    return true;
  }
  if (Array.isArray(a)) return Array.isArray(b) && a.length === b.length && a.every((v, i) => same(v, b[i], tol));
  if (a && typeof a === 'object') {
    if (!b || typeof b !== 'object') return false;
    const ka = Object.keys(a).filter((k) => a[k] !== undefined).sort();
    const kb = Object.keys(b).filter((k) => b[k] !== undefined).sort();
    return same(ka, kb) && ka.every((k) => same(a[k], b[k], tol));
  }
  return a === b;
}

/** Run fn on both sides; an exception is an outcome too (its class, not its message, is compared). */
function both(fnOld, fnNew) {
  const run = (f) => {
    try {
      return { ok: true, v: f() };
    } catch (e) {
      return { ok: false, v: e && e.constructor ? e.constructor.name : String(e) };
    }
  };
  return [run(fnOld), run(fnNew)];
}

const report = {};
function record(unit, label, o, n, input) {
  const r = (report[unit] ||= { cases: 0, differ: 0, examples: [] });
  r.cases++;
  if (o.ok === n.ok && same(o.v, n.v)) return;
  r.differ++;
  if (r.examples.length < Number(process.env.EXAMPLES || 6)) r.examples.push({ label, input, old: o, new: n });
}

async function load(dir, mod) {
  return import(pathToFileURL(path.resolve(dir, mod)).href);
}

const pick = (r, xs) => xs[Math.floor(r() * xs.length)];
const num = (r, lo, hi) => lo + r() * (hi - lo);
const int = (r, lo, hi) => Math.floor(num(r, lo, hi + 1));

async function main() {
  const O = {};
  const N = {};
  for (const m of [
    'core/mathFunctions.js',
    'core/color.js',
    'core/dateConversion.js',
    'core/inputParser.js',
    'core/calibration.js',
    'algorithms/colorFilter.js',
    'algorithms/blobDetect.js',
    'algorithms/segmentFill.js',
    'core/axes/xy.js',
    'core/axes/bar.js',
    'core/axes/polar.js',
    'core/axes/ternary.js',
    'core/axes/map.js',
    'core/axes/image.js',
    'core/axes/circularChartRecorder.js',
  ]) {
    O[m] = await load(oldDir, m);
    N[m] = await load(newDir, m);
  }

  // mathFunctions
  {
    const r = rng(1);
    const o = O['core/mathFunctions.js'];
    const n = N['core/mathFunctions.js'];
    for (let i = 0; i < CASES; i++) {
      const y = pick(r, [0, -0, num(r, -5, 5)]);
      const x = pick(r, [0, -0, num(r, -5, 5)]);
      const [a, b] = both(() => o.taninverse(y, x), () => n.taninverse(y, x));
      // Signed zero matters here (a polar test depends on it), so compare with Object.is as well.
      record('taninverse', `(${Object.is(y, -0) ? '-0' : y}, ${Object.is(x, -0) ? '-0' : x})`, a, b.ok && a.ok && !Object.is(a.v, b.v) && a.v === 0 ? { ok: true, v: 'signed zero differs' } : b, [y, x]);
      const m = [num(r, -3, 3), num(r, -3, 3), num(r, -3, 3), num(r, -3, 3)];
      const v = [num(r, -3, 3), num(r, -3, 3)];
      for (const f of ['det2x2', 'inv2x2']) record('mat.' + f, f, ...both(() => o.mat[f](m), () => n.mat[f](m)), m);
      record('mat.mult2x2', 'mult', ...both(() => o.mat.mult2x2(m, [...m].reverse()), () => n.mat.mult2x2(m, [...m].reverse())), m);
      record('mat.mult2x2Vec', 'mv', ...both(() => o.mat.mult2x2Vec(m, v), () => n.mat.mult2x2Vec(m, v)), [m, v]);
      record('mat.multVec2x2', 'vm', ...both(() => o.mat.multVec2x2(v, m), () => n.mat.multVec2x2(v, m)), [m, v]);
      const p = [num(r, -100, 100), num(r, -100, 100), num(r, -100, 100), num(r, -100, 100)];
      record('dist2d', 'd', ...both(() => o.dist2d(...p), () => n.dist2d(...p)), p);
      record('sqDist2d', 'd2', ...both(() => o.sqDist2d(...p), () => n.sqDist2d(...p)), p);
      record('sineBetween', 's', ...both(() => o.sineBetween(...p), () => n.sineBetween(...p)), p);
      const ang = pick(r, [num(r, -1000, 1000), -1e-15, 360, -360, 0, 720.5]);
      record('normalizeAngleDeg', String(ang), ...both(() => o.normalizeAngleDeg(ang), () => n.normalizeAngleDeg(ang)), ang);
      const tri = [0, 1, 2].map(() => [num(r, -50, 50), num(r, -50, 50)]);
      record('getCircleFrom3Pts', 'c3', ...both(() => o.getCircleFrom3Pts(tri), () => n.getCircleFrom3Pts(tri)), tri);
      const cx = num(r, -50, 50);
      const cy = num(r, -50, 50);
      const rad = num(r, 1, 80);
      const k = int(r, 0, 12);
      const ring = Array.from({ length: k }, () => {
        const t = num(r, 0, 2 * Math.PI);
        const e = num(r, -0.5, 0.5);
        return [cx + (rad + e) * Math.cos(t), cy + (rad + e) * Math.sin(t)];
      });
      record('fitCircle', 'fc', ...both(() => o.fitCircle(ring), () => n.fitCircle(ring)), ring.length);
      const circle = { x0: cx, y0: cy, radius: rad };
      record('circleFitResidual', 'res', ...both(() => o.circleFitResidual(ring, circle), () => n.circleFitResidual(ring, circle)), k);
      const ea = num(r, 5, 60);
      const eb = num(r, 5, 60);
      const rot = num(r, 0, Math.PI);
      const ell = Array.from({ length: int(r, 0, 14) }, () => {
        const t = num(r, 0, 2 * Math.PI);
        const u = ea * Math.cos(t);
        const w = eb * Math.sin(t);
        return [cx + u * Math.cos(rot) - w * Math.sin(rot), cy + u * Math.sin(rot) + w * Math.cos(rot)];
      });
      // The direction of an axis vector is free (differences.md, "Left open"): compare up to sign.
      const canon = (e) =>
        e && {
          x0: e.x0,
          y0: e.y0,
          a: [Math.abs(e.ax), Math.abs(e.ay), Math.sign(e.ax * e.ay)],
          b: [Math.abs(e.bx), Math.abs(e.by), Math.sign(e.bx * e.by)],
        };
      const [eo, en] = both(() => canon(o.fitEllipse(ell)), () => canon(n.fitEllipse(ell)));
      record('fitEllipse', 'fe', eo, en, ell.length);
    }
  }

  // color
  {
    const r = rng(2);
    const o = O['core/color.js'];
    const n = N['core/color.js'];
    for (let i = 0; i < CASES; i++) {
      const args = Array.from({ length: int(r, 0, 4) }, () => pick(r, [int(r, 0, 255), num(r, -10, 300)]));
      const co = () => new o.Color(...args);
      const cn = () => new n.Color(...args);
      for (const f of ['toRGBString', 'toRGBAString', 'serialize', 'getRGB']) record('Color.' + f, f, ...both(() => co()[f](), () => cn()[f]()), args);
      const data = [int(r, 0, 255), int(r, 0, 255), int(r, 0, 255), int(r, 0, 255)];
      record('Color.deserialize', 'des', ...both(() => { const c = co(); c.deserialize(data); return c.serialize(); }, () => { const c = cn(); c.deserialize(data); return c.serialize(); }), data);
    }
  }

  // dateConversion and InputParser
  {
    const r = rng(3);
    const o = O['core/dateConversion.js'];
    const n = N['core/dateConversion.js'];
    const po = O['core/inputParser.js'];
    const pn = N['core/inputParser.js'];
    const two = (x) => String(x).padStart(2, '0');
    const dateText = () => {
      const y = pick(r, [int(r, 1, 3000), int(r, 1900, 2100), int(r, -50, 0)]);
      const mo = pick(r, [int(r, 1, 12), int(r, 0, 14)]);
      const d = pick(r, [int(r, 1, 28), int(r, 0, 32)]);
      const t = pick(r, ['', ` ${two(int(r, 0, 23))}:${two(int(r, 0, 59))}:${two(int(r, 0, 59))}.${pick(r, ['001', '5', '999', '0005', String(int(r, 0, 999))])}`, ` ${two(int(r, 0, 25))}:${two(int(r, 0, 61))}`, ` ${two(int(r, 0, 23))}:${two(int(r, 0, 59))}:${two(int(r, 0, 59))}`, `${int(r, 0, 23)}:${two(int(r, 0, 59))}`]);
      const sep = pick(r, ['/', '/', '-', '.']);
      return pick(r, [`${y}${sep}${mo}${sep}${d}${t}`, `${y}${sep}${mo}`, t.trim(), `${y}`, ` ${y}/${mo}/${d}`, `${y}/${mo}/${d}/`, 'abc', '', `${mo}/${d}/${y}`]);
    };
    const formats = ['yyyy/mm/dd', 'mm/dd/yyyy', 'dd/mm/yyyy', 'yyyy/mm/dd hh:ii', 'yyyy/mm/dd hh:ii:ss', 'hh:ii:ss', 'mmm dd, yyyy', 'mmmm yyyy', 'yyyy', 'YYYY/MM/DD', 'hh:ii:ss.sss', 'yy/m/d', 'dd mmm yy', 'ss'];
    for (let i = 0; i < CASES; i++) {
      const s = dateText();
      record('dateConversion.parse', s, ...both(() => o.parse(s), () => n.parse(s)), s);
      record('dateConversion.getFormatString', s, ...both(() => o.getFormatString(s), () => n.getFormatString(s)), s);
      const nonString = pick(r, [int(r, -5, 5), num(r, 0, 3000), null, undefined, true]);
      record('dateConversion.parse(non-string)', String(nonString), ...both(() => o.parse(nonString), () => n.parse(nonString)), nonString);
      // Date numbers are milliseconds since 1970: cover 1906 to 2096, whole seconds, and odd milliseconds.
      const dn = pick(r, [num(r, -2e12, 4e12), int(r, -2e9, 4e9) * 1000, int(r, -2e9, 4e9) * 1000 + int(r, 0, 999), 0]);
      const f = pick(r, formats);
      record('dateConversion.formatDateNumber', `${dn} ${f}`, ...both(() => o.formatDateNumber(dn, f), () => n.formatDateNumber(dn, f)), [dn, f]);
      const inp = pick(r, [s, `[${s},${dateText()}]`, String(num(r, -1e6, 1e6)), `[${int(r, 0, 9)},${int(r, 0, 9)}]`, `${num(r, 0, 9).toExponential(3)}`, ' 12 ', '1,5', '[1,2],[3]', ']1,2[', '[]', '[a/b]', '', '-', '1e', '0x10', true, 5, null]);
      record('InputParser.parse', String(inp), ...both(
        () => { const p = new po.InputParser(); const v = p.parse(inp); return [v, p.isValid, p.isDate, p.formatting, p.isArray]; },
        () => { const p = new pn.InputParser(); const v = p.parse(inp); return [v, p.isValid, p.isDate, p.formatting, p.isArray]; },
      ), inp);
    }
  }

  // Calibration
  {
    const r = rng(4);
    const o = O['core/calibration.js'];
    const n = N['core/calibration.js'];
    for (let i = 0; i < CASES / 4; i++) {
      const ops = [];
      for (let k = 0; k < int(r, 1, 14); k++) {
        const op = pick(r, ['add', 'add', 'add', 'move', 'set', 'select', 'selectNearest', 'unselect', 'nearest']);
        ops.push([op, int(r, -1, 5), num(r, 0, 200), num(r, 0, 200), pick(r, [int(r, 0, 9), '3', '2024/01/01', '']), pick(r, [undefined, 1, 5, 50])]);
      }
      const dim = pick(r, [undefined, 2, 3]);
      const run = (M) => () => {
        const c = new M.Calibration(dim);
        const log = [];
        for (const [op, idx, x, y, v, th] of ops) {
          if (op === 'add') c.addPoint(x, y, v, v, v);
          else if (op === 'move') c.changePointPx(idx, x, y);
          else if (op === 'set') c.setDataAt(idx, v, v);
          else if (op === 'select') c.selectPoint(idx);
          else if (op === 'selectNearest') c.selectNearestPoint(x, y, th);
          else if (op === 'unselect') c.unselectAll();
          else log.push(c.findNearestPoint(x, y, th));
        }
        const pts = Array.from({ length: c.getCount() + 1 }, (_, j) => c.getPoint(j));
        return [log, c.getCount(), c.getDimensions(), pts, c.getSelectedPoints(), pts.map((_, j) => c.isPointSelected(j))];
      };
      record('Calibration', 'ops', ...both(run(o), run(n)), { dim, ops });
    }
  }

  // colorFilter and blobDetect
  {
    const r = rng(5);
    const cf = [O['algorithms/colorFilter.js'], N['algorithms/colorFilter.js']];
    const bd = [O['algorithms/blobDetect.js'], N['algorithms/blobDetect.js']];
    for (let i = 0; i < CASES / 8; i++) {
      const w = int(r, 1, 40);
      const h = int(r, 1, 40);
      const src = new Uint8ClampedArray(w * h * 4);
      const palette = [[255, 255, 255], [0, 0, 0], [200, 30, 30], [30, 30, 200], [int(r, 0, 255), int(r, 0, 255), int(r, 0, 255)]];
      for (let p = 0; p < w * h; p++) {
        const c = pick(r, palette);
        src.set([c[0] + int(r, -8, 8), c[1], c[2], 255], p * 4);
      }
      const target = pick(r, palette);
      const tol = pick(r, [0, 10, 60, 120, num(r, 0, 200)]);
      const mode = pick(r, [undefined, 'foreground', 'background']);
      const region = pick(r, [undefined, { x: int(r, -3, w), y: int(r, -3, h), width: int(r, 0, w + 3), height: int(r, 0, h + 3) }]);
      const [a, b] = both(() => cf[0].colorFilter(src, w, h, target, tol, mode, region), () => cf[1].colorFilter(src, w, h, target, tol, mode, region));
      record('colorFilter', 'cf', a, b, { w, h, target, tol, mode, region });
      if (a.ok) {
        const rgba = [int(r, 0, 255), int(r, 0, 255), int(r, 0, 255), 255];
        record('maskToRGBA', 'm2r', ...both(() => cf[0].maskToRGBA(a.v.mask, w, h, rgba), () => cf[1].maskToRGBA(a.v.mask, w, h, rgba)), { w, h });
        const opts = pick(r, [undefined, { trackMembership: true }, { minDiameter: num(r, 0, 4), maxDiameter: num(r, 2, 30), trackMembership: true }]);
        // Member order is free (differences.md, "Left open"): compare the members as a sorted set.
        const norm = (bl) => bl.map((x) => ({ ...x, members: x.members ? Array.from(x.members).sort((p, q) => p - q) : undefined }));
        const [bo, bn] = both(() => norm(bd[0].detectBlobs(a.v.mask, w, h, opts)), () => norm(bd[1].detectBlobs(a.v.mask, w, h, opts)));
        record('detectBlobs', 'db', bo, bn, { w, h, opts });
        if (bo.ok && opts && opts.trackMembership) {
          const blobsO = bd[0].detectBlobs(a.v.mask, w, h, opts);
          const blobsN = bd[1].detectBlobs(a.v.mask, w, h, opts);
          const mo = pick(r, [undefined, { radius: num(r, 1, 5) }, { keep: num(r, 0.2, 1), minDiameter: num(r, 0, 3) }]);
          for (let j = 0; j < Math.min(blobsO.length, blobsN.length); j++) {
            record('markerCentres', 'mc', ...both(() => bd[0].markerCentres(blobsO[j], w, mo), () => bd[1].markerCentres(blobsN[j], w, mo)), { w, h, j, mo });
          }
        }
      }
    }
  }

  // Connectivity sort (ties included: integer grids are where they happen)
  {
    const r = rng(6);
    const sf = [O['algorithms/segmentFill.js'], N['algorithms/segmentFill.js']];
    for (let i = 0; i < CASES / 2; i++) {
      const pts = Array.from({ length: int(r, 0, 40) }, () => (r() < 0.7 ? { x: int(r, 0, 12), y: int(r, 0, 12) } : { x: num(r, 0, 12), y: num(r, 0, 12) }));
      record('nearestNeighbourOrder', 'nn', ...both(() => sf[0].nearestNeighbourOrder(pts), () => sf[1].nearestNeighbourOrder(pts)), pts.length);
      record('orderByNearestNeighbour', 'obn', ...both(() => sf[0].orderByNearestNeighbour(pts), () => sf[1].orderByNearestNeighbour(pts)), pts.length);
    }
  }

  // Axes: random calibrations, then readings and every zero-argument getter.
  {
    const r = rng(7);
    const getters = (ax) => {
      const out = {};
      let proto = Object.getPrototypeOf(ax);
      for (const k of Object.getOwnPropertyNames(proto).sort()) {
        if (!/^(get|is)[A-Z]/.test(k) || typeof ax[k] !== 'function') continue;
        if (ax[k].length === 0) out[k] = ax[k]();
        else if (/^(isDate|getInitialDateFormat)$/.test(k)) out[k] = [ax[k](0), ax[k](1)];
      }
      return out;
    };
    const kinds = [
      { cls: 'XYAxes', mod: 'core/axes/xy.js', npts: 4, flags: () => [r() < 0.25, r() < 0.25, r() < 0.5] },
      { cls: 'BarAxes', mod: 'core/axes/bar.js', npts: pick(r, [2, 3]), flags: () => [r() < 0.25, r() < 0.3] },
      { cls: 'PolarAxes', mod: 'core/axes/polar.js', npts: 3, flags: () => [r() < 0.7, r() < 0.5, r() < 0.2, r() < 0.5] },
      { cls: 'TernaryAxes', mod: 'core/axes/ternary.js', npts: 3, flags: () => [r() < 0.5] },
      { cls: 'MapAxes', mod: 'core/axes/map.js', npts: 2, flags: () => [pick(r, [num(r, 1, 100), '10', 'x', 0]), pick(r, ['km', undefined]), pick(r, ['top-left', 'bottom-left', null, 'nowhere']), pick(r, [0, 480, int(r, 1, 900)])] },
      { cls: 'CircularChartRecorderAxes', mod: 'core/axes/circularChartRecorder.js', npts: 5, flags: () => [pick(r, ['2024/01/01 00:00', '12:00', '2023/06/15', '']), pick(r, ['week', 'day']), pick(r, ['clockwise', 'anticlockwise'])] },
      { cls: 'ImageAxes', mod: 'core/axes/image.js', npts: 0, flags: () => [] },
    ];
    const value = (k) => {
      if (k === 'XYAxes') return pick(r, [num(r, -100, 100), int(r, 1, 1000), pick(r, [1, 10, 100, -1, -10, -100, 0]), `${int(r, 1990, 2030)}/${int(r, 1, 12)}/${int(r, 1, 28)}`, String(int(r, 0, 50))]);
      if (k === 'CircularChartRecorderAxes') return num(r, 0, 100);
      return pick(r, [num(r, -100, 360), int(r, 0, 100), 0, 1, 10, 100, String(int(r, 1, 50))]);
    };
    for (let i = 0; i < CASES; i++) {
      const kind = pick(r, kinds);
      const pts = Array.from({ length: kind.npts }, (_, j) => {
        const degenerate = j > 0 && r() < 0.05;
        return { px: degenerate ? 100 : num(r, 0, 800), py: degenerate ? 100 : num(r, 0, 600), dx: value(kind.cls), dy: value(kind.cls) };
      });
      if (kind.cls === 'XYAxes' && r() < 0.5) {
        // A well-formed axis pair: X points on one row, Y points on one column.
        pts[0].py = pts[1].py;
        pts[2].px = pts[3].px;
      }
      const flags = kind.flags();
      const probes = Array.from({ length: 6 }, () => [num(r, -100, 900), num(r, -100, 700)]);
      const dataProbes = Array.from({ length: 4 }, () => [num(r, -50, 150), num(r, -50, 150)]);
      const run = (M, cal) => () => {
        const c = new cal.Calibration(kind.cls === 'TernaryAxes' ? 3 : 2);
        for (const p of pts) c.addPoint(p.px, p.py, p.dx, p.dy);
        const ax = new M[kind.cls]();
        const ok = kind.cls === 'ImageAxes' ? ax.calibrate() : ax.calibrate(c, ...flags);
        // After a refused calibrate only isCalibrated() is specified (differences.md).
        if (!ok) return { ok, isCalibrated: ax.isCalibrated(), keepsCalibration: ax.calibration ? ax.calibration.getCount() : null };
        return {
          ok,
          getters: getters(ax),
          readings: probes.map(([x, y]) => ax.pixelToData(x, y)),
          back: dataProbes.map(([a, b]) => ax.dataToPixel(a, b)),
        };
      };
      const [a, b] = both(run(O[kind.mod], O['core/calibration.js']), run(N[kind.mod], N['core/calibration.js']));
      record(kind.cls, 'calibrate+read', a, b, { pts, flags });
    }
  }

  const tz = Intl.DateTimeFormat().resolvedOptions().timeZone;
  console.log(JSON.stringify({ tz, cases: CASES, report }, null, 1));
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
