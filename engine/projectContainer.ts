/**
 * Project container (`.zip`) - checkpoint 94, see CLAUDE.md.
 *
 * Checkpoint 25's project file was a single JSON blob with the image inlined as
 * a base64 data URL (see engine/projectFile.ts). That is honest but not
 * inspectable: the image is a megabyte of
 * base64 buried in JSON, so "it's plain text" is technically true and
 * practically worthless. This module packages the same ProjectFile as a `.zip`
 * holding a readable `project.json` plus the image as a *real* file entry
 * (`image.png`/`.jpg`/...), which is both more inspectable (double-click to
 * browse on every desktop OS) and 33% smaller (no base64 tax).
 *
 * Deliberately additive, not a rewrite: the (de)serialization of the
 * calibration/dataset half stays entirely in engine/projectFile.ts +
 * core/plotData.ts. This module only splits the image out of / folds it back
 * into a ProjectFile, then hands off to the exact same deserializeProject the
 * JSON path uses - one deserialization path, not two (the "parallel path"
 * smell the tenet audit warns about).
 *
 * WHY zip and not tar (checkpoint 74's import/export
 * split): a WPD `.tar` is someone else's bytes we must read faithfully, and
 * hand-rolling its fixed-width headers was correct. Our own export need only
 * make sense, and a zip is browsable-by-double-click everywhere (tar only
 * reached Windows Explorer in Windows 11). fflate (tiny, MIT) does the real
 * read+write a hand-rolled zip would get wrong.
 *
 * DETECT BY CONTENT, NEVER THE FILENAME (§5a): users rename files, so open
 * decides zip-vs-legacy-JSON from the leading bytes (`isZipContainer`), the
 * same discipline as checkpoint 74's tar reader finding `info.json` rather than
 * trusting the folder name. This is also how old `.json` projects keep opening
 * (design blocker #3): a JSON project starts with `{`, not the zip magic.
 */

import { zipSync, strToU8, strFromU8, Gunzip } from 'fflate';
import { base64ToBytes, bytesToBase64 } from './base64.js';
import { unzipBounded, unzipEntry, MAX_TOTAL_UNCOMPRESSED, ZipTooLargeError } from './zipRead.js';
import {
  deserializeProject,
  deserializeMultiFigureProject,
  isMultiFigureProject,
  type ProjectFile,
  type DeserializedProject,
  type ProjectResult,
  type FigureFile,
  type MultiFigureProjectFile,
  type DeserializedMultiFigureProject,
} from './projectFile.js';

/** The one project.json entry name inside every container. Fixed, so the reader
 * finds it by name rather than guessing (§5a's "detect by content" applies to
 * whole-file type, not to entries within a container we wrote ourselves). */
const PROJECT_ENTRY = 'project.json';

/**
 * The image record inside a container's `project.json`. The bytes live in a
 * separate zip entry (a real, browsable image file), so instead of `dataURL`
 * we store where to find them (`path`) and how to re-form the data URL on read
 * (`mime`). `mime` is stored rather than re-guessed from the extension so
 * reconstruction is exact regardless of how the extension was chosen.
 */
interface ContainerImageRef {
  path: string;
  mime: string;
  fileName?: string;
}

/** A bundled source document's reference inside project.json (checkpoint 104):
 * the bytes live in a sibling zip entry, this says where and what. */
interface ContainerSourceRef {
  path: string;
  mime: string;
  name?: string;
}

/** What `project.json` actually holds: a ProjectFile with its inlined image
 * replaced by a reference to a sibling zip entry, plus (checkpoint 104) an
 * optional reference to a bundled source document. `sourceDocument` on the
 * in-memory ProjectFile is the raw bytes; here it's a reference. */
type ContainerJson = Omit<ProjectFile, 'image' | 'sourceDocument'> & {
  image: ContainerImageRef;
  sourceDocument?: ContainerSourceRef;
};

