/**
 * Import a WebPlotDigitizer project (checkpoint 74).
 *
 * **Why this is the one-way door.** Compatibility splits in two (David,
 * 2026-07-15): *import* is one-way and must be faithful - we are reading
 * someone else's bytes - while *export* is ours and need only make sense.
 * Nobody round-trips projects between the two tools. So this is built while we
 * are still compatible, and afterwards we diverge freely.
 *
 * Until now the new app **could not open a WPD project at all**: the v4 *and*
 * pre-v4 deserializers were ported into `core/plotData.ts` and 100% unreachable
 * behind `engine/projectFile.ts`'s `plotTracerProject !== 1` gate. Verified by
 * probe: `core/` read every WPD-written project file it was given (then
 * `wpd4.json`: 6 axes, 6 datasets). So this module is mostly *enumeration and
 * honest reporting*, not parsing.
 *
 * **Two facts about real WPD files that shape everything here:**
 *  1. **A bare `.json` carries no image** - a v4 project file WPD writes is
 *     `{version, axesColl, datasetColl, measurementColl}` with no image key.
 *     WPD's image-bearing format is `.tar` (`info.json` + `wpd.json` + images,
 *     `services/saveResume.js:68-86`).
 *  2. **Real projects are multi-figure.** `wpd4.json` - written by WPD's own
 *     serializer (`tools/make-wpd-fixtures.mjs`) - has six axes and six
 *     datasets. We render one figure at a time, so the user picks. Silently importing `axesColl[0]` and dropping five figures is
 *     exactly the class of failure this project killed twice on 2026-07-15.
 *     When multi-figure lands (parity gap #5) the picker becomes the fallback
 *     for "just this one", not wasted work.
 */

import { PlotData, DESERIALIZED_AXES_TYPES, type AnyAxes } from '../core/plotData.js';
import type { Dataset } from '../core/dataset.js';
import { bytesToBase64 } from './base64.js';
import { IMAGE_IS_A_PDF_NOTE, IMAGE_UNREADABLE_NOTE } from './importNotes.js';
import { readTar, entryText, type TarEntry } from './tarRead.js';
import { gunzipIfGzip } from './projectContainer.js';

export type WpdResult<T> = T | { error: string };

/** One calibrated figure inside a WPD project - a row in the picker. */
export interface WpdFigure {
  /** Index into the project file's axesColl: the figure's place in the file. */
  index: number;
  /** Index into the loaded PlotData's axes, or null where PlotTracer does not load this axes type at all. Differs
   *  from `index` once an earlier figure in the file is of a type we drop (wpdNewAxesTypes.test.ts). */
  loadedIndex: number | null;
  /** Which of the archive's pictures it sits on, counted from 0. */
  file: number;
  /** The axes' own name, e.g. "xy axes" - what the user called it in WPD. */
  name: string;
  /** WPD's class-name string, e.g. "XYAxes". */
  axesType: string;
  /** Our graph-type id, or null when we cannot open this figure yet. */
  configId: string | null;
  /** Why it can't be opened - shown next to a disabled row. Null when fine. */
  unsupportedReason: string | null;
  datasetNames: string[];
}

/** A parsed WPD `.tar`: the project JSON plus the images it bundles. */
export interface WpdArchive {
  /** Parsed contents of `<project>/wpd.json`. */
  wpdJson: unknown;
  /** Bundled images, in `info.json` order where available. */
  images: { name: string; bytes: Uint8Array; mime: string }[];
}

/** WPD class name -> our graph-type id. Mirrors projectFile.ts's own map; kept
 * separate because that one describes *our* files and this one describes
 * theirs - they are free to diverge now, and will. */
const WPD_AXES_TO_CONFIG: Record<string, string> = {
  XYAxes: 'xy',
  BarAxes: 'bar',
  PolarAxes: 'polar',
  TernaryAxes: 'ternary',
  MapAxes: 'map',
  CircularChartRecorderAxes: 'ccr',
};

/** Mime for a bundled file, read from its own bytes. WPD used to convert every image to PNG on save; since upstream
 * #459 (2026-12-17) it keeps each image's original bytes, so a JPEG arrives as a JPEG (wpdTarGz.test.ts). The name
 * decides only where the bytes say nothing we know, as before: a `.pdf`, else PNG. */
function mimeFor(name: string, bytes: Uint8Array): string {
  const starts = (...sig: number[]) => sig.every((b, i) => bytes[i] === b);
  if (starts(0x25, 0x50, 0x44, 0x46)) return 'application/pdf';
  if (starts(0x89, 0x50, 0x4e, 0x47)) return 'image/png';
  if (starts(0xff, 0xd8, 0xff)) return 'image/jpeg';
  if (starts(0x47, 0x49, 0x46, 0x38)) return 'image/gif';
  if (starts(0x52, 0x49, 0x46, 0x46) && bytes[8] === 0x57 && bytes[9] === 0x45 && bytes[10] === 0x42 && bytes[11] === 0x50) return 'image/webp';
  if (starts(0x42, 0x4d)) return 'image/bmp';
  return name.toLowerCase().endsWith('.pdf') ? 'application/pdf' : 'image/png';
}

