/**
 * Multi-format table rendering (v0.8) - the one place a table of extracted
 * values becomes CSV / TSV / LaTeX / MATLAB / Python / R text, so PlotDigitizer
 * export parity (David) is a rendering choice, not a second copy of every
 * per-chart-type builder. engine/csvExport.ts builds the SECTIONS (what the
 * columns are); this decides the SYNTAX.
 *
 * A document is a list of SECTIONS, each an optionally-titled table. Sections
 * exist so derived data stays SEPARATED from the record (David, tenet 9): the
 * raw traced points are one section, and a curve fit's summary + its sampled
 * curve are their own sections - a reader lifts just the data, or just the fit,
 * without untangling them. This is the same "labelled block appended after the
 * data" shape the Measurements export has always used.
 *
 * MATLAB/Python were chosen over HTML/Matrix for parity (David) because they are
 * what a technical user actually pastes into an analysis. Both must survive a
 * NON-NUMERIC cell (a Bar's Label column, a categorical X): Python quotes it;
 * MATLAB drops to a cell array `{...}` when any cell is a string, else a plain
 * numeric matrix `[...]`.
 */

export type Cell = string | number;

/** One titled table within an exported document. */
export interface TableSection {
  /** Shown above the table (a label line / comment). Omit for the sole/main table. */
  title?: string;
  header: Cell[];
  rows: Cell[][];
}

export type TableFormat = 'csv' | 'tsv' | 'latex' | 'matlab' | 'python' | 'r';

/** File extension for each format (drives the save dialog + default filename). */
export const TABLE_FORMAT_EXTENSION: Record<TableFormat, string> = {
  csv: 'csv',
  tsv: 'tsv',
  latex: 'tex',
  matlab: 'm',
  python: 'py',
  r: 'R',
};

function isNumeric(c: Cell): c is number {
  return typeof c === 'number';
}

/** Collapse newlines so a value is safe inside a single-line comment
 * (LaTeX `%`, MATLAB `%`, Python `#`). A label pasted with an embedded newline
 * would otherwise break out of the comment and turn the tail into live code - a
 * syntax error on paste. Audit #4 hardened the DATA cells against this; the
 * comment headers that echo the same titles/labels were missed (v0.8 follow-up). */
function commentSafe(value: Cell): string {
  return String(value).replace(/[\r\n]+/g, ' ');
}

// --- CSV / TSV -------------------------------------------------------------

/** RFC-4180 minimal escaping against whichever delimiter is in use. */
/**
 * Cells a spreadsheet would execute rather than display.
 *
 * ⚑ A leading `=`, `+`, `-` or `@` makes Excel, LibreOffice and Sheets treat
 * the cell as a FORMULA. Our labels are attacker-controlled - every importer
 * takes series and category names verbatim from someone else's file - so a
 * name like `=cmd|'/C calc'!A0` rides into the CSV as executable content.
 *
 * The fix is the standard one and it is lossless: prefix a single quote, which
 * every spreadsheet strips on display and which a plain CSV reader sees as one
 * extra character. NOT applied to numbers, which cannot be dangerous and would
 * be corrupted by it - and not needed in .ods/.xlsx, where the writers declare
 * a string type (odsExport's `office:value-type`, exceljs's plain string), so
 * only the type-free text formats need it. (Round-2 audit.)
 */
function neutralizeFormula(s: string): string {
  return /^[=+\-@\t\r]/.test(s) ? `'${s}` : s;
}

function escapeDelimited(value: Cell, delimiter: string, decimalComma: boolean): string {
  // Only a NUMBER takes the comma; text such as "v1.2" is the user's and stays
  // as written (Settings, S11).
  const raw = isNumeric(value) && decimalComma ? String(value).replace('.', ',') : String(value);
  const s = isNumeric(value) ? raw : neutralizeFormula(raw);
  if (s.includes(delimiter) || s.includes('"') || s.includes('\n') || s.includes('\r')) {
    return `"${s.replace(/"/g, '""')}"`;
  }
  return s;
}

