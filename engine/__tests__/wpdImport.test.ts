import { describe, it, expect, beforeAll } from 'vitest';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { readWpdArchive, listWpdFigures, listWpdProject, importWpdFigure } from '../wpdImport.js';
import { CalibrationSession, BAR_AXES_CONFIG } from '../calibrationSession.js';
import { CategoryAxis } from '../../core/categoryAxis.js';
import type { BarAxes } from '../../core/axes/bar.js';
/** Narrow a WpdResult, failing the test with its error rather than a cast. */
function ok<T>(r: T | { error: string }): T {
  if (r !== null && typeof r === 'object' && 'error' in r) {
    throw new Error(`expected success, got: ${(r as { error: string }).error}`);
  }
  return r as T;
}

/**
 * Checkpoint 74 - importing a real WebPlotDigitizer project.
 *
 * Everything here runs against files **WebPlotDigitizer itself wrote**
 * (`engine/__tests__/fixtures/wpd/*.json`), not files we typed. The whole point of an
 * importer is reading someone else's bytes; a fixture we authored would only
 * prove we agree with ourselves. Each was written by WPD's own serializer, run on
 * our sample figures and their ground truth (`tools/make-wpd-fixtures.mjs`, see
 * PROVENANCE.md there).
 *
 * `wpd4.json` is a six-figure project (XY, Bar, Polar, Ternary, Map, Image) -
 * which is what real WPD projects look like, and why the picker exists.
 */
const REPO = path.resolve(__dirname, '../..');
const fixture = (f: string): unknown => JSON.parse(fs.readFileSync(path.join(REPO, 'engine/__tests__/fixtures/wpd', f), 'utf8'));

