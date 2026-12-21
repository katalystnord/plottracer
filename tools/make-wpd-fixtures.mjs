#!/usr/bin/env node
/**
 * Generate the WebPlotDigitizer project files the import tests read.
 *
 *   node tools/make-wpd-fixtures.mjs [--wpd-dir DIR]
 *
 * WHAT IT WRITES
 *   engine/__tests__/fixtures/wpd/wpd3_xy.json            WPD v3.12 (format [3,8])
 *   engine/__tests__/fixtures/wpd/wpd3_bar.json           WPD v3.12 (format [3,8])
 *   engine/__tests__/fixtures/wpd/wpd4.json               WPD v4.0  (format [4,0])
 *   engine/__tests__/fixtures/wpd/wpd4_2_with_masks.json  WPD v4.2  (format [4,2])
 *   core/__tests__/fixtures/real-project.json             WPD v4.7  (format [4,2])
 *
 * WHY IT RUNS WEBPLOTDIGITIZER
 *   An import filter has to read what the other tool ACTUALLY writes, not our
 *   reading of its format; a fixture we typed by hand would only prove that we
 *   agree with ourselves. So every file here is the unmodified output of
 *   WebPlotDigitizer's own serializer, run on PlotTracer's own input.
 *
 * WHERE THE INPUT COMES FROM
 *   Only from this repository: the bundled sample figures in samples/ and their
 *   ground truth (*.truth.json). Calibration clicks are the anchors recorded in
 *   the truth files, or geometry of the sample generators
 *   (samples/generators/gen_samples.py) where a truth file records none (polar,
 *   ternary, map, errorbar; the constants below). Data points are the truth
 *   values placed through that geometry, and the two auto-detected datasets are
 *   WPD's own detectors run on our PNGs, with masks painted from our truth.
 *   Nothing is taken from WebPlotDigitizer's sample images, sample data or test
 *   files.
 *
 * HOW WPD IS RUN
 *   Each release is shallow-cloned by tag from
 *   https://github.com/automeris-io/WebPlotDigitizer into a temporary folder
 *   (or DIR, reused if the clones are already there) and its core scripts are
 *   evaluated in a Node `vm` context with a `wpd` global. The project is then
 *   built through WPD's own API, in the same calls its calibration and manual
 *   or automatic extraction UI makes (values typed into a calibration form
 *   arrive as strings, a polar form parses them to numbers, a bar click gets a
 *   generated label, and so on), and the serializer's JSON is written as is.
 *   The one adjustment: WPD 3.x keeps its JSON writer private inside
 *   saveResume.js, so the loaded copy of that file has its export list widened
 *   in memory to reach it. Nothing of WPD is stored in this repository.
 *
 *   Afterwards every file is read back by the CURRENT WebPlotDigitizer (v5.5.1)
 *   through its own deserializer, and re-serialized and read again, and the
 *   counts it sees are printed. A file it cannot read stops the script.
 *
 * Needs git and network access the first time; no npm packages.
 */
import { Buffer } from 'node:buffer';
import { execFileSync } from 'node:child_process';
import console from 'node:console';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';
import { setTimeout, clearTimeout } from 'node:timers';
import vm from 'node:vm';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const WPD_URL = 'https://github.com/automeris-io/WebPlotDigitizer';
const OUT_WPD = path.join(REPO, 'engine/__tests__/fixtures/wpd');
const OUT_CORE = path.join(REPO, 'core/__tests__/fixtures');

// ---------------------------------------------------------------------------
// Fetching and loading WebPlotDigitizer
// ---------------------------------------------------------------------------

const argDir = process.argv.indexOf('--wpd-dir');
const OWN_TEMP = argDir < 0;
const WPD_DIR = OWN_TEMP ? fs.mkdtempSync(path.join(os.tmpdir(), 'wpd-releases-')) : path.resolve(process.argv[argDir + 1]);

