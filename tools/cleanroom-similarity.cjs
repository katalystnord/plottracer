/*
 * Code similarity by token fingerprints (winnowing, as in MOSS: Schleimer, Wilkerson and Aiken, 2003).
 *
 * Used for the clean-room rewrite (docs/cleanroom/README.md, step 4): how much of a new file's token
 * sequence also occurs in a reference file or a whole reference corpus, with identifiers, strings and
 * numbers normalized, so renaming variables or reformatting does not hide a copy.
 *
 * Usage:
 *   node tools/cleanroom-similarity.cjs <pairs.json>
 * pairs.json: { "corpus": ["<dir of .js/.ts files>", ...],
 *               "pairs": [{ "label": "...", "file": "<path>", "refs": ["<path>", ...] }, ...] }
 * Prints one JSON line per pair: the share of the file's fingerprints found in each ref, the longest run of
 * identical normalized tokens, and the same two numbers for the three corpus files that match it best.
 */
'use strict';
const fs = require('fs');
const path = require('path');
const ts = require('typescript');

const K = 12; // tokens per k-gram: shorter runs are common idiom (a loop header, a property access chain)
const W = 8; // winnowing window: any shared run of K + W - 1 tokens is guaranteed to be detected

/** Normalized token stream: types and comments stripped, identifiers/strings/numbers reduced to their kind. */
function tokens(file) {
  let text = fs.readFileSync(file, 'utf8');
  if (file.endsWith('.ts') || file.endsWith('.tsx')) {
    text = ts.transpileModule(text, {
      compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext, removeComments: true },
      fileName: file,
    }).outputText;
  }
  const scanner = ts.createScanner(ts.ScriptTarget.Latest, true, ts.LanguageVariant.Standard, text);
  const out = [];
  const pos = [];
  let prev = ts.SyntaxKind.Unknown;
  // Template strings: after the `}` that closes a `${...}`, the scanner must be told to resume the string,
  // or it reads the rest of the file as one literal. Track brace depth per open template.
  let depth = 0;
  const templateDepths = [];
  for (let kind = scanner.scan(); kind !== ts.SyntaxKind.EndOfFileToken; kind = scanner.scan()) {
    if (kind === ts.SyntaxKind.OpenBraceToken) depth++;
    else if (kind === ts.SyntaxKind.CloseBraceToken) {
      if (templateDepths.length && templateDepths[templateDepths.length - 1] === depth) {
        kind = scanner.reScanTemplateToken(false);
        if (kind === ts.SyntaxKind.TemplateTail) templateDepths.pop();
      } else depth--;
    } else if (kind === ts.SyntaxKind.TemplateHead) templateDepths.push(depth);
    // A slash after an operator or an opening bracket starts a regular expression, not a division.
    if ((kind === ts.SyntaxKind.SlashToken || kind === ts.SyntaxKind.SlashEqualsToken) && !afterValue(prev)) {
      kind = scanner.reScanSlashToken();
    }
    if (kind === ts.SyntaxKind.Identifier || kind === ts.SyntaxKind.PrivateIdentifier) out.push('I');
    else if (kind === ts.SyntaxKind.NumericLiteral || kind === ts.SyntaxKind.BigIntLiteral) out.push('N');
    else if (
      kind === ts.SyntaxKind.StringLiteral ||
      kind === ts.SyntaxKind.NoSubstitutionTemplateLiteral ||
      kind === ts.SyntaxKind.TemplateHead ||
      kind === ts.SyntaxKind.TemplateMiddle ||
      kind === ts.SyntaxKind.TemplateTail ||
      kind === ts.SyntaxKind.RegularExpressionLiteral
    )
      out.push('S');
    else out.push(String(kind));
    pos.push(scanner.getTokenStart());
    prev = kind;
  }
  out.pos = pos;
  out.text = text;
  return out;
}

function afterValue(kind) {
  return (
    kind === ts.SyntaxKind.Identifier ||
    kind === ts.SyntaxKind.NumericLiteral ||
    kind === ts.SyntaxKind.StringLiteral ||
    kind === ts.SyntaxKind.CloseParenToken ||
    kind === ts.SyntaxKind.CloseBracketToken ||
    kind === ts.SyntaxKind.CloseBraceToken ||
    kind === ts.SyntaxKind.ThisKeyword
  );
}

