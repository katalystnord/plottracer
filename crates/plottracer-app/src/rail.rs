//! The tool rail floating at the canvas's left edge, and which card is folded out beside it.
//!
//! Adding a tool's card: draw it in your own file as `pub(crate) fn <tool>_card(&mut self, ctx: &egui::Context)`,
//! starting from `self.rail_state.anchor(RailTool::...)` and `card::show`, and call it from `foldouts` below. Its
//! button is here already. A key or another control presses a rail button with `press_rail`, so there is one door.
//!
//! Two kinds of card: a TOOL's card is open while its mode is active (Legend, Data extraction, Error bars, Measure,
//! Edit image); a FLYOUT (Curve Fit, Geometry) is no mode, is open while `rail_state.flyout` names it, and closes on
//! a press outside it.

use crate::app::PlotTracerApp;
use crate::card::{self, Anchor};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{tool_button, ToolButton};
use crate::workspace::Workspace;
use egui::{pos2, vec2, Rect};
use plottracer_engine::marks_visibility::{inert_while_marks_hidden, MARKS_HIDDEN_REASON};
use plottracer_engine::tool_mode::{find_lines_kind, tool_after_closing_card, ToolMode, DATA_EXTRACTION_MODES};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RailTool {
    Pan,
    ImageEdit,
    Calibrate,
    Legend,
    DataExtraction,
    Select,
    ErrorBars,
    Eraser,
    Measure,
    CurveFit,
    Geometry,
}

use RailTool as R;

/// View and set up; get the data points and refine them; analyze.
const GROUPS: [&[RailTool]; 3] = [
    &[R::Pan, R::ImageEdit, R::Calibrate, R::Legend],
    &[R::DataExtraction, R::Select, R::ErrorBars, R::Eraser],
    &[R::Measure, R::CurveFit, R::Geometry],
];

impl RailTool {
    /// The mode this button turns on; None for a flyout.
    fn mode(self) -> Option<ToolMode> {
        Some(match self {
            R::Pan => ToolMode::Pan,
            R::ImageEdit => ToolMode::ImageEdit,
            R::Calibrate => ToolMode::Calibrate,
            R::Legend => ToolMode::Legend,
            R::DataExtraction => ToolMode::Extract,
            R::Select => ToolMode::Select,
            R::ErrorBars => ToolMode::ErrorBars,
            R::Eraser => ToolMode::Eraser,
            R::Measure => ToolMode::Measure,
            R::CurveFit | R::Geometry => return None,
        })
    }

    fn shortcut(self) -> &'static str {
        match self {
            R::Pan => "0",
            R::ImageEdit => "1",
            R::Calibrate => "2",
            R::Legend => "3",
            R::DataExtraction => "4",
            R::Select => "5",
            R::ErrorBars => "6",
            // it destroys, and Del does it already: no number
            R::Eraser => "",
            R::Measure => "7",
            R::CurveFit => "8",
            R::Geometry => "9",
        }
    }

    /// Pressing it again closes its card and gives the tool before it back.
    fn toggles(self) -> bool {
        matches!(self, R::ImageEdit | R::Legend | R::DataExtraction | R::ErrorBars | R::Measure)
    }
}

/// The rail's own window state.
#[derive(Default)]
pub struct Rail {
    /// The flyout that is open (Curve Fit or Geometry).
    pub flyout: Option<RailTool>,
    /// Where the open flyout was drawn, set by its card, so a press outside closes it.
    pub flyout_rect: Option<Rect>,
    buttons: HashMap<RailTool, Rect>,
    right: f32,
    /// Where the rail is, for what must keep clear of it.
    pub rect: Option<Rect>,
    before: Option<ToolMode>,
}

impl Rail {
    /// Where a tool's card goes; None until the rail has been drawn.
    pub fn anchor(&self, tool: RailTool) -> Option<Anchor> {
        let button = *self.buttons.get(&tool)?;
        Some(Anchor { button, left: self.right + 8.0, level: tool.mode().is_none() })
    }
}

impl Workspace {
    /// Change tool. Leaving Calibrate folds its card: the card and the tool are one.
    pub fn set_mode(&mut self, mode: ToolMode) {
        if self.mode == ToolMode::Calibrate && mode != ToolMode::Calibrate {
            self.calib_expanded = false;
        }
        if self.mode != mode {
            self.ruler.abandon();
            self.image_editing.abandon();
            self.put_down_extraction();
        }
        self.mode = mode;
    }
}

