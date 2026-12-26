//! Curve Fit and Geometry (`panels/CurveFit*.tsx`, `panels/Geometry*.tsx`): the flyouts beside the rail, the results
//! in the sidebar, what is drawn on the figure, and the bottom bar's warning. The fit and the wish for geometry are
//! stored on their series; geometry itself is worked out again whenever the series changes.

use crate::app::PlotTracerApp;
use crate::card::{self, CardLook};
use crate::overlays::{alpha, LineMark, Mark, Overlay, Px, Radius};
use crate::rail::RailTool;
use crate::sidebar::heading;
use crate::theme;
use crate::widgets::{checkbox, name, warning_line};
use crate::workspace::Workspace;
use egui::{vec2, Align, Color32, ComboBox, Layout, Margin, Mesh, RichText, Shape, Stroke, TextEdit, Ui};
use plottracer_core::algorithms::curve_fit::{js_to_precision, CURVE_FIT_MAX_DEGREE};
use plottracer_core::algorithms::geometry::GeometryResult;
use plottracer_core::algorithms::nonlinear_fit::{find_fit_model, FIT_MODELS};
use plottracer_core::model::export_precision::DataMappableAxes;
use plottracer_core::model::math_functions::js;
use plottracer_engine::curve_fit_panel::{
    curve_fit_stats, format_curve_fit_equation, get_curve_fit_state, run_curve_fit, sample_curve_fit_line, set_curve_fit_state, CurveFitState, RunCurveFitOptions, CURVE_FIT_NOT_CONVERGED,
    CURVE_FIT_NO_R2, DEFAULT_CURVE_SAMPLES, POLYNOMIAL,
};
use plottracer_engine::geometry_panel::{geometry_summary, get_geometry_state, run_geometry, set_geometry_state, GeometryState};
use plottracer_engine::tool_mode::ToolMode;
use std::sync::Arc;

/// The Curve Fit flyout's controls.
#[derive(Debug, Clone, PartialEq)]
pub struct FitControls {
    pub model: String,
    pub degree: usize,
    pub restrict: bool,
    pub x_min: String,
    pub x_max: String,
    pub error: Option<String>,
}

impl Default for FitControls {
    fn default() -> Self {
        FitControls { model: POLYNOMIAL.into(), degree: 1, restrict: false, x_min: String::new(), x_max: String::new(), error: None }
    }
}

impl FitControls {
    fn of(fit: Option<&CurveFitState>) -> Self {
        let Some(f) = fit else { return FitControls::default() };
        let text = |v: Option<f64>| v.map(js::number_to_string).unwrap_or_default();
        FitControls { model: f.model_id().to_string(), degree: (f.degree as usize).clamp(1, CURVE_FIT_MAX_DEGREE), restrict: f.restrict, x_min: text(f.x_min), x_max: text(f.x_max), error: None }
    }
}

/// Which session state, of which series, something was worked out from.
type Seen = Option<(u64, usize)>;

#[derive(Default)]
pub struct Analysis {
    pub controls: FitControls,
    /// The Closed curve box while geometry is off; on, the stored one is shown.
    pub closed: bool,
    /// The series the box was last set for.
    closed_of: Option<usize>,
    table_open: bool,
    /// The curve on the figure was clicked: its flyout is to open.
    pub open_fit: bool,
    seen: Seen,
    /// The series and its stored fit, as the controls last took them.
    controls_of: Option<(usize, Option<CurveFitState>)>,
    pub fit: Option<CurveFitState>,
    fit_line: Vec<Px>,
    pub geometry: Option<GeometryState>,
    pub measured: Option<Result<GeometryResult, String>>,
    path: Vec<Px>,
    /// An Area figure's lines and areas.
    pub(crate) shapes: Vec<crate::shapes::Drawn>,
    /// The enclosed area as triangles over `path`.
    enclosed: Vec<[usize; 3]>,
}

impl Analysis {
    /// Another figure or graph type: what was set for the last one says nothing about it.
    pub(crate) fn forget_figure(&mut self) {
        self.controls = FitControls::default();
        self.closed = false;
    }
}