/** 32-bit FNV-1a over a k-gram of tokens. */
function hashGram(toks, start) {
  let h = 0x811c9dc5;
  for (let i = start; i < start + K; i++) {
    const t = toks[i];
    for (let j = 0; j < t.length; j++) {
      h ^= t.charCodeAt(j);
      h = Math.imul(h, 0x01000193) >>> 0;
    }
    h ^= 0x7c;
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h;
}

/** Winnowed fingerprint set: the minimum hash of every window of W consecutive k-gram hashes. */
function fingerprints(toks) {
  const hashes = [];
  for (let i = 0; i + K <= toks.length; i++) hashes.push(hashGram(toks, i));
  const fp = new Set();
  if (hashes.length === 0) return fp;
  if (hashes.length < W) {
    fp.add(Math.min(...hashes));
    return fp;
  }
  for (let i = 0; i + W <= hashes.length; i++) {
    let m = hashes[i];
    for (let j = i + 1; j < i + W; j++) if (hashes[j] < m) m = hashes[j];
    fp.add(m);
  }
  return fp;
}

function containment(fpA, fpB) {
  if (fpA.size === 0) return 0;
  let n = 0;
  for (const h of fpA) if (fpB.has(h)) n++;
  return n / fpA.size;
}

/** Longest common contiguous run of normalized tokens (dynamic programming, two rows). */
function longestRun(a, b) {
  return longestRunAt(a, b).length;
}

function longestRunAt(a, b) {
  let best = 0;
  let endA = 0;
  let endB = 0;
  let prevRow = new Int32Array(b.length + 1);
  let row = new Int32Array(b.length + 1);
  for (let i = 1; i <= a.length; i++) {
    for (let j = 1; j <= b.length; j++) {
      row[j] = a[i - 1] === b[j - 1] ? prevRow[j - 1] + 1 : 0;
      if (row[j] > best) {
        best = row[j];
        endA = i;
        endB = j;
      }
    }
    [prevRow, row] = [row, prevRow];
    row.fill(0);
  }
  return { length: best, endA, endB };
}

/**
 * Every maximal shared run of at least `min` tokens, longest first, each region of `a` reported once: what
 * SHOW=all prints, so a reviewer reads all the shared text and not only the longest passage.
 */
function allRuns(a, b, min) {
  const runs = [];
  let prevRow = new Int32Array(b.length + 1);
  let row = new Int32Array(b.length + 1);
  for (let i = 1; i <= a.length; i++) {
    for (let j = 1; j <= b.length; j++) row[j] = a[i - 1] === b[j - 1] ? prevRow[j - 1] + 1 : 0;
    // A run ends at (i, j) when the next pair of tokens differs.
    for (let j = 1; j <= b.length; j++) {
      const len = row[j];
      if (len >= min && (i === a.length || j === b.length || a[i] !== b[j])) runs.push({ length: len, endA: i, endB: j });
    }
    [prevRow, row] = [row, prevRow];
    row.fill(0);
  }
  runs.sort((x, y) => y.length - x.length);
  const covered = new Uint8Array(a.length);
  return runs.filter((r) => {
    for (let k = r.endA - r.length; k < r.endA; k++) if (covered[k]) return false;
    for (let k = r.endA - r.length; k < r.endA; k++) covered[k] = 1;
    return true;
  });
}

/** The source text a token run covers (types already stripped for .ts files). */
function snippet(toks, end, length) {
  if (!length) return '';
  const from = toks.pos[end - length];
  const to = end < toks.pos.length ? toks.pos[end] : toks.text.length;
  return toks.text.slice(from, to).replace(/\s+/g, ' ').slice(0, 400);
}

function walk(dir) {
  const files = [];
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    if (e.name === 'node_modules' || e.name.startsWith('.')) continue;
    const p = path.join(dir, e.name);
    if (e.isDirectory()) files.push(...walk(p));
    else if (/\.(js|ts)$/.test(e.name) && !e.name.endsWith('.min.js') && !e.name.endsWith('.d.ts')) files.push(p);
  }
  return files;
}

function main() {
  const spec = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
  // Every corpus file separately: a whole-corpus fingerprint set matches common idiom in any file (our own
  // original files reach about 25% against it), so the useful question is which single files match best.
  const corpus = [];
  for (const dir of spec.corpus || []) {
    for (const f of walk(dir)) {
      const toks = tokens(f);
      corpus.push({ file: f, toks, fp: fingerprints(toks) });
    }
  }
  for (const pair of spec.pairs) {
    const toks = tokens(pair.file);
    const fp = fingerprints(toks);
    const refs = (pair.refs || []).map((r) => {
      // A file can be absent from an older release (v4.7 has no axesBase.js): report it rather than stop.
      if (!fs.existsSync(r)) return { ref: r, missing: true, containment: 0, longestRun: 0 };
      const rt = tokens(r);
      const run = longestRunAt(toks, rt);
      const out = { ref: r, containment: Number(containment(fp, fingerprints(rt)).toFixed(3)), longestRun: run.length };
      if (process.env.SHOW) Object.assign(out, { ours: snippet(toks, run.endA, run.length), theirs: snippet(rt, run.endB, run.length) });
      if (process.env.SHOW === 'all')
        out.runs = allRuns(toks, rt, Number(process.env.MIN_RUN || 20)).map((x) => ({ length: x.length, ours: snippet(toks, x.endA, x.length), theirs: snippet(rt, x.endB, x.length) }));
      return out;
    });
    const top = corpus
      .map((c) => ({ c, share: containment(fp, c.fp) }))
      .sort((a, b) => b.share - a.share)
      .slice(0, 3)
      .map(({ c, share }) => {
        const run = longestRunAt(toks, c.toks);
        const out = { ref: c.file, containment: Number(share.toFixed(3)), longestRun: run.length };
        if (process.env.SHOW) Object.assign(out, { ours: snippet(toks, run.endA, run.length), theirs: snippet(c.toks, run.endB, run.length) });
        return out;
      });
    const out = { label: pair.label, file: pair.file, tokens: toks.length, fingerprints: fp.size, refs, corpusTop: top };
    process.stdout.write(JSON.stringify(out) + '\n');
  }
}

if (require.main === module) main();
module.exports = { tokens, fingerprints, containment, longestRun, longestRunAt, allRuns };
