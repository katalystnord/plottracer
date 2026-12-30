//! The data table: one [`Sheet`] for each kind of record, built when the document changes, and one grid that draws
//! every sheet. A sheet says WHAT each cell is; the grid gives selecting, editing and deleting to all of them alike.

mod bar;
pub mod grid;
mod mosaic;
mod points;
mod spider;
mod tuples;

pub use bar::{notes, Notes};

use crate::cell_editor::Edit;
use crate::table_actions::NameOf;
use crate::workspace::Workspace;
use egui::Align;
use plottracer_engine::axes_type_configs::OutputPanel;
use plottracer_engine::calibration_session::CalibrationSession;
use plottracer_engine::export_assembly::error_columns_by_tuple;
use plottracer_core::model::export_precision::PrecisionMode;
use std::borrow::Cow;

pub(crate) const RELOAD: &str = "Press Calibrate to read this value again";

/// What a cell is about: a click acts on it, and it is marked when the selection stands on it.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Target {
    #[default]
    Nothing,
    /// One reading. `derived`: the spline's, which cannot be picked.
    Point { series: usize, pixel: usize, derived: bool },
    /// The value cell itself of the series worked on, outlined when picked.
    Value { series: usize, pixel: usize, derived: bool },
    Tuple { series: usize, tuple: usize },
    /// Several tuples that compete for one place: picked together.
    Tuples { series: usize, tuples: Vec<usize> },
    /// An empty slot the next click can fill.
    Slot { series: usize, tuple: Option<usize>, slot: usize },
    /// A series, where there is nothing to pick in it.
    Series(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ink {
    #[default]
    Normal,
    Secondary,
    Legend,
    Primary,
    /// Read by the spline: gray and italic.
    Derived,
    Faint,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cell {
    pub text: String,
    pub ink: Ink,
    pub target: Target,
    pub edit: Option<Edit>,
    pub tip: Option<Cow<'static, str>>,
    /// The tuple a cross behind the text deletes.
    pub remove: Option<(usize, usize)>,
}

impl Cell {
    fn text(text: impl Into<String>) -> Self {
        Cell { text: text.into(), ..Cell::default() }
    }

    fn ink(mut self, ink: Ink) -> Self {
        self.ink = ink;
        self
    }

    fn target(mut self, target: Target) -> Self {
        self.target = target;
        self
    }

    fn tip(mut self, tip: impl Into<Cow<'static, str>>) -> Self {
        self.tip = Some(tip.into());
        self
    }

    /// A name: a dash until it has one, and a click on it picks nothing (only its own double click opens it).
    fn name(of: NameOf, stored: &str, placeholder: String, tip: impl Into<Cow<'static, str>>) -> Self {
        let mut c = if stored.is_empty() { Cell::text("-").ink(Ink::Legend) } else { Cell::text(stored) };
        c.edit = Some(Edit::Name { of, stored: stored.to_string(), placeholder });
        c.tip(tip)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    /// The least width of what is in it, as the editable cells have.
    pub min: f32,
    pub align: Align,
    pub pad: (f32, f32),
    /// A rule at its left: a series starts here.
    pub rule: bool,
    /// What a screen reader calls it.
    pub title: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Head {
    pub col: usize,
    pub span: usize,
    /// Rows of the heading it takes.
    pub tall: usize,
    pub text: String,
    pub ink: Ink,
    pub strong: bool,
    pub align: Align,
    pub swatch: Option<[f64; 3]>,
    /// A click on it picks this whole series.
    pub series: Option<usize>,
}

impl Head {
    fn new(col: usize, text: impl Into<String>, align: Align) -> Self {
        Head { col, span: 1, tall: 1, text: text.into(), ink: Ink::Normal, strong: true, align, swatch: None, series: None }
    }

    fn light(mut self) -> Self {
        self.ink = Ink::Legend;
        self.strong = false;
        self
    }
}

enum Body {
    Points(points::Points),
    Cells(Vec<Vec<Cell>>),
}

/// One table, ready to be drawn.
pub struct Sheet {
    pub id: &'static str,
    pub columns: Vec<Column>,
    pub heads: Vec<Vec<Head>>,
    pub rows: usize,
    /// The spreadsheet's look: a frame of its own height, its heading and row numbers staying in view.
    pub boxed: bool,
    /// Nothing has been read yet, so the way to start is said under it.
    pub empty: bool,
    body: Body,
}

impl Sheet {
    pub fn cell(&self, row: usize, col: usize) -> Cow<'_, Cell> {
        match &self.body {
            Body::Points(p) => Cow::Owned(p.cell(row, col)),
            Body::Cells(rows) => rows.get(row).and_then(|r| r.get(col)).map_or_else(|| Cow::Owned(Cell::default()), Cow::Borrowed),
        }
    }

    /// What stands for the cell's text where the cell is a plain number and nothing more: its width can be remembered.
    fn number(&self, row: usize, col: usize) -> Option<(u64, bool)> {
        match &self.body {
            Body::Points(p) => p.number(row, col),
            Body::Cells(_) => None,
        }
    }

    /// Whether this column has a cell to type in, which needs its room; a column of dashes takes no more than its heading.
    fn typed_in(&self, col: usize) -> bool {
        match &self.body {
            Body::Points(_) => self.rows > 0,
            Body::Cells(rows) => rows.iter().any(|r| r.get(col).is_some_and(|c| c.edit.is_some())),
        }
    }

    /// What a press beside the values of a row is about.
    pub fn row_target(&self, row: usize) -> Target {
        match &self.body {
            Body::Points(p) => p.row_target(row),
            Body::Cells(_) => self.cell(row, 0).target.clone(),
        }
    }

    /// Any row with a derived value, for the line that says what the italics mean.
    pub fn has_derived(&self) -> bool {
        matches!(&self.body, Body::Points(p) if p.has_derived())
    }

    /// Any value the user typed.
    pub fn has_supplied(&self) -> bool {
        match &self.body {
            Body::Points(p) => p.has_supplied(),
            Body::Cells(rows) => self.id == "spider" && rows.iter().flatten().any(|c| c.text.starts_with('[')),
        }
    }
}

/// The table of the figure as it stands. None for a heatmap, whose matrix has its own.
pub fn build(w: &mut Workspace) -> Option<Sheet> {
    let greyed = w.session.shows_last_calibration();
    w.session.quiet().read_with_last_calibration(|s| {
        Some(match s.get_config().output_panel {
            Some(OutputPanel::Heatmap) => return None,
            Some(OutputPanel::Bins) => tuples::bins(s),
            Some(OutputPanel::Spider) => spider::sheet(s, greyed),
            Some(OutputPanel::Bar) => bar::sheet(s, greyed),
            Some(OutputPanel::Tiles) => mosaic::sheet(s),
            None if s.has_slots() => tuples::sheet(s, greyed),
            None => points::sheet(s, greyed),
        })
    })
}

/// A series' error columns for a table with one row for each tuple: the export asks the same function.
fn errors_of(s: &CalibrationSession, series: usize) -> (Vec<String>, Vec<Vec<Option<f64>>>) {
    error_columns_by_tuple(s, series, PrecisionMode::Auto).map_or_else(Default::default, |e| (e.labels, e.values))
}

/// An error value: blank, never 0, where that side was not captured.
fn error_text(v: Option<f64>) -> String {
    v.map(crate::format::fmt_value).unwrap_or_default()
}

/// An error's cell: typed over, its cap moves on the figure. Only the series worked on is edited.
fn error_cell(s: &CalibrationSession, series: usize, tuple: usize, column: usize, shown: Option<f64>, greyed: bool) -> Cell {
    if series == s.get_active_dataset_index() { error_edit(tuple, column, shown, greyed) } else { Cell::text(error_text(shown)) }
}

fn error_edit(tuple: usize, column: usize, shown: Option<f64>, greyed: bool) -> Cell {
    let mut cell = Cell::text(error_text(shown));
    if greyed {
        cell.tip = Some(RELOAD.into());
        return cell;
    }
    let seed = shown.map(crate::format::edit_seed).unwrap_or_default();
    cell.edit = Some(Edit::Value { at: crate::table_actions::ValueOf::Error { tuple, column }, seed });
    cell.tip = Some(if shown.is_some() { "Double-click to edit - moves this end of the error bar on the figure" } else { "Double-click to type where this end stands" }.into());
    cell
}

fn capitalized(noun: &str) -> String {
    let mut c = noun.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str())
}
