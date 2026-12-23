//! Grid Removal (`panels/GridRemovalPanel.tsx`, `applyGridRemoval` in `Workspace.tsx`): gridline-colored pixels made
//! white, so a trace follows the data. The work is done off the drawing thread.

use crate::app::PlotTracerApp;
use crate::icons::Icon;
use crate::measures::rgb_to_hex;
use crate::overlays::{Gesture, GestureKind};
use crate::panel;
use crate::raster::Raster;
use crate::theme;
use crate::widgets::{bar_button, name, warning_line};
use crate::workspace::Workspace;
use egui::{vec2, DragValue, RichText, Sense, TextEdit, Ui};
use plottracer_core::algorithms::grid_removal::{hex_to_rgb, remove_grid_lines_op};
use plottracer_core::algorithms::sample_pixel::{sample_pixel_rgb, PixelSource};
use plottracer_engine::canvas_click_route::EyedropperTarget;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

pub struct GridRemoval {
    /// As typed; it is read when Remove is pressed.
    pub color: String,
    pub tolerance: f64,
    pub error: Option<String>,
    working: Option<(u64, Receiver<Raster>)>,
}

impl Default for GridRemoval {
    fn default() -> Self {
        GridRemoval { color: "#e6e6e6".into(), tolerance: 40.0, error: None, working: None }
    }
}

impl GridRemoval {
    pub fn is_working(&self) -> bool {
        self.working.is_some()
    }
}

/// While the eyedropper is armed for the grid, a click on the figure takes its color there.
pub fn pick_gesture(w: &Workspace) -> Option<Gesture> {
    let armed = w.eyedropper == Some(EyedropperTarget::Grid) && w.image.is_some();
    armed.then(|| Gesture::new(GestureKind::Pick { done: Workspace::pick_grid_color }).hint("Pipette armed - click a gridline on the image to sample its colour", |w| w.eyedropper = None))
}

impl Workspace {
    pub fn pick_grid_color(&mut self, x: f64, y: f64) {
        let c = self.image.as_ref().and_then(|i| sample_pixel_rgb(&PixelSource { data: &i.rgba, width: i.width, height: i.height }, x, y));
        if let Some(c) = c {
            self.grid_removal.color = rgb_to_hex(c);
            self.grid_removal.error = None;
        }
        self.eyedropper = None;
    }

    /// Start removing. `wake` is called when the picture is ready.
    pub fn start_grid_removal(&mut self, wake: impl FnOnce() + Send + 'static) {
        let Some(img) = self.image.clone() else {
            self.grid_removal.error = Some("No image loaded.".into());
            return;
        };
        let Some(rgb) = hex_to_rgb(&self.grid_removal.color) else {
            self.grid_removal.error = Some(format!(
                "\"{}\" is not a colour - type a hex value such as #e6e6e6, or use the eyedropper to pick the gridline colour off the figure.",
                self.grid_removal.color
            ));
            return;
        };
        self.grid_removal.error = None;
        let tolerance = self.grid_removal.tolerance;
        let (tx, rx) = channel();
        let started = crate::background::start("grid", move || {
            let r = remove_grid_lines_op(&img.rgba, img.width, img.height, rgb.map(f64::from), [255.0; 3], tolerance);
            let _ = tx.send(Raster { rgba: r.data, width: img.width, height: img.height });
            wake();
        });
        if started.is_err() {
            self.grid_removal.error = Some("The grid could not be removed.".into());
            return;
        }
        self.grid_removal.working = Some((self.image_revision, rx));
    }

    /// Take the finished picture, unless another one has been opened meanwhile.
    pub fn poll_grid_removal(&mut self) {
        let Some((revision, rx)) = &self.grid_removal.working else { return };
        match rx.try_recv() {
            Ok(r) => {
                let same = *revision == self.image_revision;
                self.grid_removal.working = None;
                if same {
                    self.replace_image(Arc::new(r), false);
                    self.commit();
                }
            }
            Err(TryRecvError::Disconnected) => {
                self.grid_removal.working = None;
                self.grid_removal.error = Some("The grid could not be removed.".into());
            }
            Err(TryRecvError::Empty) => {}
        }
    }
}