/**
 * Parse a WPD `.tar` into its project JSON and images.
 *
 * Locates the project by finding the archive's `info.json`, exactly as WPD does
 * (`saveResume.js:129-131`) - the folder name inside the archive is the project
 * name and is not fixed.
 */
export function readWpdArchive(bytes: Uint8Array): WpdResult<WpdArchive> {
  let entries: TarEntry[];
  try {
    entries = readTar(gunzipIfGzip(bytes));
  } catch (e) {
    return { error: `Could not read this .tar - ${e instanceof Error ? e.message : String(e)}` };
  }

  const info = entries.find((e) => e.type === 'file' && e.name.endsWith('/info.json'));
  if (!info) {
    return { error: "This .tar doesn't look like a WebPlotDigitizer project - no info.json inside it." };
  }
  const projectName = info.name.replace(/\/info\.json$/, '');

  const jsonEntry = entries.find((e) => e.name === `${projectName}/wpd.json`);
  if (!jsonEntry) {
    return { error: `This WebPlotDigitizer project is missing its ${projectName}/wpd.json.` };
  }

  let wpdJson: unknown;
  try {
    wpdJson = JSON.parse(entryText(jsonEntry));
  } catch {
    return { error: "This project's wpd.json is not valid JSON." };
  }

  const images = entries
    .filter((e) => e.type === 'file' && !e.name.endsWith('.json'))
    .map((e) => ({
      // ⚑ A PLAIN PREFIX STRIP, not a regex. `projectName` comes straight
      // from the archive's own entry names, so a folder called `Fig 3 (rev 2)`
      // -- an entirely ordinary name -- built `/^Fig 3 (rev 2)\//`, which
      // either THREW (unterminated group, breaking this function's own
      // {error} contract and leaving Open Project silently doing nothing,
      // since no caller wraps it) or silently matched nothing and left the
      // folder prefix on every bundled image name. (Round-2 audit.)
      name: e.name.startsWith(`${projectName}/`) ? e.name.slice(projectName.length + 1) : e.name,
      bytes: e.data,
      mime: mimeFor(e.name, e.data),
    }));

  return { wpdJson, images };
}

/**
 * Read a WPD project's JSON and list the figures inside it.
 *
 * Handles both envelopes: v4 (`{version, axesColl, …}`) and pre-v4
 * (`{wpd: …}`) - `core/plotData.ts` reads both, and both are checked
 * against project files written by WPD itself.
 *
 * Returns the live `PlotData` alongside, so the caller can import a chosen
 * figure without parsing twice.
 */