function mimeToExt(mime: string): string {
  switch (mime) {
    case 'application/pdf': return 'pdf';
    case 'image/tiff': return 'tiff';
    case 'image/png': return 'png';
    case 'image/jpeg': return 'jpg';
    case 'image/gif': return 'gif';
    case 'image/bmp': return 'bmp';
    case 'image/webp': return 'webp';
    case 'image/svg+xml': return 'svg';
    // Unknown types still round-trip: the mime is stored in project.json, so a
    // `.bin` entry re-forms the exact same data URL on read.
    default: return 'bin';
  }
}

/**
 * base64 <-> bytes, needed to move the image between its inlined-data-URL form
 * (in a ProjectFile) and its raw-bytes form (a zip entry). `atob`/`btoa` are
 * global in both the Electron renderer and Node 24 (where the unit tests run),
 * so this stays framework-free. btoa's argument is chunked because spreading a
 * multi-megabyte byte array into String.fromCharCode overflows the call stack.
 */
// ⚑ Imported AND re-exported: this module's own readers already look here for
// them, and moving the name would have changed every call site to no purpose.
// The one implementation lives in the leaf module (F37).
export { base64ToBytes, bytesToBase64 } from './base64.js';

/** Splits `data:<mime>;base64,<payload>`. Returns null for anything that is not
 * a base64 data URL - which is all the canvas/image loader ever produce. */
function parseDataURL(dataURL: string): { mime: string; b64: string } | null {
  const m = /^data:([^;,]+);base64,(.*)$/s.exec(dataURL);
  if (!m) return null;
  return { mime: m[1]!, b64: m[2]! };
}

/**
 * ZIP local-file-header magic - "PK\x03\x04". A project file starting with this
 * is a container; a legacy JSON project starts with `{`. This is the whole
 * backward-compatibility story: open reads bytes, checks this, and routes.
 */
export function isZipContainer(bytes: Uint8Array): boolean {
  return bytes.length >= 4 && bytes[0] === 0x50 && bytes[1] === 0x4b && bytes[2] === 0x03 && bytes[3] === 0x04;
}

/**
 * Is this a `.tar` archive - the shape another digitizer's project arrives in?
 *
 * Reads the POSIX `ustar` magic at offset 257, which is where the format puts it,
 * rather than trusting an extension. Same rule as isZipContainer above and for the
 * same stated reason: users rename files, so the FILE has to say what it is.
 *
 * ⚑ This is what lets ONE "Open Project" read every format we support. A foreign
 * archive used to need its own dialog, IPC channel, file filter and menu item, all
 * naming one tool - the first-class status tenet 5 rules out ("no allegiance at the
 * code level - licensing and attribution ONLY"). Adding the next digitizer means
 * adding a sniffer beside this one; no UI changes at all.
 *
 * Deliberately narrow: it recognises the CONTAINER, not whose project is inside.
 * Deciding that is the importer's job, and it is the importer that must say so
 * plainly when it cannot read what it found.
 */
/** A gzip stream (RFC 1952 magic 1f 8b, deflate). WebPlotDigitizer saves its projects as `.tar.gz` (wpdImport.ts). */
export function isGzip(bytes: Uint8Array): boolean {
  return bytes.length >= 18 && bytes[0] === 0x1f && bytes[1] === 0x8b && bytes[2] === 0x08;
}

/**
 * Inflate a gzip stream, stopping once `limit` bytes are out (`stopAt`) or refusing past it (`refuseOver`).
 *
 * ⚑ Bounded for the reason zipRead.ts gives: the archives we open are handed to us, and a gzip bomb declares no
 * size at all, so the only bound is counting what comes out. It is fed in slices so inflation stops soon after the
 * limit rather than after the whole stream.
 */