impl Workspace {
    /// Work out what the active series' fit and geometry are now, when anything may have changed. Once a frame.
    pub fn refresh_analysis(&mut self) {
        let series = self.session.get_active_dataset_index();
        let seen = Some((self.session.revision(), series));
        if self.analysis.seen == seen {
            return;
        }
        let a = &mut self.analysis;
        a.seen = seen;
        a.shapes = crate::shapes::drawn(&self.session);
        let d = self.session.get_dataset();
        let config = self.session.get_config();
        let axes = self.session.get_axes();
        a.fit = if config.supports_curve_fit == Some(true) { get_curve_fit_state(d) } else { None };
        // an undo, a figure or a series picked: the controls say what the fit in hand was made with
        let now = (series, a.fit.clone());
        if a.controls_of.as_ref() != Some(&now) {
            a.controls = FitControls::of(a.fit.as_ref());
            a.controls_of = Some(now);
        }
        let on_figure = axes.filter(|_| config.id == "xy");
        a.fit_line = match (&a.fit, on_figure) {
            (Some(f), Some(axes)) => sample_curve_fit_line(f, DEFAULT_CURVE_SAMPLES).iter().map(|p| axes.data_to_pixel(p.x, p.y)).collect(),
            _ => Vec::new(),
        };
        a.geometry = if config.supports_geometry == Some(true) { get_geometry_state(d) } else { None };
        if a.closed_of != Some(series) {
            a.closed_of = Some(series);
            a.closed = a.geometry.as_ref().is_some_and(|g| g.closed);
        }
        a.measured = a.geometry.as_ref().map(|g| match axes {
            Some(axes) => run_geometry(d, axes, g.closed),
            None => Err("Calibrate the axes first.".into()),
        });
        let shown = on_figure.is_some() && matches!(a.measured, Some(Ok(_)));
        a.path = if shown { self.session.get_data_points().iter().map(|p| (p.px, p.py)).collect() } else { Vec::new() };
        a.enclosed = if a.geometry.as_ref().is_some_and(|g| g.closed) { triangles(&a.path) } else { Vec::new() };
    }

    /// Something changed since `refresh_analysis`: another frame shows it.
    pub fn analysis_is_behind(&self) -> bool {
        self.analysis.seen != Some((self.session.revision(), self.session.get_active_dataset_index()))
    }

    /// The stored fit changed by the flyout's own hand: its controls stay as the user has them.
    fn fit_stored(&mut self, fit: Option<CurveFitState>) {
        set_curve_fit_state(self.session.get_dataset_mut(), fit.as_ref());
        self.analysis.controls_of = Some((self.session.get_active_dataset_index(), get_curve_fit_state(self.session.get_dataset())));
        self.analysis.controls.error = None;
        self.commit();
    }

    pub fn run_fit(&mut self) {
        let Some(axes) = self.session.get_axes() else { return };
        let c = &self.analysis.controls;
        let number = |t: &str| Some(t.trim()).filter(|t| !t.is_empty()).map(|t| t.parse().unwrap_or(f64::NAN));
        let options = RunCurveFitOptions { model: Some(c.model.clone()), degree: c.degree, restrict: c.restrict, x_min: number(&c.x_min), x_max: number(&c.x_max) };
        match run_curve_fit(self.session.get_dataset(), axes, &options) {
            Ok(fit) => self.fit_stored(Some(fit)),
            Err(e) => self.analysis.controls.error = Some(e),
        }
    }

    /// A fit is a statement about the points as they are, so it follows every change of them.
    pub(crate) fn refresh_fits(&mut self) {
        let fitted = |w: &Workspace| w.session.all_series().iter().any(|d| get_curve_fit_state(d).is_some());
        if self.config_id != "xy" || !fitted(self) {
            return;
        }
        let gone = self.session.refresh_curve_fits();
        self.analysis.controls_of = Some((self.session.get_active_dataset_index(), get_curve_fit_state(self.session.get_dataset())));
        if gone.is_some() {
            self.analysis.controls.error = gone;
        }
    }

    pub fn clear_fit(&mut self) {
        self.fit_stored(None);
    }

