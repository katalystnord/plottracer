//! Places to check (`panels/PlacesToCheck.tsx`): every place an automatic reader was unsure about, listed while the
//! user puts it right, each a click away.

use crate::app::PlotTracerApp;
use crate::card::small;
use crate::theme;
use crate::widgets::name;
use crate::workspace::Workspace;
use egui::{Align, Atom, Button, Layout, RichText, Ui};
use plottracer_core::algorithms::find_lines::geom::js as v8;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceSort {
    Bridge,
    Split,
    End,
    Unresolved,
    Overlap,
    Markers,
    Label,
    ErrorBars,
    /// A series as a whole could not be read; placed at its legend entry.
    Legend,
    /// A line its line style, or bars their fill, could not give to a series.
    Style,
    Shape,
    /// Where the figure and the record disagree.
    Check,
}

/// The control that listed a place, where pressing it again replaces its own entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListedBy {
    FindErrorBars,
    /// Check against the figure.
    Check,
    /// Auto-extract's "press Find error bars" for this series, taken away once that series' error bars are recorded.
    ErrorBarsSeen(String),
}

/// How a place is said, given the names its lines have now.
pub type Say = Arc<dyn Fn(&str) -> String + Send + Sync>;

#[derive(Clone)]
pub struct LinePlace {
    pub id: usize,
    pub sort: PlaceSort,
    /// Image pixels.
    pub at: [f64; 2],
    /// The found lines it is about. A line keeps its id through every edit; its name does not.
    pub line_ids: Vec<f64>,
    pub say: Say,
    pub from: Option<ListedBy>,
    /// The markers on the line, in its order: what "Keep only the markers" makes its points.
    pub markers: Vec<[f64; 2]>,
}

impl LinePlace {
    pub fn new(sort: PlaceSort, at: [f64; 2], text: impl Into<String>) -> Self {
        let text = text.into();
        LinePlace { id: 0, sort, at, line_ids: Vec::new(), say: Arc::new(move |_| text.clone()), from: None, markers: Vec::new() }
    }

    pub fn about(sort: PlaceSort, at: [f64; 2], line_ids: Vec<f64>, say: impl Fn(&str) -> String + Send + Sync + 'static) -> Self {
        LinePlace { id: 0, sort, at, line_ids, say: Arc::new(say), from: None, markers: Vec::new() }
    }

    pub fn from(mut self, by: ListedBy) -> Self {
        self.from = Some(by);
        self
    }
}

/// `more` after `list`, each with an id after those already used: places are taken out as they are done, so the count
/// is not a free id.
pub fn append_places(list: &mut Vec<LinePlace>, more: Vec<LinePlace>) {
    let next = list.iter().map(|p| p.id + 1).max().unwrap_or(0);
    list.extend(more.into_iter().enumerate().map(|(k, p)| LinePlace { id: next + k, ..p }));
}

impl Workspace {
    /// The place's sentence, with its lines' names as they are now.
    pub fn place_text(&self, p: &LinePlace) -> String {
        let names: Vec<String> = p.line_ids.iter().flat_map(|&id| self.session.series_names_for_line(id)).collect();
        (p.say)(&names.join(", "))
    }

    /// The markers of the lines at these places become their points; those between them go. One step to undo.
    pub fn keep_only_markers(&mut self, places: &[usize]) {
        let (chosen, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.extraction.places).into_iter().partition(|p| places.contains(&p.id) && !p.markers.is_empty());
        self.extraction.places = rest;
        let mut changed = false;
        for p in chosen {
            let line = (0..self.session.series_count()).find(|&i| self.session.found_line_id(i as i64).is_some_and(|id| p.line_ids.contains(&id)));
            if let Some(i) = line {
                self.session.set_line_markers(i, &p.markers);
                changed = true;
            }
        }
        if changed {
            self.clear_selection();
            self.commit();
        }
    }

    /// Take the view there, and make the line there the active one.
    pub fn go_to_place(&mut self, at: [f64; 2]) {
        self.center_on(at[0], at[1], 3.0);
        let mut best: Option<(usize, f64)> = None;
        for i in 0..self.session.series_count() {
            for p in self.session.get_line_points(i as i64).unwrap_or_default() {
                let d = v8::hypot(&[p.x - at[0], p.y - at[1]]);
                if best.is_none_or(|(_, b)| d < b) {
                    best = Some((i, d));
                }
            }
        }
        if let Some((i, _)) = best {
            self.session.set_active_dataset(i as i64);
        }
        self.clear_selection();
    }
}

impl PlotTracerApp {
    /// The list, for the sidebar; nothing when there is nothing to check.
    pub(crate) fn places_to_check(&mut self, ui: &mut Ui) {
        if self.w.extraction.places.is_empty() {
            return;
        }
        let said: Vec<(usize, [f64; 2], String, bool)> = self.w.extraction.places.iter().map(|p| (p.id, p.at, self.w.place_text(p), !p.markers.is_empty())).collect();
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Places to check ({})", said.len())).font(theme::bold(theme::REGULAR)));
            if ui.small_button("Clear").on_hover_text("Close the list - every place has been checked").clicked() {
                self.w.extraction.places.clear();
            }
        });
        ui.label(small("Click a place to go there. Put a line right with Cut (rail), Join with, or Move selected points; tick a place once it is right.").color(theme::TEXT_LEGEND));
        let marked: Vec<usize> = said.iter().filter(|(_, _, _, markers)| *markers).map(|(id, ..)| *id).collect();
        if marked.len() > 1 {
            let keep = Button::new(RichText::new(format!("Keep only the markers of all {} lines", marked.len())).size(theme::SMALL));
            let tip = "Make the middles of the markers each of these lines' points, and drop the points between them. One Undo brings them all back.";
            if ui.add(keep).on_hover_text(tip).clicked() {
                self.w.keep_only_markers(&marked);
            }
        }
        egui::ScrollArea::vertical().id_salt("places-to-check").max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (id, at, text, markers) in &said {
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let done = ui.small_button("\u{2713}");
                    name(ui, &done, "Checked");
                    if done.on_hover_text("This place is right now - take it off the list").clicked() {
                        self.w.extraction.places.retain(|p| p.id != *id);
                    }
                    let go = Button::new((RichText::new(text).size(theme::SMALL).color(theme::TEXT), Atom::grow())).fill(egui::Color32::TRANSPARENT).stroke((1.0, theme::BORDER)).wrap();
                    ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                        if ui.add(go).on_hover_text("Go to this place on the figure").clicked() {
                            self.w.go_to_place(*at);
                        }
                        if *markers {
                            let keep = Button::new(RichText::new("Keep only the markers").size(theme::SMALL));
                            let tip = "Make the middles of the markers this line's points, and drop the points between them. Undo brings them back.";
                            if ui.with_layout(Layout::left_to_right(Align::Min), |ui| ui.add(keep)).inner.on_hover_text(tip).clicked() {
                                self.w.keep_only_markers(&[*id]);
                            }
                        }
                    });
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_added_after_one_was_ticked_gets_an_id_of_its_own() {
        let place = || LinePlace::new(PlaceSort::End, [0.0, 0.0], "x");
        let mut list = Vec::new();
        append_places(&mut list, vec![place(), place()]);
        list.retain(|p| p.id != 0);
        append_places(&mut list, vec![place()]);
        assert_eq!(list.iter().map(|p| p.id).collect::<Vec<_>>(), [1, 2]);
    }
}