export function gunzipBounded(bytes: Uint8Array, limit: number, mode: 'stopAt' | 'refuseOver'): Uint8Array {
  const chunks: Uint8Array[] = [];
  let total = 0;
  const g = new Gunzip((chunk) => {
    chunks.push(chunk);
    total += chunk.length;
  });
  // deflate expands at most about 1032:1, so a slice bounds what one push can add: about 1 MB for the sniffer's
  // 1 kB slices, about 66 MB past the budget for a whole read's 64 kB ones
  const SLICE = mode === 'stopAt' ? 1024 : 64 * 1024;
  for (let i = 0; i < bytes.length && total <= limit; i += SLICE) {
    g.push(bytes.subarray(i, i + SLICE), i + SLICE >= bytes.length);
  }
  if (total > limit && mode === 'refuseOver') throw new ZipTooLargeError();
  const out = new Uint8Array(total);
  let at = 0;
  for (const c of chunks) {
    out.set(c, at);
    at += c.length;
  }
  return out;
}

/** The tar inside a gzip, or the bytes unchanged when they are not gzipped. Throws on a damaged or oversized gzip. */
export function gunzipIfGzip(bytes: Uint8Array): Uint8Array {
  return isGzip(bytes) ? gunzipBounded(bytes, MAX_TOTAL_UNCOMPRESSED, 'refuseOver') : bytes;
}

/** A tar, or a gzipped tar. Must not throw: a damaged gzip is simply not one. Inflates only the first header. */
export function isTarOrGzippedTar(bytes: Uint8Array): boolean {
  if (isTarArchive(bytes)) return true;
  if (!isGzip(bytes)) return false;
  try {
    return isTarArchive(gunzipBounded(bytes, 512, 'stopAt'));
  } catch {
    return false;
  }
}

export function isTarArchive(bytes: Uint8Array): boolean {
  if (bytes.length < 262) return false;
  // 'ustar' - POSIX (followed by "00") and GNU (followed by " \0") both start here.
  return (
    bytes[257] === 0x75 &&
    bytes[258] === 0x73 &&
    bytes[259] === 0x74 &&
    bytes[260] === 0x61 &&
    bytes[261] === 0x72
  );
}

/**
 * Builds a `.zip` project from a ProjectFile: a readable `project.json` plus the
 * image as a real file entry. Returns {error} only if the image is not a base64
 * data URL we can split out (it always is, in practice - the canvas and loader
 * produce nothing else).
 */
export function serializeProjectZip(file: ProjectFile): ProjectResult<Uint8Array> {
  const parsed = parseDataURL(file.image.dataURL);
  if (!parsed) return { error: 'Could not package the image for the project archive.' };
  const imagePath = `image.${mimeToExt(parsed.mime)}`;
  const { sourceDocument, ...rest } = file;
  const json: ContainerJson = {
    ...rest,
    image: { path: imagePath, mime: parsed.mime, ...(file.image.fileName ? { fileName: file.image.fileName } : {}) },
  };
  const entries: Record<string, Uint8Array> = {
    [imagePath]: base64ToBytes(parsed.b64),
  };
  // Bundle the source document (e.g. the PDF, checkpoint 104) as a real file
  // entry so the evidence travels with the record and is checkable by anyone
  // who opens the archive (§5). References it from project.json.
  if (sourceDocument) {
    const srcPath = `source.${mimeToExt(sourceDocument.mime)}`;
    entries[srcPath] = sourceDocument.bytes;
    json.sourceDocument = { path: srcPath, mime: sourceDocument.mime, ...(sourceDocument.name ? { name: sourceDocument.name } : {}) };
  }
  entries[PROJECT_ENTRY] = strToU8(JSON.stringify(json));
  return zipSync(entries);
}

/**
 * Reads a `.zip` project back into the same DeserializedProject shape the JSON
 * path produces: reconstitutes the inlined data URL from the image entry and
 * hands off to deserializeProject, so the two open paths converge immediately.
 */