    /// Turn geometry on for the series, or off. It is stored even where it cannot be computed yet: the sidebar and
    /// the bottom bar then say why.
    pub fn set_geometry(&mut self, closed: Option<bool>) {
        set_geometry_state(self.session.get_dataset_mut(), closed.map(|closed| GeometryState { closed }));
        self.commit();
    }

    fn series_name(&self) -> String {
        self.session.get_dataset_infos().into_iter().find(|i| i.active).map_or("Series".into(), |i| i.name)
    }

    /// The bottom bar's warning when an edit left geometry with nothing to measure.
    pub fn geometry_stale(&self) -> Option<String> {
        let Some(Err(e)) = &self.analysis.measured else { return None };
        Some(format!("{} \u{b7} geometry can\u{2019}t recompute - {e}", self.series_name()))
    }
}

/// Corners looked at for one shading: a tenth of a second's work. An outline that takes more is drawn without it.
const MOST_LOOKED: usize = 50_000_000;

/// A closed outline as triangles, by clipping ears. An outline that crosses itself gives what can be cut from it.
fn triangles(p: &[Px]) -> Vec<[usize; 3]> {
    let cross = |a: Px, b: Px, c: Px| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let mut left: Vec<usize> = (0..p.len()).filter(|&i| p[i].0.is_finite() && p[i].1.is_finite() && (i == 0 || p[i] != p[i - 1])).collect();
    let area: f64 = (0..left.len()).map(|i| { let (a, b) = (p[left[i]], p[left[(i + 1) % left.len()]]); a.0 * b.1 - b.0 * a.1 }).sum();
    let turn = area.signum();
    let mut out = Vec::new();
    // each cut looks at every corner: past this many points the shading would cost more than it tells
    if left.len() > 2000 {
        return out;
    }
    // on from the last cut: from the start each time, a comb's teeth are gone through again for every one of them
    let (mut from, mut looked) = (0, 0usize);
    while left.len() > 2 {
        let n = left.len();
        let ear = (0..n).map(|k| (from + k) % n).find(|&i| {
            looked += n;
            let (a, b, c) = (p[left[(i + n - 1) % n]], p[left[i]], p[left[(i + 1) % n]]);
            cross(a, b, c) * turn >= 0.0
                && !left.iter().any(|&k| {
                    let q = p[k];
                    q != a && q != b && q != c && [cross(a, b, q), cross(b, c, q), cross(c, a, q)].iter().all(|s| s * turn > 0.0)
                })
        });
        if looked > MOST_LOOKED {
            return Vec::new();
        }
        let Some(i) = ear else { break };
        from = i;
        out.push([left[(i + n - 1) % n], left[i], left[(i + 1) % n]]);
        left.remove(i);
    }
    out
}

const ORANGE: Color32 = Color32::from_rgb(0xe8, 0x91, 0x2d);
const FIT: Color32 = Color32::from_rgb(0x7f, 0xcf, 0x7f);
const BEND: Color32 = Color32::from_rgb(0xd8, 0x41, 0x2f);

/// The fitted curve. Clicking it opens its flyout, while clicks are not placing or measuring.
pub fn fit_layer(w: &Workspace, o: &mut Overlay) {
    if w.analysis.fit_line.is_empty() {
        return;
    }
    let mut l = LineMark::new(w.analysis.fit_line.clone()).color(FIT).width(2.0);
    if matches!(w.mode, ToolMode::Pan | ToolMode::Select) && w.eyedropper.is_none() {
        l.clicked = Some(|w| w.analysis.open_fit = true);
    }
    o.push(Mark::Line(l));
}