describe('wpdImport - reading real WPD projects (checkpoint 74)', () => {
  describe('listWpdFigures', () => {
    it('lists every figure in a multi-figure project WPD wrote', () => {
      const { figures } = ok(listWpdFigures(fixture('wpd4.json')));
      expect(figures.map((f) => f.axesType)).toEqual([
        'XYAxes', 'BarAxes', 'PolarAxes', 'TernaryAxes', 'MapAxes', 'ImageAxes',
      ]);
      expect(figures.map((f) => f.name)).toEqual([
        'Stress-strain', 'Tensile strength', 'Diffusion rate', 'Blend composition', 'Collection sites', 'Marker positions',
      ]);
    });

    it('maps each figure to our graph type, and says so when it cannot', () => {
      const { figures } = ok(listWpdFigures(fixture('wpd4.json')));
      expect(figures.map((f) => f.configId)).toEqual(['xy', 'bar', 'polar', 'ternary', 'map', null]);
      // Honest about the one we can't open, rather than hiding or guessing it.
      expect(figures[5]!.unsupportedReason).toMatch(/Image \(raw pixel\) axes aren't supported yet/);
      expect(figures[0]!.unsupportedReason).toBeNull();
    });

    it('binds each dataset to its OWN figure - not all datasets to the first', () => {
      // The bug a naive import would have: taking getDatasets() wholesale.
      const { figures } = ok(listWpdFigures(fixture('wpd4.json')));
      expect(figures[0]!.datasetNames).toEqual(['stress']);
      expect(figures[1]!.datasetNames).toEqual(['tensile strength']);
      expect(figures[3]!.datasetNames).toEqual(['blends']);
    });

    it('reads a PRE-v4 project - the legacy deserializer nobody could reach', () => {
      // core/plotData.ts's version 3 reader was unreachable behind the old gate. wpd3_xy.json's envelope is
      // {wpd: ...}, not {version: ...}.
      const { figures } = ok(listWpdFigures(fixture('wpd3_xy.json')));
      expect(figures.length).toBeGreaterThan(0);
      expect(figures[0]!.configId).toBe('xy');
    });

    it('reads a pre-v4 BAR project', () => {
      const { figures } = ok(listWpdFigures(fixture('wpd3_bar.json')));
      expect(figures[0]!.configId).toBe('bar');
    });

    it('refuses a non-project rather than importing nothing quietly', () => {
      expect(listWpdFigures({ hello: 'world' })).toHaveProperty('error');
      expect(listWpdFigures(null)).toHaveProperty('error');
    });
  });

  describe('importWpdFigure', () => {
    it('opens a chosen figure with only its own datasets, calibrated', () => {
      const { plotData, figures } = ok(listWpdFigures(fixture('wpd4.json')));
      const fig = ok(importWpdFigure(plotData, figures, 0));
      expect(fig.configId).toBe('xy');
      expect(fig.datasets.map((d) => d.name)).toEqual(['stress']);
      expect(fig.datasets[0]!.getCount()).toBe(61); // every point placed in WPD
      // The axes must arrive calibrated, or the figure is useless.
      expect(fig.axes.pixelToData(100, 100).length).toBeGreaterThan(0);
    });

    it('opens the FOURTH figure when asked - the picker\'s whole purpose', () => {
      const { plotData, figures } = ok(listWpdFigures(fixture('wpd4.json')));
      const fig = ok(importWpdFigure(plotData, figures, 3));
      expect(fig.configId).toBe('ternary');
      expect(fig.datasets.map((d) => d.name)).toEqual(['blends']);
    });

    it('refuses an unsupported figure by name instead of importing something else', () => {
      const { plotData, figures } = ok(listWpdFigures(fixture('wpd4.json')));
      const r = importWpdFigure(plotData, figures, 5) as { error: string };
      expect(r.error).toMatch(/Can't open "Marker positions"/);
      expect(r.error).toMatch(/Image \(raw pixel\) axes/);
    });
  });

  describe('readWpdArchive (.tar - the format that carries the image)', () => {
    let tarBytes: Uint8Array;

    beforeAll(() => {
      const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-wpdtar-'));
      const proj = path.join(dir, 'my paper fig3');
      fs.mkdirSync(proj);
      fs.copyFileSync(path.join(REPO, 'engine/__tests__/fixtures/wpd/wpd4.json'), path.join(proj, 'wpd.json'));
      fs.writeFileSync(path.join(proj, 'info.json'), '{"version":[4,0],"json":"wpd.json","images":["figure.png"]}');
      fs.copyFileSync(path.join(REPO, 'samples/errorbar-tensile-cure.png'), path.join(proj, 'figure.png'));
      execFileSync('tar', ['-cf', 'p.tar', 'my paper fig3/'], { cwd: dir });
      tarBytes = new Uint8Array(fs.readFileSync(path.join(dir, 'p.tar')));
    });

    it('finds the project by its info.json - the folder name is not fixed', () => {
      const arc = ok(readWpdArchive(tarBytes));
      expect((arc.wpdJson as { version: number[] }).version).toEqual([4, 0]);
    });

    it('recovers the bundled image, which a bare .json never carries', () => {
      const arc = ok(readWpdArchive(tarBytes));
      expect(arc.images.map((i) => i.name)).toEqual(['figure.png']);
      expect(arc.images[0]!.mime).toBe('image/png');
      expect(arc.images[0]!.bytes.length).toBeGreaterThan(1000);
    });

    it('feeds straight into the picker - tar to figures, end to end', () => {
      const arc = ok(readWpdArchive(tarBytes));
      const { figures } = ok(listWpdFigures(arc.wpdJson));
      expect(figures).toHaveLength(6);
    });

    it('refuses a tar that is not a WPD project, by name', () => {
      const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-nottar-'));
      fs.writeFileSync(path.join(dir, 'hello.txt'), 'not a project');
      execFileSync('tar', ['-cf', 'x.tar', 'hello.txt'], { cwd: dir });
      const r = readWpdArchive(new Uint8Array(fs.readFileSync(path.join(dir, 'x.tar'))));
      expect(r).toHaveProperty('error');
      expect((r as { error: string }).error).toMatch(/no info\.json/);
    });
  });
});

/**
 * ⚑ A PROJECT FOLDER NAME IS NOT A REGEX - round-2 audit.
 *
 * The image-name strip built `new RegExp('^' + projectName + '/')` from a name
 * taken straight out of the archive. An entirely ordinary folder like
 * `Fig 3 (rev 2)` therefore either THREW - breaking this function's own
 * `{error}` contract, and since no caller wraps it, leaving Open Project
 * silently doing nothing - or, for a name whose metacharacters happened to
 * form a valid pattern, matched nothing and left the prefix on every image.
 */
describe('a project folder name with regex metacharacters', () => {
  /** A WPD .tar whose project folder is named `folder`. */
  function tarNamed(folder: string): Uint8Array {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-wpdmeta-'));
    const proj = path.join(dir, folder);
    fs.mkdirSync(proj);
    fs.copyFileSync(path.join(REPO, 'engine/__tests__/fixtures/wpd/wpd4.json'), path.join(proj, 'wpd.json'));
    fs.writeFileSync(path.join(proj, 'info.json'), '{"version":[4,0],"json":"wpd.json","images":["figure.png"]}');
    fs.copyFileSync(path.join(REPO, 'samples/errorbar-tensile-cure.png'), path.join(proj, 'figure.png'));
    execFileSync('tar', ['-cf', 'p.tar', `${folder}/`], { cwd: dir });
    return new Uint8Array(fs.readFileSync(path.join(dir, 'p.tar')));
  }

  it('⚑ does not throw - an unterminated group broke the {error} contract', () => {
    expect(() => readWpdArchive(tarNamed('a(b'))).not.toThrow();
  });

  it('⚑ still strips the prefix from bundled image names', () => {
    // The benign half of the same defect: `Fig 3 (rev 2)` builds a VALID
    // regex that matches nothing, so every image kept its folder prefix and
    // a lookup by name found nothing.
    const arc = ok(readWpdArchive(tarNamed('Fig 3 (rev 2)')));
    expect(arc.images.map((i) => i.name)).toEqual(['figure.png']);
  });

  it('still strips an ordinary prefix', () => {
    const arc = ok(readWpdArchive(tarNamed('project')));
    expect(arc.images.map((i) => i.name)).toEqual(['figure.png']);
  });
});

/**
 * ⚑⚑ AN IMPORTED BAR CHART HAS NO CATEGORY AXIS, AND MUST BE ABLE TO GET ONE.
 *
 * `WPD_AXES_TO_CONFIG` maps `BarAxes` to `bar`, and WebPlotDigitizer has no
 * category axis to bring with it. Since v2.3 ours is a REQUIREMENT calibrated in
 * the walk, so an import lands calibrated on its value axis with the two
 * category steps unplaced - a state no walk produces and every import does.
 *
 * ⚠️ IT WAS ON THE OPEN LIST AS A DEFECT, filed as *"a pre-v2.3 project reopens
 * with no category axis and no way to place one"*, parked under "no users yet".
 * Both halves were wrong: the state is an IMPORT (permanent, tenet 6) rather
 * than a legacy file, and the app already handles it - `getCurrentStep` asks
 * whether any step is unplaced rather than whether an axes object exists, so the
 * walk simply resumes. This test is the evidence, which is what it was missing:
 * nothing said so, so it read as broken for a release.
 */
describe('⚑⚑ an imported bar chart can still be given a category axis', () => {
  function importedBar() {
    const { plotData, figures } = ok(listWpdFigures(fixture('wpd4.json')));
    const bar = figures.find((f) => f.configId === 'bar')!;
    const { axes, datasets } = ok(importWpdFigure(plotData, figures, bar.index));
    const session = new CalibrationSession<BarAxes>(BAR_AXES_CONFIG);
    session.loadCalibrated(axes as BarAxes, datasets, new CategoryAxis(), null);
    return session;
  }

  it('arrives calibrated on its value axis, with no category axis', () => {
    const s = importedBar();
    expect(s.isCalibrated()).toBe(true);
    expect(Object.keys(s.getPlacedPoints())).toEqual(['p1', 'p2']);
    expect(s.getCategoryAxis().hasGeometry()).toBe(false);
  });

  it('⚑⚑ and the walk RESUMES at Cat 1 - the user is not stranded', () => {
    // The whole finding. Without this the only route on screen was `Reset
    // calibration`, which throws away the calibration the import brought.
    const s = importedBar();
    expect(s.getCurrentStep()?.key).toBe('c1');
    expect(s.getStepIndex()).toBe(2);
    expect(s.getSteps()).toHaveLength(4);
  });

  it('⚑ and it SAYS so - the prompt names the click, not the feature', () => {
    // ⚑ The screen has to carry it: an import is exactly the case where the
    // user did not walk the first two steps and has no idea a third exists.
    const s = importedBar();
    expect(s.getCurrentStep()?.prompt).toMatch(/FIRST category's tick mark meets the axis line/);
  });

  it('places the axis from those two clicks, keeping the imported calibration', () => {
    const s = importedBar();
    s.handleCalibrationClick(100, 500);
    s.handleCalibrationClick(500, 500);
    expect(s.confirmCalibrationValues(['4'])).toBe(true);
    expect(s.runCalibration()).toBe(true);
    // v2.7: the clicks are the first and last tick marks, so the axis reaches half a spacing past each
    const edges = s.getCategoryAxis().getAxisEdges()!;
    expect([edges[0].x, edges[1].x].map((x) => +x.toFixed(6))).toEqual([+(100 - 400 / 6).toFixed(6), +(500 + 400 / 6).toFixed(6)]);
    expect(s.getCategoryAxis().getCategoryCount()).toBe(4);
    expect(s.isCalibrated()).toBe(true);
  });
});

/**
 * ⚑⚑ A WPD PROJECT OUR OWN MODEL REFUSES IS NOT IMPORTED.
 *
 * ⚠️ FOUND BY THE v2.5 PRE-TAG AUDIT. `plotData.deserialize` calls
 * `axes.calibrate(...)` and DISCARDS its verdict - it pushes the instance if the
 * object is non-null - and `importWpdFigure` handed the caller whatever came
 * back. An uncalibrated `XYAxes` has an all-zero transform, so `pixelToData`
 * answers `[0, 0]`: finite, so the non-finite sanitiser in `exportValues` never
 * fires, and the user gets a full CSV of zeros with nothing on screen wrong.
 *
 * ⚑⚑ IT IS REACHABLE FROM REAL WPD FILES BECAUSE OUR MODEL REFUSES WHAT WPD
 * ACCEPTS. WPD's own `processCalibration` always returned true (the
 * checkpoint-81 defect class), so that tool happily saves projects whose two X
 * ticks carry the same value, or whose log axis passes through zero - both of
 * which `core/axes/xy.ts` now refuses by name.
 *
 * ⚑ `digImport` and `starryImport` already take this posture: they check what
 * `calibrate()` answered and refuse with a sentence. This is the same rule at
 * the third importer.
 */
describe('an unusable WPD calibration is refused rather than imported as zeros', () => {
  function wpdWithEqualXTicks(): Record<string, unknown> {
    const raw = JSON.parse(
      fs.readFileSync(new URL('./fixtures/wpd/wpd4.json', import.meta.url), 'utf8')
    ) as { axesColl: { type: string; calibrationPoints: { dx: string }[] }[] };
    const xy = raw.axesColl.find((a) => a.type === 'XYAxes')!;
    // Two X ticks carrying the same value: the axis has no range, so every
    // pixel reads that one constant. WPD writes this; we refuse it.
    xy.calibrationPoints[0]!.dx = '5';
    xy.calibrationPoints[1]!.dx = '5';
    return raw as unknown as Record<string, unknown>;
  }

  it('⚑⚑ refuses by name instead of handing back an axes that reads 0 everywhere', () => {
    const raw = wpdWithEqualXTicks();
    const listed = listWpdFigures(raw);
    expect('figures' in listed, 'the project should still LIST').toBe(true);
    const { plotData, figures } = listed as { plotData: Parameters<typeof importWpdFigure>[0]; figures: Parameters<typeof importWpdFigure>[1] };
    const xy = figures.find((f) => f.configId === 'xy')!;
    const got = importWpdFigure(plotData, figures, xy.index);
    expect('error' in got, 'an uncalibrated figure was handed over as if it were usable').toBe(true);
    expect((got as { error: string }).error).toMatch(/could not be calibrated/i);
  });

  it('⚠️ names the MEASUREMENT the refusal replaces - every point would read zero', () => {
    // Kept so the refusal is never traded away as over-strict: this is what the
    // user got before it, and it is indistinguishable from real data.
    const raw = wpdWithEqualXTicks();
    const { plotData } = listWpdFigures(raw) as { plotData: { getAxesColl(): unknown[] } };
    const axes = plotData.getAxesColl()[0] as unknown as {
      isCalibrated(): boolean;
      pixelToData(x: number, y: number): number[];
    };
    expect(axes.isCalibrated()).toBe(false);
    expect(axes.pixelToData(300, 300)).toEqual([0, 0]);
  });

  it('⚑ a healthy project still imports - the guard must not over-reach', () => {
    const raw = JSON.parse(
      fs.readFileSync(new URL('./fixtures/wpd/wpd4.json', import.meta.url), 'utf8')
    ) as Record<string, unknown>;
    const listed = listWpdFigures(raw) as { plotData: Parameters<typeof importWpdFigure>[0]; figures: Parameters<typeof importWpdFigure>[1] };
    const xy = listed.figures.find((f) => f.configId === 'xy')!;
    const got = importWpdFigure(listed.plotData, listed.figures, xy.index);
    expect('error' in got, 'a healthy WPD figure was refused').toBe(false);
  });
});

describe('a project with several pictures', () => {
  /** The six-figure project WPD wrote, its axes put on the pictures `files` numbers. */
  function project(files: (number | undefined)[], pictures: string[]): Uint8Array {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'plottracer-wpd-pictures-'));
    const proj = path.join(dir, 'project');
    fs.mkdirSync(proj);
    const json = fixture('wpd4.json') as { axesColl: Record<string, unknown>[] };
    json.axesColl.forEach((a, i) => { if (files[i] === undefined) delete a.file; else a.file = files[i]; });
    fs.writeFileSync(path.join(proj, 'wpd.json'), JSON.stringify(json));
    fs.writeFileSync(path.join(proj, 'info.json'), '{"version":[4,0],"json":"wpd.json"}');
    pictures.forEach((p, i) => fs.copyFileSync(path.join(REPO, 'samples', p), path.join(proj, `${i}.png`)));
    execFileSync('tar', ['-cf', 'p.tar', 'project/wpd.json', 'project/info.json', ...pictures.map((_, i) => `project/${i}.png`)], { cwd: dir });
    const bytes = new Uint8Array(fs.readFileSync(path.join(dir, 'p.tar')));
    fs.rmSync(dir, { recursive: true, force: true });
    return bytes;
  }

  it('each figure opens on its own picture', () => {
    const pictures = ['errorbar-tensile-cure.png', 'bar-grouped-viability.png'];
    const listed = ok(listWpdProject(project([0, 1, undefined, 2], pictures)));
    const urls = pictures.map((p) => `data:image/png;base64,${fs.readFileSync(path.join(REPO, 'samples', p)).toString('base64')}`);
    const of = (i: number) => ok(listed.open(i));
    expect(of(0).imageDataURL === urls[0]).toBe(true);
    expect(of(1).imageDataURL === urls[1]).toBe(true);
    expect(of(2).imageDataURL === urls[0]).toBe(true); // none named: the first, as WebPlotDigitizer reads it
    // a picture the archive does not hold: the figure opens, and says it has none
    expect(of(3).imageDataURL).toBeNull();
    expect(of(3).notes).toHaveLength(1);
  });
});