export function deserializeProjectZip(bytes: Uint8Array): ProjectResult<DeserializedProject> {
  let files: Record<string, Uint8Array>;
  try {
    // Bounded: an archive is something a user was SENT. See engine/zipRead.ts.
    files = unzipBounded(bytes);
  } catch (err) {
    return { error: err instanceof Error && err.name === 'ZipTooLargeError'
      ? err.message
      : 'Could not open project - the archive is unreadable.' };
  }
  const jsonBytes = files[PROJECT_ENTRY];
  if (!jsonBytes) return { error: 'Not a PlotTracer project archive (no project.json).' };
  let json: ContainerJson;
  try {
    json = JSON.parse(strFromU8(jsonBytes)) as ContainerJson;
  } catch {
    return { error: 'Could not open project - project.json is not valid JSON.' };
  }
  const ref = json.image as ContainerImageRef | undefined;
  if (!ref?.path || typeof ref.mime !== 'string') {
    return { error: 'Project archive is missing its image reference.' };
  }
  const imgBytes = files[ref.path];
  if (!imgBytes) return { error: `Project archive is missing its image (${ref.path}).` };
  const dataURL = `data:${ref.mime};base64,${bytesToBase64(imgBytes)}`;
  // `sourceDocument` in project.json is a REFERENCE (path/mime); the ProjectFile
  // wants raw bytes, so drop the ref here and restore the bytes below.
  const { sourceDocument: srcRef, ...jsonRest } = json;
  const full: ProjectFile = {
    ...jsonRest,
    image: ref.fileName ? { dataURL, fileName: ref.fileName } : { dataURL },
  };
  const result = deserializeProject(full);
  if ('error' in result) return result;
  // Restore the bundled source document (checkpoint 104), if present and its
  // entry is really there. A malformed reference is dropped, not fatal.
  const src = srcRef;
  if (src?.path && typeof src.mime === 'string' && files[src.path]) {
    result.sourceDocument = { mime: src.mime, bytes: files[src.path]!, ...(src.name ? { name: src.name } : {}) };
  }
  return result;
}

// === Multi-figure containers (checkpoint 115) ==============================
//
// Same machinery as the single-figure container, one level up: each figure's
// image becomes a real entry under figures/<n>/, the ONE shared source document
// its own entry, and project.json holds the array with image refs. Built on the
// per-figure serializeMultiFigureProject/deserializeMultiFigureProject, so there
// is still exactly one calibration/dataset (de)serialization path.

/** project.json for a multi-figure container: each figure's inlined image is
 * replaced by a reference to its own entry; the shared source likewise. */
type MultiFigureContainerJson = Omit<MultiFigureProjectFile, 'figures' | 'sourceDocument'> & {
  figures: Array<Omit<FigureFile, 'image'> & { image: ContainerImageRef }>;
  sourceDocument?: ContainerSourceRef;
};

export function serializeMultiFigureZip(file: MultiFigureProjectFile): ProjectResult<Uint8Array> {
  const entries: Record<string, Uint8Array> = {};
  const jsonFigures: MultiFigureContainerJson['figures'] = [];
  /**
   * ⚠️⚑⚑ IT RETURNS THE REFUSAL ITS SIGNATURE PROMISES, and it used to THROW.
   *
   * This function is `ProjectResult<Uint8Array>` - the bytes or `{error}` - and
   * every caller reads it that way, checking `'error' in result` and showing the
   * string. For an unparseable figure image it threw, so the one case the
   * signature exists for escaped past every caller as an exception: a save that
   * reports nothing and writes no file, where `serializeProjectZip` eighty lines
   * above returns *"Could not package the image for the project archive."* for
   * the identical fault. A `forEach` cannot return out of its caller, which is
   * how the throw got there; a `for` loop can.
   *
   * ⚑ The figure is NAMED in the sentence (`figure 2`), because a project being
   * split into one figure per series type can hold several and "an image" would
   * not say which to look at.
   */
  for (const [i, fig] of file.figures.entries()) {
    const parsed = parseDataURL(fig.image.dataURL);
    if (!parsed) return { error: `Could not package figure ${i + 1}'s image for the project archive.` };
    const imagePath = `figures/${i}/image.${mimeToExt(parsed.mime)}`;
    entries[imagePath] = base64ToBytes(parsed.b64);
    const { image, ...rest } = fig;
    jsonFigures.push({
      ...rest,
      image: { path: imagePath, mime: parsed.mime, ...(image.fileName ? { fileName: image.fileName } : {}) },
    });
  }
  const { figures: _f, sourceDocument, ...top } = file;
  const json: MultiFigureContainerJson = { ...top, figures: jsonFigures };
  if (sourceDocument) {
    const srcPath = `source.${mimeToExt(sourceDocument.mime)}`;
    entries[srcPath] = sourceDocument.bytes;
    json.sourceDocument = { path: srcPath, mime: sourceDocument.mime, ...(sourceDocument.name ? { name: sourceDocument.name } : {}) };
  }
  entries[PROJECT_ENTRY] = strToU8(JSON.stringify(json));
  try {
    return zipSync(entries);
  } catch {
    return { error: 'Could not package the project archive.' };
  }
}