export function listWpdFigures(wpdJson: unknown): WpdResult<{ plotData: PlotData; figures: WpdFigure[] }> {
  if (typeof wpdJson !== 'object' || wpdJson === null) {
    return { error: 'Not a valid WebPlotDigitizer project file.' };
  }
  const plotData = new PlotData();
  let ok: boolean | undefined;
  try {
    ok = plotData.deserialize(wpdJson as never) as boolean | undefined;
  } catch (e) {
    return { error: `Could not read this WebPlotDigitizer project - ${e instanceof Error ? e.message : String(e)}` };
  }
  if (ok === false) {
    return { error: 'Could not read this WebPlotDigitizer project - its data could not be parsed.' };
  }

  const axesColl = plotData.getAxesColl();
  if (axesColl.length === 0) {
    return { error: 'This WebPlotDigitizer project has no calibrated axes.' };
  }

  // ⚑⚑ PAIR EACH LOADED AXES WITH ITS OWN ENTRY IN THE FILE. `deserialize` drops a type it does not build
  // (DESERIALIZED_AXES_TYPES), so the loaded list is shorter than the file's once WPD saves a type we lack:
  // RadarAxes since upstream #412. Positions in the two lists then disagree, and looking up a loaded axes's type
  // by its position listed the next figure under the dropped one's type (wpdNewAxesTypes.test.ts).
  const raw =
    (wpdJson as { axesColl?: Record<string, unknown>[] }).axesColl ??
    (wpdJson as { wpd?: { axesColl?: Record<string, unknown>[] } }).wpd?.axesColl ??
    [];
  const entries: { entry: Record<string, unknown> | null; loadedIndex: number | null }[] = [];
  let loaded = 0;
  for (const entry of raw) {
    const builds = typeof entry?.type === 'string' && DESERIALIZED_AXES_TYPES.has(entry.type);
    entries.push({ entry, loadedIndex: builds && loaded < axesColl.length ? loaded++ : null });
  }
  // a file we could not pair (its envelope read differently): every loaded axes in order, as before
  if (loaded !== axesColl.length) {
    entries.length = 0;
    axesColl.forEach((_, i) => entries.push({ entry: null, loadedIndex: i }));
  }

  const figures: WpdFigure[] = entries.map(({ entry, loadedIndex }, index) => {
    const axes = loadedIndex === null ? null : axesColl[loadedIndex]!;
    // Read the type from the serialized string where we can rather than trusting
    // constructor.name, which minification can rename (the same reasoning
    // projectFile.ts documents for its own map).
    const serializedType = typeof entry?.type === 'string' ? entry.type : (axes?.constructor.name ?? 'unknown');
    const name = axes ? axes.name : typeof entry?.name === 'string' ? entry.name : `Figure ${index + 1}`;
    // ⚑ AXIS BREAKS (upstream #413) put parts of one axis on different scales. Read as plain XY, every point past a
    // break would sit on the wrong scale with nothing on screen to say so, so the figure is refused until breaks are
    // read. An empty list is no break, as WPD itself reads it.
    const breaks = entry?.breaks as { x?: unknown[]; y?: unknown[] } | undefined;
    const hasBreaks = !!breaks && ((breaks.x?.length ?? 0) > 0 || (breaks.y?.length ?? 0) > 0);
    // ⚑ AN IMAGE CROPPED, ROTATED OR RESHAPED IN WPD 5.5 (wpdNewAxesTypes.test.ts): its points and calibration are in
    // the edited image's coordinates while the archive holds the original, so opened here the calibration would sit
    // off the picture. Refused until the edits are replayed. Pixel-only edits (`adjust`, `grid`) move nothing.
    const reshaped = geometricEditsOn(wpdJson, entry);
    const configId = hasBreaks || reshaped ? null : (WPD_AXES_TO_CONFIG[serializedType] ?? null);
    return {
      index,
      loadedIndex,
      file: Number.isInteger(Number(entry?.file)) ? Number(entry?.file) : 0,
      name,
      axesType: serializedType,
      configId,
      unsupportedReason:
        configId === null
          ? reshaped
            ? "its image was cropped, rotated or otherwise reshaped in WebPlotDigitizer, and opening such a figure isn't supported yet"
            : hasBreaks
            ? "XY axes with axis breaks aren't supported yet"
            : serializedType === 'ImageAxes'
              ? "Image (raw pixel) axes aren't supported yet"
              : `${serializedType} isn't supported yet`
          : null,
      datasetNames: axes ? datasetsForAxes(plotData, axes).map((d) => d.name) : [],
    };
  });

  return { plotData, figures };
}

/** Whether WPD 5.5 saved geometric edits (`misc.imageEdits[file][page].ops`) for the image this axes sits on. An
 *  axes with no `file` / `page` is on the first file's first page, as WPD keys them ("0", "1"). */
function geometricEditsOn(wpdJson: unknown, entry: Record<string, unknown> | null): boolean {
  const edits = (wpdJson as { misc?: { imageEdits?: Record<string, Record<string, { ops?: unknown[] }>> } }).misc?.imageEdits;
  if (!edits || typeof edits !== 'object') return false;
  const file = String(entry?.file ?? 0);
  const page = String(entry?.page ?? 1);
  const ops = edits[file]?.[page]?.ops;
  return Array.isArray(ops) && ops.length > 0;
}

/** The datasets bound to one axes. WPD maps each dataset to its own axes, so a
 * multi-figure project's datasets must be filtered, not taken wholesale. */
export function datasetsForAxes(plotData: PlotData, axes: AnyAxes): Dataset[] {
  return plotData.getDatasets().filter((ds) => plotData.getAxesForDataset(ds) === axes);
}

/**
 * ⚑⚑ A WHOLE PROJECT, LISTED AND OPENABLE - the same two questions every other
 * format answers: what figures are in here, and open the one I choose.
 *
 * ⚑ The image and the PDF refusal live HERE rather than in the UI, because they
 * are facts about the file, and leaving them in a caller is what made this the
 * only format with a flow of its own.
 */
export interface ListedWpdProject {
  figures: WpdFigure[];
  open(index: number): WpdResult<ImportedFigureLike>;
}

/** What a listed figure resolves to. Matches the registry's `ImportedFigure`
 *  without importing it, so `engine/importRegistry.ts` stays the only place that
 *  knows about every format at once. */
export interface ImportedFigureLike {
  configId: string;
  axes: AnyAxes;
  datasets: Dataset[];
  imageDataURL: string | null;
  notes: string[];
}