/** Shallow-clone one tag of WebPlotDigitizer, or reuse an earlier clone. */
function fetchWpd(tag) {
  const dir = path.join(WPD_DIR, `wpd-${tag}`);
  if (!fs.existsSync(path.join(dir, '.git'))) {
    execFileSync('git', ['clone', '-q', '--depth', '1', '--branch', tag, WPD_URL, dir], { stdio: 'inherit' });
  }
  return dir;
}

/** Expand `dir/*.js` (sorted by name, as WPD's own build does) or return a plain path. */
function expand(root, pattern) {
  if (!pattern.endsWith('/*.js')) return [path.join(root, pattern)];
  const dir = path.join(root, pattern.slice(0, -'/*.js'.length));
  return fs.readdirSync(dir).filter((f) => f.endsWith('.js')).sort().map((f) => path.join(dir, f));
}

/**
 * Evaluate WPD scripts in a fresh context and return its `wpd` global.
 * `patch` may rewrite a file's source in memory (used for one export list only).
 */
function loadWpd(root, patterns, patch = () => null) {
  const context = vm.createContext({ console, setTimeout, clearTimeout });
  const seen = new Set();
  for (const pattern of patterns) {
    for (const file of expand(root, pattern)) {
      if (seen.has(file)) continue;
      seen.add(file);
      let src = fs.readFileSync(file, 'utf8');
      const patched = patch(path.relative(root, file), src);
      if (patched != null) src = patched;
      vm.runInContext(src, context, { filename: file });
    }
  }
  return context.wpd;
}

// ---------------------------------------------------------------------------
// Our figures: a small PNG reader (8-bit RGB or RGBA, not interlaced, which is
// what samples/generators writes) giving the ImageData shape WPD expects.
// ---------------------------------------------------------------------------

function readPng(file) {
  const buf = fs.readFileSync(path.join(REPO, 'samples', file));
  let pos = 8;
  let width = 0, height = 0, colorType = 0;
  const idat = [];
  while (pos < buf.length) {
    const len = buf.readUInt32BE(pos);
    const type = buf.toString('latin1', pos + 4, pos + 8);
    const body = buf.subarray(pos + 8, pos + 8 + len);
    if (type === 'IHDR') {
      width = body.readUInt32BE(0);
      height = body.readUInt32BE(4);
      if (body[8] !== 8 || body[12] !== 0) throw new Error(`${file}: only 8-bit non-interlaced PNGs are read here`);
      colorType = body[9];
    } else if (type === 'IDAT') {
      idat.push(body);
    } else if (type === 'IEND') {
      break;
    }
    pos += 12 + len;
  }
  const bpp = colorType === 2 ? 3 : colorType === 6 ? 4 : 0;
  if (!bpp) throw new Error(`${file}: PNG color type ${colorType} is not read here`);
  const raw = zlib.inflateSync(Buffer.concat(idat));
  const stride = width * bpp;
  const pixels = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)];
    const line = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
    for (let i = 0; i < stride; i++) {
      const a = i >= bpp ? pixels[y * stride + i - bpp] : 0;
      const b = y > 0 ? pixels[(y - 1) * stride + i] : 0;
      const c = y > 0 && i >= bpp ? pixels[(y - 1) * stride + i - bpp] : 0;
      let v = line[i];
      if (filter === 1) v += a;
      else if (filter === 2) v += b;
      else if (filter === 3) v += (a + b) >> 1;
      else if (filter === 4) {
        const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c);
        v += pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
      }
      pixels[y * stride + i] = v & 0xff;
    }
  }
  const data = new Uint8ClampedArray(width * height * 4);
  for (let p = 0; p < width * height; p++) {
    data[p * 4] = pixels[p * bpp];
    data[p * 4 + 1] = pixels[p * bpp + 1];
    data[p * 4 + 2] = pixels[p * bpp + 2];
    data[p * 4 + 3] = bpp === 4 ? pixels[p * bpp + 3] : 255;
  }
  return { width, height, data };
}

// ---------------------------------------------------------------------------
// Our input: truth files and the generators' geometry
// ---------------------------------------------------------------------------