function sectionToDelimited(section: TableSection, delimiter: string, decimalComma = false): string {
  const lines: string[] = [];
  // ⚑ The title is user-controlled and was the ONE unescaped string here --
  // every other renderer routes it through `commentSafe` (latex/matlab/python/
  // r), and the delimited one was missed. A series named with an embedded
  // newline and comma (reachable verbatim from a foreign importer's dataset
  // name, which nothing strips control characters from) injected a fabricated
  // data row into the middle of the document. (Round-2 audit.)
  //
  // ⚠️⚑⚑ AND `commentSafe` ALONE WAS NOT ENOUGH (v2.3 audit fleet, S3-1). In
  // latex/matlab/python/r the title sits behind a `%` or `#` and is inert; here
  // it is a LIVE FIRST-COLUMN CELL, so it needs exactly what every other cell in
  // this format gets - formula neutralisation and delimiter quoting. Section
  // titles are series names (`exportAssembly`'s scope handling), which importers
  // take verbatim from someone else's file, so `=cmd|'/C calc'!A0` reached Excel
  // as a formula.
  //
  // ▶ The comment above this one is why it survived: it named the title as the
  // one string that had been missed AND FIXED, so every later reader - including
  // the author - checked the header, saw the sweep declared complete and stopped
  // looking. That is CLAUDE.md's third gate protecting the very thing it was
  // written to expose.
  //
  // ⚑ NEUTRALISED, NOT FULLY ESCAPED. Not quoting the title is a RECORDED
  // DECISION - "the title line is a block label, and the defect was row
  // INJECTION via a newline, not field-splitting on a comma", pinned by a named
  // test - and formula execution is a third thing that decision never weighed.
  // So the formula guard is added and the quoting decision is left standing.
  if (section.title) lines.push(neutralizeFormula(commentSafe(section.title)));
  for (const row of [section.header, ...section.rows]) {
    lines.push(row.map((c) => escapeDelimited(c, delimiter, decimalComma)).join(delimiter));
  }
  return lines.join('\n');
}

// --- LaTeX -----------------------------------------------------------------

/** Escape the TeX specials so a label like "Stress (%)" or "A_1" typesets.
 * Single-pass map so a value like `a\b` doesn't re-escape the inserted commands
 * (v0.8 audit #4: backslash was missing, which broke the tabular outright). */