/** Read a WPD `.tar` and list what is inside it. */
export function listWpdProject(bytes: Uint8Array): WpdResult<ListedWpdProject> {
  const archive = readWpdArchive(bytes);
  if ('error' in archive) return archive;
  const listed = listWpdFigures(archive.wpdJson);
  if ('error' in listed) return listed;
  /**
   * ⚑⚑ THE PICTURE IS NOT WHAT WAS MEASURED, so it cannot decide whether the
   * project may be opened.
   *
   * ⚠️ Both of these were REFUSALS returned from the lister, before a single
   * figure had been named - so an archive bundling no image, or bundling a PDF,
   * put its calibration, its six figures and every curve in them out of reach
   * over something nobody reads a value off. The other two foreign formats have
   * always opened the figure and said why (`starryImport`, `digImport`), which
   * made this the one vendor held to a rule the others were not: the asymmetry
   * tenet 5 refuses, and c9ac07b's shape one level up - a project is listed by
   * what it HOLDS, not by whether something it references happens to read.
   *
   * ⚑ The note rides with the FIGURE, because that is where it is true: the
   * figure opens, and it opens without a picture.
   */
  // The picture a figure sits on is the one its `file` numbers, in the archive's order, which is the order
  // WebPlotDigitizer loads them in again; an axes without one is on the first.
  const pictureOf = (file: number): { imageDataURL: string | null; notes: string[] } => {
    const img = archive.images[file];
    return img && img.mime !== 'application/pdf'
      ? { imageDataURL: `data:${img.mime};base64,${bytesToBase64(img.bytes)}`, notes: [] }
      : { imageDataURL: null, notes: [img?.mime === 'application/pdf' ? IMAGE_IS_A_PDF_NOTE : IMAGE_UNREADABLE_NOTE] };
  };
  const { plotData, figures } = listed;
  return {
    figures,
    open(index: number) {
      const figure = importWpdFigure(plotData, figures, index);
      if ('error' in figure) return figure;
      return {
        configId: figure.configId,
        axes: figure.axes,
        datasets: figure.datasets,
        ...pictureOf(figures.find((f) => f.index === index)?.file ?? 0),
      };
    },
  };
}

/** One figure, ready to open. */
export interface ImportedWpdFigure {
  configId: string;
  axes: AnyAxes;
  datasets: Dataset[];
}

/**
 * Pull one figure out of a parsed project.
 *
 * Refuses rather than guessing: an unsupported axes type or an out-of-range
 * index returns an error the UI can show, instead of quietly importing
 * something else.
 */
export function importWpdFigure(
  plotData: PlotData,
  figures: readonly WpdFigure[],
  index: number
): WpdResult<ImportedWpdFigure> {
  const figure = figures.find((f) => f.index === index);
  if (!figure) return { error: `This project has no figure ${index}.` };
  if (figure.configId === null) {
    return { error: `Can't open "${figure.name}" - ${figure.unsupportedReason}.` };
  }
  const axes = figure.loadedIndex === null ? undefined : plotData.getAxesColl()[figure.loadedIndex];
  if (!axes) return { error: `This project has no figure ${index}.` };
  // ⚑⚑ ASK THE AXES WHETHER IT ACTUALLY CALIBRATED, because `plotData`
  // deliberately does not: `deserialize` calls `calibrate(...)` and pushes the
  // instance if the OBJECT is non-null, never if it answered true.
  //
  // ⚠️ An uncalibrated `XYAxes` has an all-zero transform, so `pixelToData`
  // returns `[0, 0]` - FINITE, so the non-finite sanitiser in `exportValues`
  // never fires and the user gets a full sheet of zeros with nothing on screen
  // wrong. Measured before this guard: `isCalibrated=false`, `pixelToData(300,
  // 300) = [0, 0]`, no error anywhere.
  //
  // ⚑⚑ REACHABLE FROM REAL WPD FILES BECAUSE THE TWO TOOLS REFUSE DIFFERENT THINGS.
  // WPD's own `processCalibration` always returned true (the checkpoint-81
  // class), so it happily saves projects whose two X ticks carry the same value,
  // or whose log axis passes through zero - both of which `core/axes/xy.ts` now
  // refuses by name. Their files are valid to them and unusable to us, and that
  // is worth saying rather than silently reading as zeros.
  //
  // ⚑ The same posture `digImport` and `starryImport` already take, which is why
  // this is a missing check rather than a new policy.
  const selfCheck = axes as unknown as { isCalibrated?: () => boolean };
  if (selfCheck.isCalibrated?.() === false) {
    return {
      error: `Can't open "${figure.name}" - its axes could not be calibrated here. WebPlotDigitizer accepts some calibrations this tool refuses, such as two axis ticks carrying the same value, or a log axis through zero.`,
    };
  }
  return { configId: figure.configId, axes, datasets: datasetsForAxes(plotData, axes) };
}