/// What geometry measures: the points joined in their stored order, the area they enclose, the sharpest bend.
pub fn geometry_layer(w: &Workspace, o: &mut Overlay) {
    let a = &w.analysis;
    let (Some(Ok(r)), true) = (&a.measured, a.path.len() > 1) else { return };
    if !a.enclosed.is_empty() {
        let (path, cut) = (a.path.clone(), a.enclosed.clone());
        o.push(Mark::Draw(Arc::new(move |place| {
            let mut m = Mesh::default();
            for &p in &path {
                m.colored_vertex(place.at(p), alpha(ORANGE, 0.15));
            }
            for t in &cut {
                m.add_triangle(t[0] as u32, t[1] as u32, t[2] as u32);
            }
            vec![Shape::mesh(m)]
        })));
    }
    let mut l = LineMark::new(a.path.clone()).color(ORANGE).width(1.5);
    l.closed = a.geometry.as_ref().is_some_and(|g| g.closed);
    o.push(Mark::Line(l));
    if let Some(&at) = a.path.get(r.max_curvature.1) {
        o.push(Mark::Circle { at, radius: Radius::Screen(9.0), stroke: Stroke::new(2.5, BEND), dashed: false, fill: None });
        o.push(Mark::Circle { at, radius: Radius::Screen(2.0), stroke: Stroke::NONE, dashed: false, fill: Some(BEND) });
    }
}

const FLYOUT: CardLook = CardLook { width: 0.0, margin: Margin::symmetric(12, 10), gap: 6.0, click_through: false };

impl PlotTracerApp {
    /// The curve on the figure was clicked: show what it was made with.
    pub(crate) fn open_clicked_fit(&mut self) {
        if std::mem::take(&mut self.w.analysis.open_fit) && self.rail_state.flyout != Some(RailTool::CurveFit) {
            self.press_rail(RailTool::CurveFit);
        }
    }

