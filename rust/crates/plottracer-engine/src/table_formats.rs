//! Rust port of `engine/tableFormats.ts`: the one place a table of extracted values becomes CSV, TSV, LaTeX, MATLAB,
//! Python or R text. `csv_export` builds the sections (what the columns are); this decides the syntax, so export
//! parity is a rendering choice rather than a second copy of every per-chart-type builder.
//!
//! A document is a list of sections, each an optionally titled table, so derived data stays separate from the
//! record (tenet 9): the traced points are one section, a curve fit's summary and sampled curve are their own.
//! MATLAB and Python must survive a non-numeric cell (a bar's label, a categorical X): Python quotes it, MATLAB
//! drops to a cell array `{...}` when any cell is text.

use plottracer_core::model::math_functions::js;

/// A cell: text or a number.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Text(String),
    Num(f64),
}

impl Cell {
    /// `String(cell)`.
    fn to_js_string(&self) -> String {
        match self {
            Cell::Text(s) => s.clone(),
            Cell::Num(n) => js::number_to_string(*n),
        }
    }
    fn is_numeric(&self) -> bool {
        matches!(self, Cell::Num(_))
    }
    fn is_empty_text(&self) -> bool {
        matches!(self, Cell::Text(s) if s.is_empty())
    }
}

/// One titled table within an exported document. Rows may be shorter than the header; a missing cell is what the
/// TypeScript reads as `undefined`.
#[derive(Debug, Clone, PartialEq)]
pub struct TableSection {
    /// Shown above the table (a label line or comment). `None` (or empty) for the sole or main table.
    pub title: Option<String>,
    pub header: Vec<Cell>,
    pub rows: Vec<Vec<Cell>>,
}

impl TableSection {
    /// The title when it is truthy, as `if (section.title)` reads it.
    fn title(&self) -> Option<&str> {
        self.title.as_deref().filter(|t| !t.is_empty())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableFormat {
    Csv,
    Tsv,
    Latex,
    Matlab,
    Python,
    R,
}

impl TableFormat {
    /// The format's id as the TypeScript spells it.
    pub fn id(self) -> &'static str {
        match self {
            TableFormat::Csv => "csv",
            TableFormat::Tsv => "tsv",
            TableFormat::Latex => "latex",
            TableFormat::Matlab => "matlab",
            TableFormat::Python => "python",
            TableFormat::R => "r",
        }
    }

    pub fn from_id(id: &str) -> Option<TableFormat> {
        Some(match id {
            "csv" => TableFormat::Csv,
            "tsv" => TableFormat::Tsv,
            "latex" => TableFormat::Latex,
            "matlab" => TableFormat::Matlab,
            "python" => TableFormat::Python,
            "r" => TableFormat::R,
            _ => return None,
        })
    }

    /// `TABLE_FORMAT_EXTENSION`: drives the save dialog and the default filename.
    pub fn extension(self) -> &'static str {
        match self {
            TableFormat::Csv => "csv",
            TableFormat::Tsv => "tsv",
            TableFormat::Latex => "tex",
            TableFormat::Matlab => "m",
            TableFormat::Python => "py",
            TableFormat::R => "R",
        }
    }
}

/// `s.replace(/[\r\n]+/g, with)`.
fn collapse_newlines(s: &str, with: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_run = false;
    for c in s.chars() {
        if c == '\r' || c == '\n' {
            if !in_run {
                out.push_str(with);
                in_run = true;
            }
        } else {
            out.push(c);
            in_run = false;
        }
    }
    out
}

/// Collapse newlines so a value is safe inside a single-line comment (LaTeX `%`, MATLAB `%`, Python `#`): an
/// embedded newline would otherwise break out of the comment and turn the tail into live code.
fn comment_safe(value: &Cell) -> String {
    collapse_newlines(&value.to_js_string(), " ")
}

// CSV / TSV

/// Cells a spreadsheet would execute rather than display: a leading `=`, `+`, `-` or `@` (and tab or CR) makes
/// Excel, LibreOffice and Sheets read a formula, and labels come verbatim from other people's files. A single
/// quote prefix is the standard, lossless fix. Never applied to numbers.
fn neutralize_formula(s: String) -> String {
    match s.chars().next() {
        Some('=' | '+' | '-' | '@' | '\t' | '\r') => format!("'{s}"),
        _ => s,
    }
}

