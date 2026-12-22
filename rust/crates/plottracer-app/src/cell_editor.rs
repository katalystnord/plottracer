//! The one editor for every cell of every table (`ui/src/panels/EditableCell.tsx`).
//!
//! At rest a cell is plain text over a dashed rule: a double click opens it. Enter or a press anywhere else keeps what
//! was typed, Escape puts back what was there. The editor takes the cell's own box, so opening it moves nothing.

use crate::table_actions::{NameOf, ValueOf};
use crate::theme;
use crate::widgets::name;
use crate::workspace::Workspace;
use egui::{Align, FontId, Id, Key, Margin, Rect, Stroke, TextEdit, Ui};

/// What a double click on a cell opens.
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    Value { at: ValueOf, seed: String },
    Name { of: NameOf, stored: String, placeholder: String },
}

impl Edit {
    /// The same thing being edited, whatever it reads just now.
    fn same(&self, other: &Edit) -> bool {
        match (self, other) {
            (Edit::Value { at: a, .. }, Edit::Value { at: b, .. }) => a == b,
            (Edit::Name { of: a, .. }, Edit::Name { of: b, .. }) => a == b,
            _ => false,
        }
    }
}

/// The open editor.
#[derive(Debug, Clone)]
pub struct Editing {
    pub row: usize,
    pub col: usize,
    what: Edit,
    text: String,
    focused: bool,
}

impl Editing {
    /// The editor on a point's first number, wherever the table shows it.
    pub fn of_point(sheet: &crate::tables::Sheet, pixel: usize) -> Option<Self> {
        let is_it = |e: &Edit| matches!(e, Edit::Value { at: ValueOf::Point { pixel: p, dim: 0 }, .. } if *p == pixel);
        let cells = (0..sheet.rows).flat_map(|r| (0..sheet.columns.len()).map(move |c| (r, c)));
        cells.into_iter().find_map(|(r, c)| Some(Editing::open(r, c, sheet.cell(r, c).edit.clone().filter(is_it)?)))
    }

    pub fn open(row: usize, col: usize, what: Edit) -> Self {
        let text = match &what {
            Edit::Value { seed, .. } => seed.clone(),
            Edit::Name { stored, .. } => stored.clone(),
        };
        Editing { row, col, what, text, focused: false }
    }

    /// Whether the cell it was opened on still holds the same thing: an undo or another figure can take it away.
    pub fn still_on(&self, cell: Option<&Edit>) -> bool {
        cell.is_some_and(|c| self.what.same(c))
    }

    /// Keep what was typed.
    pub fn finish(self, w: &mut Workspace) {
        match self.what {
            // opened and closed is not a reading: only a changed number is one
            Edit::Value { at, seed } if self.text != seed => w.commit_value(at, &self.text),
            Edit::Name { stored, .. } if self.text != stored => w.commit(),
            _ => {}
        }
    }

    /// Put back what was there. A name was written through as it was typed, so it is written back.
    fn cancel(self, w: &mut Workspace) {
        if let Edit::Name { of, stored, .. } = self.what {
            if self.text != stored {
                w.write_name(of, &stored);
            }
        }
    }

    /// Draw it in the cell's box. Returns None once it has closed.
    pub fn show(mut self, ui: &mut Ui, cell: Rect, font: FontId, align: Align, w: &mut Workspace) -> Option<Self> {
        let hint = match &self.what {
            Edit::Name { placeholder, .. } => placeholder.clone(),
            Edit::Value { .. } => String::new(),
        };
        let shown = if self.text.is_empty() { &hint } else { &self.text };
        // wider than its cell only when what is typed is
        let need = ui.painter().layout_no_wrap(shown.clone(), font.clone(), theme::TEXT).size().x + 10.0;
        let grow = (need - cell.width()).max(0.0);
        let rect = if align == Align::Max { Rect::from_min_max(cell.min - egui::vec2(grow, 0.0), cell.max) } else { Rect::from_min_max(cell.min, cell.max + egui::vec2(grow, 0.0)) };
        ui.painter().rect(rect, 2.0, theme::BG_PRIMARY, Stroke::new(1.0, theme::PRIMARY), egui::StrokeKind::Inside);
        let before = self.text.clone();
        let edit = TextEdit::singleline(&mut self.text)
            .id(Id::unique("cell-editor"))
            .font(font)
            .hint_text(hint)
            .align(egui::Align2([align, Align::Center]))
            .event_filter(egui::EventFilter { escape: true, horizontal_arrows: true, vertical_arrows: true, tab: false })
            .margin(Margin::symmetric(3, 0))
            .frame(egui::Frame::NONE)
            .desired_width(rect.width());
        let r = ui.put(rect, edit);
        name(ui, &r, "Edit cell");
        if !self.focused {
            r.request_focus();
            self.focused = true;
            return Some(self);
        }
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.text.clone_from(&before);
            self.cancel(w);
            return None;
        }
        if self.text != before {
            if let Edit::Name { of, .. } = self.what {
                w.write_name(of, &self.text);
            }
        }
        if !r.has_focus() {
            self.finish(w);
            return None;
        }
        Some(self)
    }
}