const truth = (name) => JSON.parse(fs.readFileSync(path.join(REPO, 'samples', `${name}.truth.json`), 'utf8'));
const r2 = (v) => Math.round(v * 100) / 100;

/** Pixel of a data point on a linear axis pair, from two anchors per axis. */
function linearPixel(anchors, x, y) {
  const { x1, x2, y1, y2 } = anchors;
  return {
    x: r2(x1.px + ((x - x1.value) / (x2.value - x1.value)) * (x2.px - x1.px)),
    y: r2(y1.py + ((y - y1.value) / (y2.value - y1.value)) * (y2.py - y1.py)),
  };
}

const STRESS = truth('xy-stress-strain');
const MODULUS = truth('xy-multiseries-modulus');
const BAR = truth('bar-tensile-strength');
const POLAR = truth('polar-diffusion-rate');
const TERNARY = truth('ternary-blend-composition');
const SCATTER = truth('scatter-crosslink-modulus');
const ERRORBAR = truth('errorbar-tensile-cure');

/**
 * Geometry the truth files do not record, from samples/generators/gen_samples.py
 * (matplotlib's own transform for each figure, read with transData, and checked
 * against the bundled PNGs: each point lands on the drawn line or vertex).
 */
const GEOMETRY = {
  // polar-diffusion-rate.png: angle 0 to the right, counterclockwise, r 0..10.
  polar: { center: { x: 450, y: 362.17 }, radius10: 296.39 },
  // ternary-blend-composition.png: A bottom-left, B bottom-right, C top.
  ternary: { A: { x: 158.11, y: 614.95 }, B: { x: 741.89, y: 614.95 }, C: { x: 450, y: 109.39 } },
  // map-collection-sites.png: 1 px per km, origin at the bottom-left corner;
  // the 200 km scale bar runs from (90, 70) km to (290, 70) km.
  map: { height: 800, bar: [{ x: 90, y: 730 }, { x: 290, y: 730 }], scaleKm: 200 },
  // errorbar-tensile-cure.png: same axes box as xy-stress-strain, x 0..130, y 0..60.
  errorbar: {
    x1: { px: 67.78, py: 636.72, value: 0 }, x2: { px: 885.0, py: 636.72, value: 130 },
    y1: { px: 67.78, py: 636.72, value: 0 }, y2: { px: 67.78, py: 39.33, value: 60 },
  },
};

function polarPixel(rDeg, r) {
  const { center, radius10 } = GEOMETRY.polar;
  const t = (rDeg * Math.PI) / 180;
  return { x: r2(center.x + (r / 10) * radius10 * Math.cos(t)), y: r2(center.y - (r / 10) * radius10 * Math.sin(t)) };
}

function ternaryPixel(a, b, c) {
  const { A, B, C } = GEOMETRY.ternary;
  const s = a + b + c;
  return { x: r2((a * A.x + b * B.x + c * C.x) / s), y: r2((a * A.y + b * B.y + c * C.y) / s) };
}

const mapPixel = (xKm, yKm) => ({ x: xKm, y: GEOMETRY.map.height - yKm });

/** Bar tops of bar-tensile-strength.png: the category ticks, at each value's height. */
function barTops() {
  const { p1, p2, c1, c2 } = BAR.calibration.anchors;
  const n = c2.value;
  const pitch = (c2.px - c1.px) / (n - 1);
  return BAR.series[0].points.map((pt, i) => ({
    label: pt.category,
    x: r2(c1.px + i * pitch),
    y: r2(p1.py + ((pt.value - p1.value) / (p2.value - p1.value)) * (p2.py - p1.py)),
  }));
}