/// RFC 4180 minimal escaping against whichever delimiter is in use. Only a number takes the decimal comma; text
/// such as "v1.2" is the user's and stays as written.
fn escape_delimited(value: &Cell, delimiter: &str, decimal_comma: bool) -> String {
    let raw = value.to_js_string();
    let s = if value.is_numeric() {
        if decimal_comma { raw.replacen('.', ",", 1) } else { raw }
    } else {
        neutralize_formula(raw)
    };
    if s.contains(delimiter) || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

/// The title is a live first-column cell here (behind no comment marker), and section titles are series names that
/// importers take verbatim from foreign files, so it gets newline collapsing and formula neutralization. Not quoting
/// it is a recorded decision: the title line is a block label, and the defect was row injection, not field splitting.
fn section_to_delimited(section: &TableSection, delimiter: &str, decimal_comma: bool) -> String {
    let mut lines = Vec::new();
    if let Some(t) = section.title() {
        lines.push(neutralize_formula(collapse_newlines(t, " ")));
    }
    for row in std::iter::once(&section.header).chain(section.rows.iter()) {
        lines.push(row.iter().map(|c| escape_delimited(c, delimiter, decimal_comma)).collect::<Vec<_>>().join(delimiter));
    }
    lines.join("\n")
}

// LaTeX

/// The MATLAB, Python and LaTeX spellings of the non-finite doubles (R has its own); a single Infinity written as
/// `Infinity` made a whole exported script unparseable.
fn non_finite(n: f64, inf: &str, neg_inf: &str, nan: &str) -> Option<String> {
    if n.is_nan() {
        Some(nan.into())
    } else if n == f64::INFINITY {
        Some(inf.into())
    } else if n == f64::NEG_INFINITY {
        Some(neg_inf.into())
    } else {
        None
    }
}

/// Escape the TeX specials in a single pass, so `a\b` does not re-escape the inserted commands.
fn escape_latex(value: &Cell) -> String {
    match value {
        Cell::Num(n) => non_finite(*n, "$\\infty$", "$-\\infty$", "NaN").unwrap_or_else(|| js::number_to_string(*n)),
        Cell::Text(s) => {
            let mut out = String::with_capacity(s.len());
            for c in s.chars() {
                match c {
                    '\\' => out.push_str("\\textbackslash{}"),
                    '&' => out.push_str("\\&"),
                    '%' => out.push_str("\\%"),
                    '$' => out.push_str("\\$"),
                    '#' => out.push_str("\\#"),
                    '_' => out.push_str("\\_"),
                    '{' => out.push_str("\\{"),
                    '}' => out.push_str("\\}"),
                    '~' => out.push_str("\\textasciitilde{}"),
                    '^' => out.push_str("\\textasciicircum{}"),
                    c => out.push(c),
                }
            }
            out
        }
    }
}

fn section_to_latex(section: &TableSection) -> String {
    // Right-align a column whose body cells are all numeric (or blank), else left.
    let col_spec: String = (0..section.header.len())
        .map(|i| {
            let numeric = section.rows.iter().all(|r| match r.get(i) {
                None => true,
                Some(c) => c.is_empty_text() || c.is_numeric(),
            });
            if numeric { 'r' } else { 'l' }
        })
        .collect();
    let mut lines = Vec::new();
    if let Some(t) = section.title() {
        lines.push(format!("% {}", collapse_newlines(t, " ")));
    }
    lines.push(format!("\\begin{{tabular}}{{{col_spec}}}"));
    lines.push("\\hline".into());
    lines.push(section.header.iter().map(escape_latex).collect::<Vec<_>>().join(" & ") + " \\\\");
    lines.push("\\hline".into());
    for row in &section.rows {
        lines.push(row.iter().map(escape_latex).collect::<Vec<_>>().join(" & ") + " \\\\");
    }
    lines.push("\\hline".into());
    lines.push("\\end{tabular}".into());
    lines.join("\n")
}

// MATLAB / Python

/// The words Python, R and MATLAB keep for themselves, as a lower-cased title can spell them.
const RESERVED: [&str; 45] = [
    "and", "as", "assert", "async", "await", "break", "case", "catch", "class", "classdef", "continue", "def", "del", "elif", "else",
    "elseif", "end", "except", "finally", "for", "from", "function", "global", "if", "import", "in", "is", "lambda", "next", "nonlocal",
    "not", "or", "otherwise", "parfor", "pass", "persistent", "raise", "repeat", "return", "spmd", "switch", "try", "while", "with", "yield",
];

/// A safe MATLAB or Python identifier from a section title, or `fallback`.
fn var_name(title: Option<&str>, fallback: &str) -> String {
    let Some(title) = title else { return fallback.into() };
    let lower = title.to_lowercase();
    let mut id = String::with_capacity(lower.len());
    let mut in_run = false;
    for c in lower.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            id.push(c);
            in_run = false;
        } else if !in_run {
            id.push('_');
            in_run = true;
        }
    }
    let id = id.trim_matches('_');
    if RESERVED.contains(&id) {
        return format!("{id}_data");
    }
    if id.starts_with(|c: char| c.is_ascii_lowercase()) { id.to_string() } else { fallback.into() }
}