    pub(crate) fn curve_fit_card(&mut self, ctx: &egui::Context) {
        let Some(at) = self.rail_state.anchor(RailTool::CurveFit) else { return };
        let (w, icons) = (&mut self.w, &mut self.icons);
        let rect = card::show(ctx, "curve-fit", at, FLYOUT, |ui| {
            let (mut run, mut clear) = (false, false);
            let has_fit = w.analysis.fit.is_some();
            let c = &mut w.analysis.controls;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label("Model");
                let shown = |id: &str| find_fit_model(id).map_or("Polynomial".to_string(), |m| format!("{} - {}", m.label, m.form));
                let r = crate::widgets::on_white(ui, theme::CONTROL_EDGE, |ui| ComboBox::from_id_salt("fit-model").width(120.0).truncate().selected_text(shown(&c.model)).icon(crate::widgets::chevron).show_ui(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    for id in std::iter::once(POLYNOMIAL).chain(FIT_MODELS.iter().map(|m| m.id.as_str())) {
                        ui.selectable_value(&mut c.model, id.to_string(), shown(id));
                    }
                }));
                name(ui, &r.response, "Model");
                ui.add_space(6.0);
                if c.model == POLYNOMIAL {
                    ui.label("Degree");
                    let r = crate::widgets::on_white(ui, theme::CONTROL_EDGE, |ui| ComboBox::from_id_salt("fit-degree").width(44.0).selected_text(c.degree.to_string()).icon(crate::widgets::chevron).show_ui(ui, |ui| {
                        for d in 1..=CURVE_FIT_MAX_DEGREE {
                            ui.selectable_value(&mut c.degree, d, d.to_string());
                        }
                    }));
                    name(ui, &r.response, "Degree");
                    ui.add_space(6.0);
                }
                checkbox(ui, true, &mut c.restrict, RichText::new("Restrict"));
                ui.add_space(6.0);
                run = ui.button("Fit").clicked();
                ui.add_space(6.0);
                clear = ui.add_enabled(has_fit, egui::Button::new("Clear")).clicked();
            });
            let small = |t: &str| RichText::new(t).size(theme::SMALL).color(theme::TEXT_SECONDARY);
            if let Some(m) = find_fit_model(&c.model) {
                ui.label(small(m.form));
            }
            if c.restrict {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (label, text) in [("X min", &mut c.x_min), ("X max", &mut c.x_max)] {
                        ui.label(small(label));
                        let r = ui.add(TextEdit::singleline(text).desired_width(62.0));
                        name(ui, &r, label);
                    }
                });
            }
            if let Some(e) = &c.error {
                ui.set_max_width(ui.min_rect().width().max(300.0));
                warning_line(ui, icons, e);
            }
            if run {
                w.run_fit();
            } else if clear {
                w.clear_fit();
            }
        });
        self.rail_state.flyout_rect = Some(rect);
    }

    pub(crate) fn geometry_card(&mut self, ctx: &egui::Context) {
        let Some(at) = self.rail_state.anchor(RailTool::Geometry) else { return };
        let w = &mut self.w;
        let rect = card::show(ctx, "geometry", at, FLYOUT, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let on = w.analysis.geometry.clone();
                let mut closed = on.as_ref().map_or(w.analysis.closed, |g| g.closed);
                if checkbox(ui, true, &mut closed, RichText::new("Closed curve")).changed() {
                    w.analysis.closed = closed;
                    if on.is_some() {
                        w.set_geometry(Some(closed));
                    }
                }
                if ui.button("Compute").clicked() {
                    w.set_geometry(Some(closed));
                }
                if ui.add_enabled(on.is_some(), egui::Button::new("Clear")).clicked() {
                    w.set_geometry(None);
                }
            });
        });
        self.rail_state.flyout_rect = Some(rect);
    }

    /// The fit's and the geometry's numbers, under the data.
    pub(crate) fn analysis_sections(&mut self, ui: &mut Ui) {
        let series = self.w.series_name();
        let (a, icons) = (&mut self.w.analysis, &mut self.icons);
        let small = |t: &str| RichText::new(t).size(theme::SMALL);
        if let Some(fit) = &a.fit {
            heading(ui, "Curve fit");
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(small(&series).color(theme::TEXT_SECONDARY));
            ui.add(egui::Label::new(small(&format_curve_fit_equation(fit)).monospace()).wrap());
            ui.label(small(&curve_fit_stats(fit)).color(theme::TEXT_SECONDARY));
            if fit.r_squared.is_none() {
                ui.label(small(CURVE_FIT_NO_R2).color(theme::TEXT_SECONDARY));
            }
            if fit.converged == Some(false) {
                warning_line(ui, icons, CURVE_FIT_NOT_CONVERGED);
            }
            ui.add_space(6.0);
        }
        let Some(measured) = &a.measured else { return };
        heading(ui, "Geometry");
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.label(small(&series).color(theme::TEXT_SECONDARY));
        let r = match measured {
            Ok(r) => r,
            Err(e) => return warning_line(ui, icons, &format!("Can\u{2019}t compute - {e}")),
        };
        ui.label(small(&geometry_summary(r)));
        let count = r.per_point.len();
        let toggle = if a.table_open { "Hide per-point table".to_string() } else { format!("Per-point table ({count})") };
        if ui.link(small(&toggle).underline()).clicked() {
            a.table_open = !a.table_open;
        }
        if !a.table_open {
            return;
        }
        let columns = [30.0, 72.0, 72.0, 72.0, 72.0];
        let line = |ui: &mut Ui, cells: [String; 5], ink: Color32| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (text, width) in cells.into_iter().zip(columns) {
                    ui.allocate_ui_with_layout(vec2(width, 15.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.set_min_width(width);
                        ui.label(RichText::new(text).size(theme::SMALL).color(ink));
                    });
                }
            });
        };
        line(ui, ["#", "x", "y", "len", "\u{3ba}"].map(String::from), theme::TEXT_LEGEND);
        egui::ScrollArea::vertical().id_salt("geometry-table").max_height(205.0).show_rows(ui, 15.0, count, |ui, rows| {
            for i in rows {
                let p = &r.per_point[i];
                let n = |v: f64| js_to_precision(v, 5);
                line(ui, [(i + 1).to_string(), n(p.x), n(p.y), n(p.cumulative_length), n(p.curvature)], theme::TEXT);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::tests::calibrated;

    /// Three points on y = 10x: the figure's axes run 0 to 10 and 0 to 100.
    fn line() -> Workspace {
        let mut w = calibrated();
        w.mode = ToolMode::PlacePoint;
        for (x, y) in [(50.0, 250.0), (200.0, 150.0), (350.0, 50.0)] {
            w.canvas_click(x, y);
        }
        w.refresh_analysis();
        w
    }

    #[test]
    fn a_fit_is_stored_drawn_and_undone() {
        let mut w = line();
        w.run_fit();
        w.refresh_analysis();
        let f = w.analysis.fit.clone().unwrap();
        assert!((f.coefficients[1] - 10.0).abs() < 1e-6, "{f:?}");
        let (a, b) = (w.analysis.fit_line[0], *w.analysis.fit_line.last().unwrap());
        assert!((a.0 - 50.0).abs() < 0.01 && (a.1 - 250.0).abs() < 0.01 && (b.0 - 350.0).abs() < 0.01 && (b.1 - 50.0).abs() < 0.01);
        w.undo();
        w.refresh_analysis();
        assert!(w.analysis.fit.is_none() && w.analysis.fit_line.is_empty());
    }

    #[test]
    fn a_range_that_is_no_range_is_refused_and_the_controls_stay() {
        let mut w = line();
        w.analysis.controls.restrict = true;
        w.analysis.controls.x_min = "5".into();
        w.run_fit();
        assert!(w.analysis.controls.error.as_deref().is_some_and(|e| e.contains("x-range")));
        w.refresh_analysis();
        assert_eq!(w.analysis.controls.x_min, "5");
    }

    #[test]
    fn the_controls_follow_the_series_in_hand() {
        let mut w = line();
        w.analysis.controls.degree = 2;
        w.run_fit();
        w.session.add_dataset(None);
        w.refresh_analysis();
        assert_eq!((w.analysis.controls.degree, w.analysis.fit.is_none()), (1, true));
        w.session.set_active_dataset(0);
        w.refresh_analysis();
        assert_eq!(w.analysis.controls.degree, 2);
        w.clear_fit();
        w.refresh_analysis();
        assert_eq!(w.analysis.controls.degree, 2, "clearing the fit leaves the controls");
    }

    #[test]
    fn geometry_follows_the_series_and_says_when_it_cannot() {
        let mut w = line();
        w.set_geometry(Some(false));
        w.refresh_analysis();
        let before = w.analysis.measured.clone().unwrap().unwrap().arc_length;
        w.marker_dragged("point-2", 350.0, 100.0);
        w.refresh_analysis();
        assert!(w.analysis.measured.clone().unwrap().unwrap().arc_length < before);
        assert_eq!(w.geometry_stale(), None);
        // clearing the series would take the geometry with it; deleting its points does not
        for _ in 0..2 {
            w.remove_point(0);
        }
        w.refresh_analysis();
        assert!(w.geometry_stale().is_some_and(|e| e.contains("geometry can\u{2019}t recompute - Need at least 2 points")));
        w.set_geometry(None);
        w.refresh_analysis();
        assert_eq!(w.geometry_stale(), None);
    }

    fn area(p: &[Px], t: &[[usize; 3]]) -> f64 {
        t.iter().map(|&[a, b, c]| ((p[b].0 - p[a].0) * (p[c].1 - p[a].1) - (p[b].1 - p[a].1) * (p[c].0 - p[a].0)).abs() / 2.0).sum()
    }

    #[test]
    fn a_hollow_outline_is_shaded_inside_only() {
        // an L, both ways round
        let l = vec![(0.0, 0.0), (4.0, 0.0), (4.0, 1.0), (1.0, 1.0), (1.0, 4.0), (0.0, 4.0)];
        assert_eq!(area(&l, &triangles(&l)), 7.0);
        let back: Vec<Px> = l.iter().rev().copied().collect();
        assert_eq!(area(&back, &triangles(&back)), 7.0);
        assert!(triangles(&l[..2]).is_empty());
        // a comb: every tooth is an ear, every gap none
        let teeth = 400;
        let mut comb: Vec<Px> = (0..=2 * teeth).map(|i| (i as f64, if i % 2 == 1 { 10.0 } else { 1.0 })).collect();
        comb.extend([(2.0 * teeth as f64, 0.0), (0.0, 0.0)]);
        assert_eq!(area(&comb, &triangles(&comb)), 2.0 * teeth as f64 + 9.0 * teeth as f64);
    }
}