export function deserializeMultiFigureZip(bytes: Uint8Array): ProjectResult<DeserializedMultiFigureProject> {
  let files: Record<string, Uint8Array>;
  try {
    files = unzipBounded(bytes);
  } catch (err) {
    return { error: err instanceof Error && err.name === 'ZipTooLargeError'
      ? err.message
      : 'Could not open project - the archive is unreadable.' };
  }
  const jsonBytes = files[PROJECT_ENTRY];
  if (!jsonBytes) return { error: 'Not a PlotTracer project archive (no project.json).' };
  let json: MultiFigureContainerJson;
  try {
    json = JSON.parse(strFromU8(jsonBytes)) as MultiFigureContainerJson;
  } catch {
    return { error: 'Could not open project - project.json is not valid JSON.' };
  }
  if (!Array.isArray(json.figures)) return { error: 'Project archive is not a multi-figure project.' };
  // Fold each figure's image entry back into an inlined data URL.
  const figures: FigureFile[] = [];
  for (const fig of json.figures) {
    const ref = fig.image as ContainerImageRef | undefined;
    if (!ref?.path || typeof ref.mime !== 'string') return { error: 'A figure is missing its image reference.' };
    const imgBytes = files[ref.path];
    if (!imgBytes) return { error: `Project archive is missing a figure image (${ref.path}).` };
    const dataURL = `data:${ref.mime};base64,${bytesToBase64(imgBytes)}`;
    const { image: _image, ...rest } = fig;
    figures.push({ ...rest, image: ref.fileName ? { dataURL, fileName: ref.fileName } : { dataURL } });
  }
  const { sourceDocument: srcRef, figures: _f, ...top } = json;
  const full: MultiFigureProjectFile = { ...top, figures };
  const result = deserializeMultiFigureProject(full);
  if ('error' in result) return result;
  // Restore the shared source document bytes, if the archive carried one.
  if (srcRef?.path && typeof srcRef.mime === 'string' && files[srcRef.path]) {
    result.sourceDocument = { mime: srcRef.mime, bytes: files[srcRef.path]!, ...(srcRef.name ? { name: srcRef.name } : {}) };
  }
  return result;
}

/** Peek inside a `.zip` container to decide single-vs-multi, so the one open
 * path can route. Returns false (treat as single) if the archive can't be read
 * -- deserialize will then surface the real error. */
export function isMultiFigureContainer(bytes: Uint8Array): boolean {
  try {
    // ⚑ ONE ENTRY, not the whole archive. This runs on EVERY zip a user tries to
    // open, before anything has established the file is even ours -- so
    // inflating a stranger's entire archive just to peek at project.json was the
    // most exposed path in the app.
    // ⚑ Under the limit the project itself is opened under: a lower one took a large project of several figures for
    // one figure, and refused it.
    const jsonBytes = unzipEntry(bytes, PROJECT_ENTRY, MAX_TOTAL_UNCOMPRESSED);
    if (!jsonBytes) return false;
    return isMultiFigureProject(JSON.parse(strFromU8(jsonBytes)));
  } catch {
    return false;
  }
}