/// A newline cannot live inside a MATLAB single-quoted string (a syntax error, not an escape), so it collapses to a
/// space.
fn matlab_scalar(c: &Cell) -> String {
    match c {
        Cell::Num(n) => non_finite(*n, "Inf", "-Inf", "NaN").unwrap_or_else(|| js::number_to_string(*n)),
        Cell::Text(s) => format!("'{}'", collapse_newlines(s, " ").replace('\'', "''")),
    }
}

/// One variable per section, each its own: `Dose +` and `Dose -` are both `dose`, and the second assignment would write
/// over the first. A name taken straight from a title is kept before a numbered one is made up.
fn var_names(sections: &[TableSection]) -> Vec<String> {
    let wanted: Vec<String> = sections
        .iter()
        .enumerate()
        .map(|(i, s)| var_name(s.title(), &if i == 0 { "data".into() } else { format!("data{}", i + 1) }))
        .collect();
    let mut given: Vec<String> = Vec::with_capacity(wanted.len());
    for name in &wanted {
        let mut own = name.clone();
        let mut n = 2;
        while given.contains(&own) || (own != *name && wanted.contains(&own)) {
            own = format!("{name}_{n}");
            n += 1;
        }
        given.push(own);
    }
    given
}

fn section_to_matlab(section: &TableSection, name: &str) -> String {
    let all_numeric = section.rows.iter().all(|r| r.iter().all(|c| c.is_empty_text() || c.is_numeric()));
    let mut lines = Vec::new();
    if let Some(t) = section.title() {
        lines.push(format!("% {}", collapse_newlines(t, " ")));
    }
    lines.push(format!("% columns: {}", section.header.iter().map(comment_safe).collect::<Vec<_>>().join(", ")));
    if all_numeric {
        // A numeric matrix drops the header (a matrix cannot hold labels); a blank cell becomes NaN so column
        // positions stay aligned. Numbers go through matlab_scalar for the non-finite spellings.
        let rows: Vec<String> = section
            .rows
            .iter()
            .map(|r| r.iter().map(|c| if c.is_empty_text() { "NaN".into() } else { matlab_scalar(c) }).collect::<Vec<_>>().join(" "))
            .collect();
        lines.push(format!("{name} = ["));
        lines.push(rows.iter().map(|r| format!("    {r}")).collect::<Vec<_>>().join("\n"));
        lines.push("];".into());
    } else {
        // A cell array, so text columns survive.
        let rows: Vec<String> = std::iter::once(&section.header)
            .chain(section.rows.iter())
            .map(|r| r.iter().map(|c| if c.is_empty_text() { "[]".into() } else { matlab_scalar(c) }).collect::<Vec<_>>().join(", "))
            .collect();
        lines.push(format!("{name} = {{"));
        lines.push(rows.iter().map(|r| format!("    {r}")).collect::<Vec<_>>().join(";\n"));
        lines.push("};".into());
    }
    lines.join("\n")
}