impl PlotTracerApp {
    pub(crate) fn grid_removal_menu(&mut self, ui: &mut Ui) {
        self.w.poll_grid_removal();
        let has_image = self.w.image.is_some();
        let button = bar_button(ui, &mut self.icons, Icon::GridRemoval, "Grid Removal", true, has_image, "Grid Removal");
        if !has_image {
            return;
        }
        let (w, icons) = (&mut self.w, &mut self.icons);
        panel::under(&button, 488.0, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(RichText::new("Whites-out gridline-colored pixels so auto-tracing (Segment Fill) follows the data, not the grid. Pick the grid color, then Remove.").color(theme::TEXT_SECONDARY));
            ui.horizontal(|ui| {
                ui.label("Grid color:");
                let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                let fill = hex_to_rgb(&w.grid_removal.color).map_or(theme::BG_PRIMARY, |c| egui::Color32::from_rgb(c[0], c[1], c[2]));
                ui.painter().rect(rect, 4.0, fill, theme::line(theme::BORDER), egui::StrokeKind::Inside);
                let r = ui.add(TextEdit::singleline(&mut w.grid_removal.color).desired_width(68.0));
                name(ui, &r, "Grid color");
                let image = icons.image(ui.ctx(), Icon::Eyedropper, 16.0).tint(theme::ICON);
                if ui.add(egui::Button::image_and_text(image, "Pick from image")).clicked() {
                    // the panel would lie between the pointer and the gridline to click
                    w.eyedropper = Some(EyedropperTarget::Grid);
                    ui.close();
                }
            });
            ui.horizontal(|ui| {
                ui.label("Tolerance:");
                let r = crate::widgets::on_white(ui, theme::CONTROL_EDGE, |ui| ui.add_sized(vec2(60.0, 22.0), DragValue::new(&mut w.grid_removal.tolerance).range(1.0..=255.0).max_decimals(0)));
                name(ui, &r, "Tolerance");
                if ui.add_enabled(!w.grid_removal.is_working(), egui::Button::new("Remove grid lines")).clicked() {
                    let ctx = ui.ctx().clone();
                    w.start_grid_removal(move || ctx.request_repaint());
                }
            });
            if let Some(e) = &w.grid_removal.error {
                warning_line(ui, icons, e);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::tests::calibrated;

    fn gridded() -> Workspace {
        let mut w = calibrated();
        let mut r = (**w.image.as_ref().unwrap()).clone();
        for x in 0..r.width {
            r.rgba[x * 4..x * 4 + 3].fill(200);
        }
        w.open_image(Arc::new(r), "g".into());
        w
    }

    fn finish(w: &mut Workspace) {
        for _ in 0..500 {
            w.poll_grid_removal();
            if !w.grid_removal.is_working() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the grid removal never finished");
    }

    #[test]
    fn the_picked_color_goes_white_and_undo_brings_it_back() {
        let mut w = gridded();
        w.fit_pending = false;
        w.eyedropper = Some(EyedropperTarget::Grid);
        w.pick_grid_color(5.0, 0.0);
        assert_eq!((w.grid_removal.color.as_str(), w.eyedropper), ("#c8c8c8", None));
        w.start_grid_removal(|| {});
        finish(&mut w);
        assert_eq!(w.image.as_ref().unwrap().rgba[..3], [255, 255, 255]);
        assert!(!w.fit_pending, "the view stays where it is");
        w.undo();
        assert_eq!(w.image.as_ref().unwrap().rgba[..3], [200, 200, 200]);
    }

    #[test]
    fn a_word_that_is_no_color_is_refused() {
        let mut w = gridded();
        w.grid_removal.color = "grey".into();
        w.start_grid_removal(|| {});
        assert!(w.grid_removal.error.as_deref().is_some_and(|e| e.starts_with("\"grey\" is not a colour")));
        assert!(!w.grid_removal.is_working());
    }

    #[test]
    fn another_image_opened_meanwhile_is_left_alone() {
        let mut w = gridded();
        w.grid_removal.color = "#c8c8c8".into();
        w.start_grid_removal(|| {});
        let other = w.image.clone().unwrap();
        w.open_image(other, "other".into());
        finish(&mut w);
        assert_eq!(w.image.as_ref().unwrap().rgba[..3], [200, 200, 200]);
    }
}