const LATEX_ESCAPES: Record<string, string> = {
  '\\': '\\textbackslash{}',
  '&': '\\&',
  '%': '\\%',
  $: '\\$',
  '#': '\\#',
  _: '\\_',
  '{': '\\{',
  '}': '\\}',
  '~': '\\textasciitilde{}',
  '^': '\\textasciicircum{}',
};
function escapeLatex(value: Cell): string {
  if (isNumeric(value)) return nonFinite(value, '$\\infty$', '$-\\infty$', 'NaN') ?? String(value);
  return value.replace(/[\\&%$#_{}~^]/g, (c) => LATEX_ESCAPES[c] ?? c);
}

function sectionToLatex(section: TableSection): string {
  const cols = section.header.length;
  // Right-align numeric-looking columns (all-body cells numeric), else left.
  const colSpec = Array.from({ length: cols }, (_, i) =>
    section.rows.every((r) => r[i] === undefined || r[i] === '' || isNumeric(r[i]!)) ? 'r' : 'l'
  ).join('');
  const lines: string[] = [];
  if (section.title) lines.push(`% ${commentSafe(section.title)}`);
  lines.push(`\\begin{tabular}{${colSpec}}`);
  lines.push('\\hline');
  lines.push(section.header.map(escapeLatex).join(' & ') + ' \\\\');
  lines.push('\\hline');
  for (const row of section.rows) lines.push(row.map(escapeLatex).join(' & ') + ' \\\\');
  lines.push('\\hline');
  lines.push('\\end{tabular}');
  return lines.join('\n');
}

// --- MATLAB / Python -------------------------------------------------------

/** The words Python, R and MATLAB keep for themselves, as a lower-cased title can spell them. */
const RESERVED = new Set(
  ('and as assert async await break case catch class classdef continue def del elif else elseif end except finally for ' +
    'from function global if import in is lambda next nonlocal not or otherwise parfor pass persistent raise repeat ' +
    'return spmd switch try while with yield').split(' ')
);

/** A safe identifier for a MATLAB/Python/R variable, from a section title. */
function varName(title: string | undefined, fallback: string): string {
  if (!title) return fallback;
  const id = title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '_')
    .replace(/^_+|_+$/g, '');
  if (RESERVED.has(id)) return `${id}_data`;
  return /^[a-z]/.test(id) ? id : fallback;
}

/** One variable per section, each its own: `Dose +` and `Dose -` are both `dose`, and the second assignment would
 * write over the first. A name taken straight from a title is kept before a numbered one is made up. */
function varNames(sections: readonly TableSection[]): string[] {
  const wanted = sections.map((s, i) => varName(s.title, i === 0 ? 'data' : `data${i + 1}`));
  const taken = new Set(wanted), given = new Set<string>();
  return wanted.map((name) => {
    let own = name;
    for (let n = 2; given.has(own) || (own !== name && taken.has(own)); n++) own = `${name}_${n}`;
    given.add(own);
    return own;
  });
}

/** MATLAB/Python/LaTeX spellings for the non-finite doubles. R has its own
 *  (rScalar), which is where the case was first recognised - and then missed
 *  everywhere else, so a single Infinity made the whole exported script
 *  unparseable rather than merely odd. (Round-2 audit.) */
function nonFinite(n: number, inf: string, negInf: string, nan: string): string | null {
  if (Number.isNaN(n)) return nan;
  if (n === Infinity) return inf;
  if (n === -Infinity) return negInf;
  return null;
}

function matlabScalar(c: Cell): string {
  // A newline can't live inside a MATLAB single-quoted string (it's a syntax
  // error, not an escape) -- collapse to a space (v0.8 audit #4).
  if (isNumeric(c)) return nonFinite(c, 'Inf', '-Inf', 'NaN') ?? String(c);
  return `'${String(c).replace(/[\r\n]+/g, ' ').replace(/'/g, "''")}'`;
}

function sectionToMatlab(section: TableSection, name: string): string {
  const body = [section.header, ...section.rows];
  const allNumeric = section.rows.every((r) => r.every((c) => c === undefined || c === '' || isNumeric(c)));
  const lines: string[] = [];
  if (section.title) lines.push(`% ${commentSafe(section.title)}`);
  lines.push(`% columns: ${section.header.map(commentSafe).join(', ')}`);
  if (allNumeric) {
    // Numeric matrix: header dropped (a matrix can't hold labels); a blank cell
    // becomes NaN so column positions stay aligned.
    // ⚑ Through matlabScalar, not String(). This branch formatted its numbers
    // itself and so missed the non-finite spellings the cell-array branch got
    // -- a single Infinity made the whole .m file unparseable. (Round-2 audit.)
    const rows = section.rows.map((r) =>
      r.map((c) => (c === undefined || c === '' ? 'NaN' : matlabScalar(c))).join(' ')
    );
    lines.push(`${name} = [`);
    lines.push(rows.map((r) => '    ' + r).join('\n'));
    lines.push('];');
  } else {
    // Cell array so string columns (a Bar Label) survive.
    const rows = body.map((r) => r.map((c) => (c === undefined || c === '' ? '[]' : matlabScalar(c))).join(', '));
    lines.push(`${name} = {`);
    lines.push(rows.map((r) => '    ' + r).join(';\n'));
    lines.push('};');
  }
  return lines.join('\n');
}

function pythonScalar(c: Cell): string {
  if (c === undefined || c === '') return 'None';
  // Escape backslash first, then newlines (as \n / \r) and the quote, so an
  // embedded newline can't terminate the string literal (v0.8 audit #4).
  if (isNumeric(c)) return nonFinite(c, "float('inf')", "float('-inf')", "float('nan')") ?? String(c);
  return `'${String(c).replace(/\\/g, '\\\\').replace(/\n/g, '\\n').replace(/\r/g, '\\r').replace(/'/g, "\\'")}'`;
}

function sectionToPython(section: TableSection, name: string): string {
  const lines: string[] = [];
  if (section.title) lines.push(`# ${commentSafe(section.title)}`);
  lines.push(`# columns: ${section.header.map(commentSafe).join(', ')}`);
  lines.push(`${name} = [`);
  // Header kept as the first row (Python lists hold mixed types fine), so the
  // column names travel with the data.
  for (const row of [section.header, ...section.rows]) {
    lines.push('    [' + row.map(pythonScalar).join(', ') + '],');
  }
  lines.push(']');
  return lines.join('\n');
}

// --- R (data.frame) --------------------------------------------------------

/** R reserved words + special constants that can't be a bare column name. */
const R_RESERVED = new Set([
  'if', 'else', 'repeat', 'while', 'function', 'for', 'in', 'next', 'break',
  'TRUE', 'FALSE', 'NULL', 'Inf', 'NaN', 'NA',
  'NA_integer_', 'NA_real_', 'NA_complex_', 'NA_character_',
]);

/** Can this string be written as a bare R name, or must it be back-ticked?
 * R names start with a letter or a dot-not-followed-by-a-digit, then take
 * letters/digits/dot/underscore; reserved words are never bare. */
function isValidRName(name: string): boolean {
  return /^(?:[A-Za-z]|\.(?![0-9]))[A-Za-z0-9._]*$/.test(name) && !R_RESERVED.has(name);
}

/** A data.frame column argument name from a header cell: bare when it is a
 * valid R name, back-ticked (with the header verbatim) otherwise, or a
 * positional `V1`/`V2` fallback for a blank header. */
function rColumnName(cell: Cell, index: number): string {
  const s = String(cell);
  if (s === '') return `V${index + 1}`;
  // A newline in a header would break the single-line argument -- collapse it,
  // matching the comment-safe treatment the other emitters give labels.
  const flat = s.replace(/[\r\n]+/g, ' ');
  if (isValidRName(flat)) return flat;
  return '`' + flat.replace(/`/g, '\\`') + '`';
}

function rScalar(c: Cell | undefined): string {
  if (c === undefined || c === '') return 'NA';
  if (isNumeric(c)) {
    // R has literals for the non-finite doubles; JS `String()` would emit
    // `Infinity`, which is not valid R.
    if (Number.isNaN(c)) return 'NaN';
    if (c === Infinity) return 'Inf';
    if (c === -Infinity) return '-Inf';
    return String(c);
  }
  // Character literal: escape the backslash first, then the newlines (as \n / \r)
  // and the quote, so an embedded newline can't terminate the string.
  return `"${String(c)
    .replace(/\\/g, '\\\\')
    .replace(/\n/g, '\\n')
    .replace(/\r/g, '\\r')
    .replace(/"/g, '\\"')}"`;
}

function sectionToR(section: TableSection, name: string): string {
  const cols = section.header.length;
  const names = section.header.map((h, j) => rColumnName(h, j));
  const lines: string[] = [];
  if (section.title) lines.push(`# ${commentSafe(section.title)}`);
  lines.push(`${name} <- data.frame(`);
  for (let j = 0; j < cols; j++) {
    const values = section.rows.map((r) => rScalar(r[j]));
    lines.push(`  ${names[j]} = c(${values.join(', ')}),`);
  }
  // stringsAsFactors = FALSE keeps character columns as text (the pre-4.0
  // default that portable scripts still set). check.names = FALSE is only
  // needed when a header was back-ticked, so a non-syntactic name survives
  // verbatim instead of being make.names()-mangled.
  const needsCheckNames = names.some((n) => n.startsWith('`'));
  lines.push(`  stringsAsFactors = FALSE${needsCheckNames ? ',\n  check.names = FALSE' : ''}`);
  lines.push(')');
  return lines.join('\n');
}

// --- Public entry ----------------------------------------------------------

export interface RenderOptions {
  /**
   * Write numbers with a decimal COMMA in CSV and TSV (v2.7 Settings, S11) - what
   * a spreadsheet in a comma-decimal locale reads as numbers. CSV then separates
   * fields with `;`, the convention those locales use, because a comma can no
   * longer be both. The code formats ignore it: `1,5` is not a number in LaTeX,
   * MATLAB, Python or R.
   */
  decimalComma?: boolean;
}

/** Render a document (list of sections) to the chosen text format. */
export function renderTable(sections: readonly TableSection[], format: TableFormat, opts: RenderOptions = {}): string {
  const comma = opts.decimalComma === true;
  const names = varNames(sections);
  switch (format) {
    case 'csv':
      return sections.map((s) => sectionToDelimited(s, comma ? ';' : ',', comma)).join('\n\n');
    case 'tsv':
      return sections.map((s) => sectionToDelimited(s, '\t', comma)).join('\n\n');
    case 'latex':
      return sections.map(sectionToLatex).join('\n\n');
    case 'matlab':
      return sections.map((s, i) => sectionToMatlab(s, names[i]!)).join('\n\n');
    case 'python':
      return sections.map((s, i) => sectionToPython(s, names[i]!)).join('\n\n');
    case 'r':
      return sections.map((s, i) => sectionToR(s, names[i]!)).join('\n\n');
  }
}