/// Backslash first, then newlines (as `\n` and `\r`) and the quote, so an embedded newline cannot end the literal.
fn python_scalar(c: &Cell) -> String {
    match c {
        Cell::Text(s) if s.is_empty() => "None".into(),
        Cell::Num(n) => {
            non_finite(*n, "float('inf')", "float('-inf')", "float('nan')").unwrap_or_else(|| js::number_to_string(*n))
        }
        Cell::Text(s) => {
            format!("'{}'", s.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r").replace('\'', "\\'"))
        }
    }
}

fn section_to_python(section: &TableSection, name: &str) -> String {
    let mut lines = Vec::new();
    if let Some(t) = section.title() {
        lines.push(format!("# {}", collapse_newlines(t, " ")));
    }
    lines.push(format!("# columns: {}", section.header.iter().map(comment_safe).collect::<Vec<_>>().join(", ")));
    lines.push(format!("{name} = ["));
    // The header stays as the first row (Python lists hold mixed types), so the names travel with the data.
    for row in std::iter::once(&section.header).chain(section.rows.iter()) {
        lines.push(format!("    [{}],", row.iter().map(python_scalar).collect::<Vec<_>>().join(", ")));
    }
    lines.push("]".into());
    lines.join("\n")
}

// R (data.frame)

/// R reserved words and special constants, which can never be a bare column name.
const R_RESERVED: &[&str] = &[
    "if", "else", "repeat", "while", "function", "for", "in", "next", "break", "TRUE", "FALSE", "NULL", "Inf", "NaN",
    "NA", "NA_integer_", "NA_real_", "NA_complex_", "NA_character_",
];

/// A bare R name starts with a letter, or a dot not followed by a digit, then takes letters, digits, dot and
/// underscore; reserved words are never bare.
fn is_valid_r_name(name: &str) -> bool {
    let b = name.as_bytes();
    let start_ok = match b.first() {
        Some(c) if c.is_ascii_alphabetic() => true,
        Some(b'.') => !b.get(1).is_some_and(|c| c.is_ascii_digit()),
        _ => false,
    };
    start_ok && b[1..].iter().all(|c| c.is_ascii_alphanumeric() || *c == b'.' || *c == b'_') && !R_RESERVED.contains(&name)
}

/// A data.frame argument name from a header cell: bare when valid, back-ticked (verbatim) otherwise, or a
/// positional `V1`, `V2` for a blank header.
fn r_column_name(cell: &Cell, index: usize) -> String {
    let s = cell.to_js_string();
    if s.is_empty() {
        return format!("V{}", index + 1);
    }
    let flat = collapse_newlines(&s, " ");
    if is_valid_r_name(&flat) {
        return flat;
    }
    format!("`{}`", flat.replace('`', "\\`"))
}

/// R has literals for the non-finite doubles; `Infinity` is not valid R.
fn r_scalar(c: Option<&Cell>) -> String {
    match c {
        None => "NA".into(),
        Some(Cell::Text(s)) if s.is_empty() => "NA".into(),
        Some(Cell::Num(n)) => {
            if n.is_nan() {
                "NaN".into()
            } else if *n == f64::INFINITY {
                "Inf".into()
            } else if *n == f64::NEG_INFINITY {
                "-Inf".into()
            } else {
                js::number_to_string(*n)
            }
        }
        Some(Cell::Text(s)) => {
            format!("\"{}\"", s.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r").replace('"', "\\\""))
        }
    }
}

fn section_to_r(section: &TableSection, name: &str) -> String {
    let names: Vec<String> = section.header.iter().enumerate().map(|(j, h)| r_column_name(h, j)).collect();
    let mut lines = Vec::new();
    if let Some(t) = section.title() {
        lines.push(format!("# {}", collapse_newlines(t, " ")));
    }
    lines.push(format!("{name} <- data.frame("));
    for (j, n) in names.iter().enumerate() {
        let values: Vec<String> = section.rows.iter().map(|r| r_scalar(r.get(j))).collect();
        lines.push(format!("  {n} = c({}),", values.join(", ")));
    }
    // stringsAsFactors = FALSE keeps text columns as text; check.names = FALSE only when a header was back-ticked,
    // so a non-syntactic name survives verbatim instead of being mangled by make.names().
    let needs_check_names = names.iter().any(|n| n.starts_with('`'));
    lines.push(format!("  stringsAsFactors = FALSE{}", if needs_check_names { ",\n  check.names = FALSE" } else { "" }));
    lines.push(")".into());
    lines.join("\n")
}

/// `RenderOptions`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RenderOptions {
    /// Write numbers with a decimal comma in CSV and TSV, which a spreadsheet in a comma-decimal locale reads as
    /// numbers; CSV then separates fields with `;`. The code formats ignore it: `1,5` is not a number there.
    pub decimal_comma: bool,
}

/// Render a document (a list of sections) to the chosen text format.
pub fn render_table(sections: &[TableSection], format: TableFormat, opts: RenderOptions) -> String {
    let comma = opts.decimal_comma;
    let parts: Vec<String> = match format {
        TableFormat::Csv => sections.iter().map(|s| section_to_delimited(s, if comma { ";" } else { "," }, comma)).collect(),
        TableFormat::Tsv => sections.iter().map(|s| section_to_delimited(s, "\t", comma)).collect(),
        TableFormat::Latex => sections.iter().map(section_to_latex).collect(),
        TableFormat::Matlab => sections.iter().zip(var_names(sections)).map(|(s, name)| section_to_matlab(s, &name)).collect(),
        TableFormat::Python => sections.iter().zip(var_names(sections)).map(|(s, name)| section_to_python(s, &name)).collect(),
        TableFormat::R => sections.iter().zip(var_names(sections)).map(|(s, name)| section_to_r(s, &name)).collect(),
    };
    parts.join("\n\n")
}