/** Every pixel within `radius` of a polyline: a mask as a brush along a curve paints it. */
function brushMask(width, height, polyline, radius) {
  const mask = new Set();
  for (let i = 0; i + 1 < polyline.length; i++) {
    const a = polyline[i], b = polyline[i + 1];
    const x0 = Math.max(0, Math.floor(Math.min(a.x, b.x) - radius)), x1 = Math.min(width - 1, Math.ceil(Math.max(a.x, b.x) + radius));
    const y0 = Math.max(0, Math.floor(Math.min(a.y, b.y) - radius)), y1 = Math.min(height - 1, Math.ceil(Math.max(a.y, b.y) + radius));
    const dx = b.x - a.x, dy = b.y - a.y, len2 = dx * dx + dy * dy;
    for (let y = y0; y <= y1; y++) {
      for (let x = x0; x <= x1; x++) {
        const t = len2 === 0 ? 0 : Math.max(0, Math.min(1, ((x - a.x) * dx + (y - a.y) * dy) / len2));
        const ex = a.x + t * dx - x, ey = a.y + t * dy - y;
        if (ex * ex + ey * ey <= radius * radius) mask.add(y * width + x);
      }
    }
  }
  return mask;
}

/** Disks of `radius` around points: a brush dabbed on each marker. */
function dabMask(width, height, points, radius) {
  return brushMask(width, height, points.flatMap((p) => [p, p]), radius);
}

/** samples/generators' NAVY, the line and marker color of the figures used below. */
const NAVY = [0x1f, 0x4e, 0x79];

// ---------------------------------------------------------------------------
// WPD 3.12: format [3, 8]
// ---------------------------------------------------------------------------