impl PlotTracerApp {
    /// Is the button drawn at all? Curve Fit and Geometry are only for the types they can read.
    fn on_rail(&self, tool: RailTool) -> bool {
        let c = self.w.session.get_config();
        match tool {
            R::CurveFit => c.supports_curve_fit == Some(true),
            R::Geometry => c.supports_geometry == Some(true),
            _ => true,
        }
    }

    /// The buttons that are drawn, top to bottom, each with its name.
    pub(crate) fn tools_on_rail(&self) -> Vec<(RailTool, &'static str)> {
        GROUPS.iter().flat_map(|g| g.iter().copied()).filter(|&t| self.on_rail(t)).map(|t| (t, self.rail_look(t).1)).collect()
    }

    fn rail_pressed(&self, tool: RailTool) -> bool {
        match tool.mode() {
            None => self.rail_state.flyout == Some(tool),
            Some(ToolMode::Extract) => DATA_EXTRACTION_MODES.contains(&self.w.mode),
            Some(m) => self.w.mode == m,
        }
    }

    /// Why a button is greyed, as its hover says it; None when it can be used.
    pub fn rail_refusal(&self, tool: RailTool) -> Option<&'static str> {
        let w = &self.w;
        if tool.mode().is_some_and(|m| inert_while_marks_hidden(m.as_str(), w.marks_hidden)) {
            return Some(MARKS_HIDDEN_REASON);
        }
        let has_image = w.image.is_some();
        let has_points = || w.session.get_dataset_infos().iter().any(|d| d.point_count > 0);
        match tool {
            R::Pan => None,
            R::ImageEdit => (!has_image).then_some("Open an image first"),
            R::Calibrate | R::Legend | R::Measure => (!w.figure_captured).then_some(if has_image { "Capture the figure first" } else { "Open an image first" }),
            R::DataExtraction | R::Select => (!w.session.is_calibrated()).then_some("Calibrate the axes first"),
            R::ErrorBars => w.session.get_config().error_bars_refusal.or_else(|| (!has_points()).then_some("Add data points first")),
            R::Eraser => (w.session.get_data_points().is_empty() && !has_points()).then_some("Add data points first"),
            // the web app greys these two without a reason: the name alone
            R::CurveFit => (!w.session.is_calibrated()).then_some("Curve Fit (8)"),
            R::Geometry => (!w.session.is_calibrated()).then_some("Geometry (9)"),
        }
    }

    fn rail_look(&self, tool: RailTool) -> (Icon, &'static str, bool) {
        match tool {
            R::Pan => (Icon::Hand, "Pan", false),
            R::ImageEdit => (Icon::ImageEdit, "Edit image (crop, rotate, flip, straighten)", true),
            R::Calibrate => (Icon::PlacePoint, "Calibrate", false),
            R::Legend => (Icon::Legend, "Legend: mark it, detect it, or mask an area", true),
            R::DataExtraction => (Icon::AutoTrace, "Data extraction", true),
            // the face shows the picked way of selecting
            R::Select => {
                let l = crate::select_tool::look_of(self.w.canvas.select);
                (l.icon, l.rail, true)
            }
            R::ErrorBars => (Icon::ErrorBars, "Error bars (add to a traced series)", true),
            R::Eraser if find_lines_kind(&self.w.config_id).is_some() => {
                (Icon::Erase, "Erase - click a point, or drag a box over wrong bits to remove them from every line", false)
            }
            R::Eraser => (Icon::Erase, "Erase - click a point, or drag a box to remove every point inside it", false),
            R::Measure => (Icon::Measure, "Measure", true),
            R::CurveFit => (Icon::CurveFit, "Curve Fit", true),
            R::Geometry => (Icon::Geometry, "Geometry", true),
        }
    }

    /// Press a rail button, by the pointer or its key. A greyed one does nothing.
    pub fn press_rail(&mut self, tool: RailTool) {
        if !self.on_rail(tool) || self.rail_refusal(tool).is_some() {
            return;
        }
        let Some(mode) = tool.mode() else {
            self.rail_state.flyout = (self.rail_state.flyout != Some(tool)).then_some(tool);
            self.rail_state.flyout_rect = None;
            if self.rail_state.flyout.is_some() {
                self.w.set_mode(ToolMode::Pan);
            }
            return;
        };
        self.rail_state.flyout = None;
        let open = self.rail_pressed(tool);
        if tool.toggles() && open {
            let before = self.rail_state.before.take().unwrap_or(ToolMode::Pan);
            self.w.set_mode(tool_after_closing_card(before));
            return;
        }
        if tool == R::Select {
            // the first press takes the tool, the next one folds the ways of selecting out
            self.w.canvas.select_open = open && !self.w.canvas.select_open;
        }
        if tool.toggles() {
            self.rail_state.before = Some(self.w.mode);
        }
        self.w.set_mode(mode);
        if mode == ToolMode::Calibrate {
            self.w.calib_expanded = true;
        }
    }

    pub(crate) fn rail(&mut self, ctx: &egui::Context, canvas: Rect) {
        let mut picked = None;
        let mut buttons = HashMap::new();
        let shown = egui::Area::new(egui::Id::unique("rail"))
            .order(egui::Order::Middle)
            .pivot(egui::Align2::LEFT_CENTER)
            .fixed_pos(pos2(canvas.left() + 8.0, canvas.center().y))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for group in GROUPS {
                    theme::floating_card(false).fill(theme::BG_PANEL).inner_margin(4).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.vertical(|ui| {
                            let tools: Vec<RailTool> = group.iter().copied().filter(|&t| self.on_rail(t)).collect();
                            for tool in tools {
                                let (icon, label, foldout) = self.rail_look(tool);
                                let b = ToolButton { icon, label, shortcut: tool.shortcut(), pressed: self.rail_pressed(tool), refused: self.rail_refusal(tool), foldout };
                                let r = tool_button(ui, &mut self.icons, b);
                                buttons.insert(tool, r.rect);
                                crate::keys::tip(ui.ctx(), r.rect.min - vec2(4.0, 5.0), egui::Align2::LEFT_TOP, tool.shortcut(), self.rail_refusal(tool).is_none());
                                if r.clicked() {
                                    picked = Some(tool);
                                }
                            }
                        });
                    });
                }
            });
        self.rail_state.buttons = buttons;
        self.rail_state.right = shown.response.rect.right();
        self.rail_state.rect = Some(shown.response.rect);
        if let Some(t) = picked {
            self.press_rail(t);
        } else if let (Some(tool), Some(card)) = (self.rail_state.flyout, self.rail_state.flyout_rect) {
            let button = self.rail_state.buttons.get(&tool).copied().unwrap_or(Rect::NOTHING);
            let outside = ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten()).is_some_and(|p| !card.contains(p) && !button.contains(p));
            let left = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(false))));
            if left || (outside && !egui::Popup::is_any_open(ctx)) {
                self.rail_state.flyout = None;
            }
        } else if self.w.canvas.select_open && self.w.mode == ToolMode::Select {
            let button = self.rail_state.buttons.get(&R::Select).copied().unwrap_or(Rect::NOTHING);
            let strip = card::open_card(ctx).unwrap_or(Rect::NOTHING);
            let pressed = ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten());
            if pressed.is_some_and(|p| !strip.contains(p) && !button.contains(p)) {
                self.w.canvas.select_open = false;
            }
        }
    }

    /// The card folded out beside the rail, if one is.
    pub(crate) fn foldouts(&mut self, ctx: &egui::Context) {
        self.follow_extraction(ctx);
        let open: &str = match (self.rail_state.flyout, self.w.mode) {
            (Some(R::CurveFit), _) => {
                self.curve_fit_card(ctx);
                "curve-fit"
            }
            (Some(R::Geometry), _) => {
                self.geometry_card(ctx);
                "geometry"
            }
            (_, ToolMode::Legend) => {
                self.legend_card(ctx);
                "legend"
            }
            (_, m) if DATA_EXTRACTION_MODES.contains(&m) => {
                self.extraction_card(ctx);
                "data-extraction"
            }
            (_, ToolMode::ErrorBars) => {
                self.error_bars_card(ctx);
                "error-bars"
            }
            (_, ToolMode::Measure) => {
                self.measure_card(ctx);
                "measure"
            }
            (_, ToolMode::ImageEdit) => {
                self.image_edit_card(ctx);
                "image-edit"
            }
            (_, ToolMode::Select) if self.w.canvas.select_open => {
                self.select_strip(ctx);
                "select"
            }
            _ => "",
        };
        for name in card::CARDS {
            if name != open {
                card::closed(ctx, name);
            }
        }
    }
}
