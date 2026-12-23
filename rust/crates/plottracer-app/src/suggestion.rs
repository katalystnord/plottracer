//! The graph type suggestion (`takeSuggestion` in `Workspace.tsx`): the classifiers look at a figure as soon as it is
//! opened, and again once it is captured. Their answer is the green card in the graph type picker. It also switches
//! the type in use, but only while nothing has been done to the figure and no type was picked by hand.
//!
//! No suggestion is an answer too, and so is a model that is missing: nothing is shown, and the type is picked by hand.

use crate::app::PlotTracerApp;
use crate::workspace::Workspace;
#[cfg(not(target_arch = "wasm32"))]
use plottracer_models::{reader::About, Models, Pending, Picture};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Opened,
    Captured,
}

/// The figure's own side of it.
#[derive(Debug, Default)]
pub struct Suggestion {
    /// The type to outline green in the picker.
    pub shown: Option<String>,
    /// How many times the classifiers have answered, whatever they said.
    pub answered: usize,
    /// The user picked a type for this figure: a suggestion never overrides that.
    by_hand: bool,
    wanted: Option<When>,
    /// Counts the figures asked about: an answer about an earlier one is dropped.
    about: u64,
}

impl Suggestion {
    /// The figure is another one now.
    pub(crate) fn forget(&mut self) {
        self.shown = None;
        self.wanted = None;
        self.about += 1;
    }

    /// A picture was opened, dropped or pasted. A page of a document is not a figure yet: that waits for its capture.
    pub(crate) fn opened(&mut self) {
        self.forget();
        self.by_hand = false;
        self.wanted = Some(When::Opened);
    }

    pub(crate) fn captured(&mut self) {
        self.forget();
        self.wanted = Some(When::Captured);
    }

    pub(crate) fn picked_by_hand(&mut self) {
        self.by_hand = true;
    }
}

impl Workspace {
    fn untouched(&self) -> bool {
        !self.session.is_calibrated() && self.session.get_placed_points().0.is_empty() && self.session.get_dataset_infos().iter().all(|d| d.point_count == 0)
    }

    pub(crate) fn take_suggestion(&mut self, id: Option<&str>, when: When) {
        self.suggestion.shown = id.map(str::to_string);
        self.suggestion.answered += 1;
        let Some(id) = id.filter(|id| *id != self.config_id && !self.suggestion.by_hand && self.untouched()) else { return };
        self.change_type(id);
        self.suggestion.by_hand = false;
        // nothing to undo in a figure just opened; once it is captured the switch is a change like any other
        if when == When::Opened && !self.figure_captured {
            self.restart_history();
        }
    }
}

/// The question on its way.
#[derive(Default)]
#[cfg(not(target_arch = "wasm32"))]
pub struct Suggesting {
    pub models: Option<Models>,
    asked: Option<(u64, When, Pending<Option<&'static str>>)>,
}

#[cfg(target_arch = "wasm32")]
#[derive(Default)]
pub struct Suggesting;

#[cfg(target_arch = "wasm32")]
impl PlotTracerApp {
    /// The web version has no models yet.
    pub(crate) fn follow_suggestion(&mut self, _: &egui::Context) {}
}

#[cfg(not(target_arch = "wasm32"))]
impl PlotTracerApp {
    /// Once a frame: ask about the figure in hand, and take the answer.
    pub(crate) fn follow_suggestion(&mut self, ctx: &egui::Context) {
        let about = self.w.suggestion.about;
        let s = &mut self.suggesting;
        if s.asked.as_ref().is_some_and(|(a, ..)| *a != about) {
            s.asked = None;
        }
        if let Some(answer) = s.asked.as_mut().and_then(|(_, when, p)| Some((*when, p.poll()?))) {
            s.asked = None;
            let (when, read) = answer;
            self.w.take_suggestion(read.ok().flatten(), when);
        }
        let Some(when) = self.w.suggestion.wanted.take() else { return };
        let (Some(models), Some(img)) = (&self.suggesting.models, self.w.image.clone()) else { return };
        let wake = ctx.clone();
        let pending = models.ask(
            About::GraphType,
            move |reader, stop| {
                let picture = Picture::new(&img.rgba, img.width, img.height).ok_or("The figure has no pixels to read.")?;
                reader.suggest_type(&picture, stop)
            },
            move || wake.request_repaint(),
        );
        self.suggesting.asked = Some((self.w.suggestion.about, when, pending));
    }
}

#[cfg(test)]
mod tests {
    use crate::workspace::Workspace;

    /// R6 of the 2026-12-23 review: the answer about one figure switched the graph type of the next.
    #[test]
    fn an_answer_on_its_way_is_not_the_next_figures() {
        let mut w = Workspace::default();
        w.suggestion.opened();
        let asked = w.suggestion.about;
        let other = w.take_figure();
        w.install_figure(other);
        assert_ne!(w.suggestion.about, asked);
        assert!(w.suggestion.wanted.is_none() && w.suggestion.shown.is_none());
    }
}