function loadWpd3() {
  const root = path.join(fetchWpd('v3.12'), 'javascript');
  return loadWpd(
    root,
    [
      'core/mathFunctions.js', 'core/inputParser.js', 'core/dateConversion.js', 'core/calibration.js',
      'core/axes/*.js', 'core/dataSeries.js', 'core/connectedPoints.js', 'core/autoDetection.js',
      'core/plotData.js', 'core/appData.js', 'services/saveResume.js',
    ],
    // generateJSON is the 3.x project writer; it is not in saveResume's export list.
    (rel, src) => {
      if (rel !== 'services/saveResume.js') return null;
      const widened = src.replace(/return \{\s*save: save,/, 'return { generateJSON: generateJSON, save: save,');
      if (widened === src) throw new Error('saveResume.js: export list not found, cannot reach generateJSON');
      return widened;
    }
  );
}

/** XY on xy-multiseries-modulus.png, four series, two distance measurements. */
function makeWpd3Xy() {
  const wpd = loadWpd3();
  const plot = wpd.appData.getPlotData();
  const a = MODULUS.calibration.anchors;
  // The 4-corner XY calibration as tools/alignAxes.js makes it: clicks, then the
  // typed values as strings, x1/x2 on the y-min row and y1/y2 on the x-min column.
  const calib = new wpd.Calibration(2);
  for (const k of ['x1', 'x2', 'y1', 'y2']) calib.addPoint(a[k].px, a[k].py, 0, 0);
  const [xmin, xmax, ymin, ymax] = [a.x1.value, a.x2.value, a.y1.value, a.y2.value].map(String);
  calib.setDataAt(0, xmin, ymin);
  calib.setDataAt(1, xmax, ymin);
  calib.setDataAt(2, xmin, ymin);
  calib.setDataAt(3, xmax, ymax);
  const axes = new wpd.XYAxes();
  if (!axes.calibrate(calib, false, false)) throw new Error('wpd3_xy: calibration refused');
  plot.axes = axes;
  plot.calibration = calib;
  MODULUS.series.forEach((s, i) => {
    const ds = new wpd.DataSeries();
    ds.name = s.name;
    for (const p of s.points) {
      const px = linearPixel(a, p.x, p.y);
      ds.addPixel(px.x, px.y);
    }
    plot.dataSeriesColl[i] = ds;
  });
  // The gap between the stiffest and the softest blend at 20 and at 100 degrees.
  plot.distanceMeasurementData = new wpd.ConnectedPoints(2);
  const first = MODULUS.series[0].points, last = MODULUS.series[3].points;
  for (const idx of [0, first.length - 1]) {
    const p = linearPixel(a, first[idx].x, first[idx].y), q = linearPixel(a, last[idx].x, last[idx].y);
    plot.distanceMeasurementData.addConnection([p.x, p.y, q.x, q.y]);
  }
  return wpd.saveResume.generateJSON();
}

/** Bar on bar-tensile-strength.png, the bars relabeled with the figure's categories. */
function makeWpd3Bar() {
  const wpd = loadWpd3();
  const plot = wpd.appData.getPlotData();
  const { p1, p2 } = BAR.calibration.anchors;
  const calib = new wpd.Calibration(2);
  calib.addPoint(p1.px, p1.py, 0, 0);
  calib.addPoint(p2.px, p2.py, 0, 0);
  calib.setDataAt(0, 0, String(p1.value));
  calib.setDataAt(1, 0, String(p2.value));
  const axes = new wpd.BarAxes();
  if (!axes.calibrate(calib, false, false)) throw new Error('wpd3_bar: calibration refused');
  plot.axes = axes;
  plot.calibration = calib;
  const ds = new wpd.DataSeries();
  ds.name = 'Default Dataset';
  // A bar click records the label key and a generated "Bar<n>" label; the label
  // editor then replaces it with the figure's own category name.
  ds.setMetadataKeys(['Label']);
  barTops().forEach((bar, i) => {
    ds.addPixel(bar.x, bar.y, [axes.dataPointsLabelPrefix + i]);
    ds.setMetadataAt(i, [bar.label]);
  });
  plot.dataSeriesColl[0] = ds;
  return wpd.saveResume.generateJSON();
}

// ---------------------------------------------------------------------------
// WPD 4.x: six figures, one per axes type
// ---------------------------------------------------------------------------

/** The 4.x core, in dependency order; color.js and rle.js arrived after 4.0. */
const WPD4_FILES = (algos) => [
  'core/mathFunctions.js', 'core/inputParser.js', 'core/dateConversion.js', 'core/calibration.js',
  'core/color.js', 'core/rle.js', 'core/axes/*.js', 'core/dataset.js', 'core/connectedPoints.js',
  `core/${algos}/*.js`, 'core/autoDetection.js', 'core/plotData.js',
];

function loadWpd4(tag, algos) {
  const root = path.join(fetchWpd(tag), 'app/javascript');
  return loadWpd(root, WPD4_FILES(algos).filter((f) => fs.existsSync(path.join(root, f.replace('/*.js', '')))));
}

/** The 4-corner XY calibration through the v4 calibrator's calls. */
function xyCalibration(wpd, a) {
  const calib = new wpd.Calibration(2);
  for (const k of ['x1', 'x2', 'y1', 'y2']) calib.addPoint(a[k].px, a[k].py, 0, 0);
  const [xmin, xmax, ymin, ymax] = [a.x1.value, a.x2.value, a.y1.value, a.y2.value].map(String);
  calib.setDataAt(0, xmin, ymin);
  calib.setDataAt(1, xmax, ymin);
  calib.setDataAt(2, xmin, ymin);
  calib.setDataAt(3, xmax, ymax);
  return calib;
}

/**
 * The six figures of wpd4.json and wpd4_2_with_masks.json, each on one of our
 * samples. `auto` replaces two manual datasets with WPD's own detectors.
 */
function buildSixFigures(wpd, { auto }) {
  const plot = new wpd.PlotData();
  const add = (axes, name, dsName) => {
    axes.name = name;
    plot.addAxes(axes);
    // The first axes brings WPD's "Default Dataset" with it, bound to that axes;
    // the user renames that one rather than adding another.
    let ds = plot.getDatasets().find((d) => d.name === 'Default Dataset');
    if (ds == null) {
      ds = new wpd.Dataset();
      plot.addDataset(ds);
    }
    ds.name = dsName;
    plot.setAxesForDataset(ds, axes);
    return ds;
  };
  const check = (ok, what) => { if (!ok) throw new Error(`${what}: calibration refused`); };

  // 1. XY: xy-stress-strain.png.
  const xy = new wpd.XYAxes();
  check(xy.calibrate(xyCalibration(wpd, STRESS.calibration.anchors), false, false), 'XY');
  const xyDs = add(xy, 'Stress-strain', 'stress');
  if (auto) {
    const img = readPng('xy-stress-strain.png');
    const curve = STRESS.series[0].points.map((p) => linearPixel(STRESS.calibration.anchors, p.x, p.y));
    const ad = plot.getAutoDetectionDataForDataset(xyDs);
    ad.fgColor = NAVY.slice();
    ad.mask = brushMask(img.width, img.height, curve, 9);
    ad.algorithm = new wpd.AveragingWindowAlgo();
    ad.imageWidth = img.width;
    ad.imageHeight = img.height;
    ad.generateBinaryData(img);
    ad.algorithm.run(ad, xyDs, xy);
  } else {
    for (const p of STRESS.series[0].points) {
      const px = linearPixel(STRESS.calibration.anchors, p.x, p.y);
      xyDs.addPixel(px.x, px.y);
    }
  }

  // 2. Bar: bar-tensile-strength.png, value typed as a string beside a 0 for x.
  const { p1, p2 } = BAR.calibration.anchors;
  const barCal = new wpd.Calibration(2);
  barCal.addPoint(p1.px, p1.py, 0, 0);
  barCal.addPoint(p2.px, p2.py, 0, 0);
  barCal.setDataAt(0, 0, String(p1.value));
  barCal.setDataAt(1, 0, String(p2.value));
  const bar = new wpd.BarAxes();
  check(bar.calibrate(barCal, false, false), 'Bar');
  const barDs = add(bar, 'Tensile strength', 'tensile strength');
  barDs.setMetadataKeys(['Label']);
  barTops().forEach((b, i) => barDs.addPixel(b.x, b.y, [bar.dataPointsLabelPrefix + i]));

  // 3. Polar: polar-diffusion-rate.png, origin then (r, theta) pairs as numbers.
  const polCal = new wpd.Calibration(2);
  const o = GEOMETRY.polar.center, q1 = polarPixel(0, 10), q2 = polarPixel(90, 5);
  polCal.addPoint(o.x, o.y, 0, 0);
  polCal.addPoint(q1.x, q1.y, 0, 0);
  polCal.addPoint(q2.x, q2.y, 0, 0);
  polCal.setDataAt(1, 10, 0);
  polCal.setDataAt(2, 5, 90);
  const polar = new wpd.PolarAxes();
  check(polar.calibrate(polCal, true, false, false), 'Polar');
  const polDs = add(polar, 'Diffusion rate', 'diffusion');
  for (const p of POLAR.series[0].points) {
    const px = polarPixel(p.angle, p.radius);
    polDs.addPixel(px.x, px.y);
  }

  // 4. Ternary: ternary-blend-composition.png, corners only, 0..100.
  const terCal = new wpd.Calibration(2);
  for (const k of ['A', 'B', 'C']) terCal.addPoint(GEOMETRY.ternary[k].x, GEOMETRY.ternary[k].y, 0, 0);
  const ternary = new wpd.TernaryAxes();
  check(ternary.calibrate(terCal, true, true), 'Ternary');
  const terDs = add(ternary, 'Blend composition', 'blends');
  for (const p of TERNARY.series[0].points) {
    const px = ternaryPixel(p.a, p.b, p.c);
    terDs.addPixel(px.x, px.y);
  }

  // 5. Map: map-collection-sites.png's scale bar. Its dataset stays EMPTY on
  // purpose: a dataset with no points is still a dataset, and the tests say so.
  const mapCal = new wpd.Calibration(2);
  for (const p of GEOMETRY.map.bar) mapCal.addPoint(p.x, p.y, 0, 0);
  const map = new wpd.MapAxes();
  check(map.calibrate(mapCal, GEOMETRY.map.scaleKm, 'km'), 'Map');
  add(map, 'Collection sites', 'sites');

  // 6. Image: scatter-crosslink-modulus.png's markers, in raw pixels.
  const image = new wpd.ImageAxes();
  image.calibrate();
  const imgDs = add(image, 'Marker positions', 'markers');
  const markers = SCATTER.series[0].points.map((p) => linearPixel(SCATTER.calibration.anchors, p.x, p.y));
  if (auto) {
    const img = readPng('scatter-crosslink-modulus.png');
    const ad = plot.getAutoDetectionDataForDataset(imgDs);
    ad.fgColor = NAVY.slice();
    ad.mask = dabMask(img.width, img.height, markers, 7);
    ad.algorithm = new wpd.BlobDetectorAlgo();
    ad.imageWidth = img.width;
    ad.imageHeight = img.height;
    ad.generateBinaryData(img);
    ad.algorithm.run(ad, imgDs, image);
  } else {
    for (const m of markers) imgDs.addPixel(m.x, m.y);
  }

  // Measurements: the distance from Site A to Site B on the map, and the angle
  // at the ternary's A corner.
  const dist = new wpd.DistanceMeasurement();
  const siteA = mapPixel(180, 130), siteB = mapPixel(470, 300);
  dist.addConnection([siteA.x, siteA.y, siteB.x, siteB.y]);
  plot.addMeasurement(dist);
  plot.setAxesForMeasurement(dist, map);
  const angle = new wpd.AngleMeasurement();
  const { A, B, C } = GEOMETRY.ternary;
  angle.addConnection([B.x, B.y, A.x, A.y, C.x, C.y]);
  plot.addMeasurement(angle);
  if (auto) {
    // The area of the ternary triangle, measured on the map axes as WPD scales it.
    const area = new wpd.AreaMeasurement();
    area.addConnection([A.x, A.y, B.x, B.y, C.x, C.y]);
    plot.addMeasurement(area);
    plot.setAxesForMeasurement(area, map);
  }
  return plot.serialize();
}

function makeWpd4() {
  return buildSixFigures(loadWpd4('v4.0', 'AEalgos'), { auto: false });
}

function makeWpd42() {
  return buildSixFigures(loadWpd4('v4.2', 'curve_detection'), { auto: true });
}

/**
 * WPD 4.7 (still format [4, 2]): an XY figure with a value override and a Bar
 * figure with error-bar point groups and a relabeled bar.
 */
function makeRealProject() {
  const wpd = loadWpd4('v4.7', 'curve_detection');
  const plot = new wpd.PlotData();

  const xy = new wpd.XYAxes();
  if (!xy.calibrate(xyCalibration(wpd, STRESS.calibration.anchors), false, false, true)) throw new Error('XY refused');
  xy.name = 'Stress-strain';
  plot.addAxes(xy);
  const xyDs = new wpd.Dataset();
  xyDs.name = 'stress';
  plot.addDataset(xyDs);
  plot.setAxesForDataset(xyDs, xy);
  // Every second whole percent of strain, 0..14.
  for (const p of STRESS.series[0].points.filter((pt) => pt.x % 2 === 0)) {
    const px = linearPixel(STRESS.calibration.anchors, p.x, p.y);
    xyDs.addPixel(px.x, px.y);
  }
  // The value-override editor on the point at 4% strain: y typed in, x left alone.
  const overIdx = 2;
  xyDs.setMetadataKeys([...xyDs.getMetadataKeys(), 'overrides']);
  xyDs.setMetadataAt(overIdx, { overrides: { y: 40 } });

  const { y1, y2 } = GEOMETRY.errorbar;
  const barCal = new wpd.Calibration(2);
  barCal.addPoint(y1.px, y1.py, 0, 0);
  barCal.addPoint(y2.px, y2.py, 0, 0);
  barCal.setDataAt(0, 0, String(y1.value));
  barCal.setDataAt(1, 0, String(y2.value));
  const bar = new wpd.BarAxes();
  if (!bar.calibrate(barCal, false, false)) throw new Error('Bar refused');
  bar.name = 'Tensile strength';
  plot.addAxes(bar);
  const barDs = new wpd.Dataset();
  barDs.name = 'cure time';
  plot.addDataset(barDs);
  plot.setAxesForDataset(barDs, bar);
  barDs.setPointGroups(['Value', 'Upper', 'Lower']);
  // Two bars' worth of clicks on errorbar-tensile-cure.png (the 5 and 10 minute
  // points with their caps), as the manual tool records them: the primary click
  // opens a tuple and carries the generated label, the caps join that tuple.
  for (const p of ERRORBAR.series[0].points.slice(0, 2)) {
    const at = (v) => linearPixel(GEOMETRY.errorbar, p.x, v);
    const tuple = barDs.getTupleCount();
    const v = at(p.y);
    const idx = barDs.addPixel(v.x, v.y, { label: bar.dataPointsLabelPrefix + tuple });
    if (barDs.getMetadataKeys().indexOf('label') < 0) barDs.setMetadataKeys(['label', ...barDs.getMetadataKeys()]);
    barDs.addTuple(idx);
    [p.yUpper, p.yLower].forEach((val, g) => {
      const c = at(val);
      barDs.addToTupleAt(tuple, g + 1, barDs.addPixel(c.x, c.y));
    });
  }
  // The label editor, renaming the first bar.
  barDs.setMetadataAt(0, { ...barDs.getPixel(0).metadata, label: '5 min' });
  return plot.serialize();
}

// ---------------------------------------------------------------------------
// Read every file back with the current WPD
// ---------------------------------------------------------------------------

function loadCurrentWpd() {
  const root = fetchWpd('v5.5.1');
  const list = JSON.parse(fs.readFileSync(path.join(root, 'javascript/scripts.json'), 'utf8')).app;
  // The core, plus appData.js, which a measurement asks whether the project is multi-page.
  const core = list.filter((p) => p.startsWith('javascript/core/'));
  return loadWpd(root, [...core, 'javascript/controllers/appData.js']);
}

function checkWithCurrentWpd(files) {
  const wpd = loadCurrentWpd();
  for (const [label, json] of files) {
    const summarize = (pd) => ({
      axes: pd.getAxesColl().map((a) => a.name),
      datasets: pd.getDatasets().map((d) => {
        const ad = pd.getAutoDetectionDataForDataset ? pd.getAutoDetectionDataForDataset(d) : null;
        const mask = ad && ad.mask && ad.mask.size ? ` mask=${ad.mask.size}px` : '';
        return `${d.name}:${d.getCount()}${mask}`;
      }),
      measurements: pd.getMeasurementColl().length,
    });
    const pd = new wpd.PlotData();
    if (pd.deserialize(JSON.parse(JSON.stringify(json))) === false) throw new Error(`${label}: WPD v5.5.1 refused it`);
    const again = new wpd.PlotData();
    if (again.deserialize(JSON.parse(JSON.stringify(pd.serialize()))) === false) throw new Error(`${label}: WPD v5.5.1 refused its own re-save`);
    const a = summarize(pd), b = summarize(again);
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${label}: changed across a WPD v5.5.1 re-save`);
    console.log(`WPD v5.5.1 reads ${label}:`, JSON.stringify(a));
  }
}

// ---------------------------------------------------------------------------

// WPD 3.x's writer returns the JSON text itself; 4.x's save path is
// `JSON.stringify(plotData.serialize())` (services/saveResume.js), done here.
const outputs = [
  ['wpd3_xy.json', OUT_WPD, makeWpd3Xy()],
  ['wpd3_bar.json', OUT_WPD, makeWpd3Bar()],
  ['wpd4.json', OUT_WPD, JSON.stringify(makeWpd4())],
  ['wpd4_2_with_masks.json', OUT_WPD, JSON.stringify(makeWpd42())],
  ['real-project.json', OUT_CORE, JSON.stringify(makeRealProject())],
];

checkWithCurrentWpd(outputs.map(([name, , text]) => [name, JSON.parse(text)]));

for (const [name, dir, text] of outputs) {
  fs.writeFileSync(path.join(dir, name), text);
  console.log(`wrote ${path.relative(REPO, path.join(dir, name))}`);
}

if (OWN_TEMP) fs.rmSync(WPD_DIR, { recursive: true, force: true });
