//! Several graphs on one figure (`docs/v3.2-graphs-cases.md`): bars with a line, a second Y axis, an inset. A graph is
//! one set of axes with its type and its series. The graph in hand IS the workspace; the others wait here, as undo
//! keeps a document, so a step back takes every graph of the figure with it. The picture is one for all of them.

use crate::app::PlotTracerApp;
use crate::measures::Measures;
use crate::overlays::{alpha, Mark, Overlay, Px, Radius};
use crate::sidebar::heading;
use crate::theme;
use crate::widgets::{ending_button, name, quiet, radio, warning_line};
use crate::workspace::{Confirm, Workspace};
use egui::{vec2, Id, RichText, Stroke, Ui};
use plottracer_engine::axes_type_configs::{all_axes_type_configs, config_by_id};
use plottracer_engine::calibration_session::{free_series_colour, CalibrationSession, SessionSnapshot, Standing};
use plottracer_engine::label_calibration::AxisFromLabels;
use plottracer_engine::graphs::{axis_words, can_share_axes, SharedAxes};
use plottracer_engine::series_names::{dataset_name_error, unique_dataset_name};
use plottracer_engine::tool_mode::ToolMode;
use std::sync::Arc;

/// Two readings of one axis differ by less than this part of its range.
const SAME_AXIS: f64 = 0.03;

/// The first step of the axis a graph reads its values on, whatever its type calls it.
pub(crate) fn first_value_step(session: &CalibrationSession) -> Option<&'static str> {
    let steps = session.get_steps();
    ["y1", "p1", "v1"].into_iter().find(|k| steps.iter().any(|s| s.key == *k))
}

/// A graph while another one is in hand.
pub struct WaitingGraph {
    pub config_id: String,
    session: SessionSnapshot,
    /// The snapshot's data as text, as `workspace::Doc` holds it.
    pub(crate) data: Arc<[u8]>,
    pub measures: Measures,
    by_agent: bool,
    calibrated: bool,
    /// Its points and their colors, for drawing them faintly.
    dots: Vec<(Px, [f64; 3])>,
}

impl WaitingGraph {
    pub(crate) fn of(session: &CalibrationSession, measures: Measures, by_agent: bool) -> Self {
        let (snapshot, data) = crate::workspace::packed(session);
        let colors = session.get_dataset_infos();
        let dots = session.all_series().iter().zip(&colors).flat_map(|(s, i)| s.all_points().iter().map(|p| ((p.x, p.y), i.color)));
        WaitingGraph { config_id: session.get_config().id.to_string(), data, measures, by_agent, calibrated: session.is_calibrated(), dots: dots.collect(), session: snapshot }
    }

    /// The graph as a session again. `height` is the picture's.
    pub(crate) fn session(&self, height: usize) -> CalibrationSession {
        let mut s = crate::documents::new_session(&self.config_id);
        s.set_image_height(height as f64);
        s.restore_state(&crate::workspace::unpacked(&self.session, &self.data));
        s
    }

    pub fn point_count(&self) -> usize {
        self.dots.len()
    }

    fn has_work(&self) -> bool {
        self.calibrated || !self.dots.is_empty() || !self.measures.is_empty()
    }
}

#[derive(Clone)]
pub struct GraphSlot {
    pub name: String,
    /// None for the graph in hand, which is the workspace itself.
    pub waiting: Option<Arc<WaitingGraph>>,
    /// The axes it stood on when it was last calibrated.
    standing: Option<Arc<Standing>>,
}

impl GraphSlot {
    pub(crate) fn new(name: String, waiting: Option<Arc<WaitingGraph>>) -> Self {
        GraphSlot { name, waiting, standing: None }
    }
}

#[derive(Clone, Default)]
pub struct Graphs {
    /// Empty while the figure has one graph.
    pub list: Vec<GraphSlot>,
    pub active: usize,
}

impl Graphs {
    pub fn several(&self) -> bool {
        self.list.len() >= 2
    }

    pub fn active_name(&self) -> Option<&str> {
        self.list.get(self.active).map(|g| g.name.as_str())
    }

    pub(crate) fn waiting(&self) -> impl Iterator<Item = &Arc<WaitingGraph>> {
        self.list.iter().filter_map(|g| g.waiting.as_ref())
    }

    fn names_beside(&self, index: usize) -> Vec<String> {
        self.list.iter().enumerate().filter(|(i, _)| *i != index).map(|(_, g)| g.name.clone()).collect()
    }
}

/// Another graph being put together in the sidebar, before Add is pressed.
#[derive(Debug, Clone, PartialEq)]
pub struct NewGraph {
    pub kind: String,
    pub shared: SharedAxes,
}

/// The form, and what was wrong with a name typed.
#[derive(Default)]
pub struct GraphsPanel {
    adding: Option<NewGraph>,
    name_notice: Option<String>,
}

impl Workspace {
    fn image_height(&self) -> usize {
        self.image.as_ref().map_or(0, |i| i.height)
    }

    fn pack_graph(&self) -> Arc<WaitingGraph> {
        let by_agent = self.calibrated_by_agent == Some(self.session.generation());
        Arc::new(WaitingGraph::of(&self.session, self.measures.clone(), by_agent))
    }

    /// The type of a graph, in hand or waiting.
    pub fn graph_type_of(&self, index: usize) -> &str {
        self.graphs.list.get(index).and_then(|g| g.waiting.as_ref()).map_or(&self.config_id, |g| &g.config_id)
    }

    /// How many points a graph holds.
    pub fn graph_points(&self, index: usize) -> usize {
        match self.graphs.list.get(index).and_then(|g| g.waiting.as_ref()) {
            Some(g) => g.point_count(),
            None => self.session.all_series().iter().map(|s| s.get_count()).sum(),
        }
    }

    /// Why a graph of this type cannot take these axes from the graph in hand, or None when it can.
    pub fn sharing_refused(&self, kind: &str, shared: SharedAxes) -> Option<String> {
        if shared == SharedAxes::None {
            return None;
        }
        if !self.session.is_calibrated() {
            return Some("Calibrate the graph in hand first: its axes are what the new graph would take.".into());
        }
        let of = config_by_id(kind)?;
        (!can_share_axes(self.session.get_config(), &of)).then(|| format!("A graph of type {} has axes of another kind than one of type {}.", of.label, self.session.get_config().label))
    }

    /// Put another graph on the figure and take it in hand; the walk asks for what it does not share.
    pub fn add_graph(&mut self, new: &NewGraph) -> Result<(), String> {
        if self.extraction.busy() {
            return Err("Wait until the reading under way is done.".into());
        }
        if !self.figure_captured {
            return Err("Capture the figure first.".into());
        }
        if let Some(why) = self.sharing_refused(&new.kind, new.shared) {
            return Err(why);
        }
        let mut next = crate::documents::new_session(&new.kind);
        next.set_image_height(self.image_height() as f64);
        if new.shared != SharedAxes::None {
            if !next.start_on_axes_of(&self.session, new.shared) {
                return Err("The axes of the graph in hand could not be taken over.".into());
            }
            if let Some(area) = self.session.get_data_area() {
                next.set_data_area(area);
            }
        }
        // no series of the figure has the color of another
        let waiting = self.graphs.waiting().flat_map(|g| g.dots.iter().map(|d| d.1));
        let used: Vec<[f64; 3]> = self.session.get_dataset_infos().iter().map(|i| i.color).chain(waiting).collect();
        next.set_dataset_color(0, free_series_colour(&used));
        if self.graphs.list.is_empty() {
            self.graphs.list.push(GraphSlot::new("Graph 1".into(), None));
        }
        let names = self.graphs.names_beside(usize::MAX);
        let name = unique_dataset_name(&format!("Graph {}", names.len() + 1), &names);
        let next = WaitingGraph::of(&next, Measures { scale: self.measures.scale.clone(), ..Default::default() }, false);
        self.graphs.list.push(GraphSlot::new(name, Some(Arc::new(next))));
        self.suggestion.picked_by_hand();
        self.swap_to(self.graphs.list.len() - 1);
        if new.shared == SharedAxes::Along {
            // the corner of the axes in hand is not where the new one starts
            self.common_origin = false;
        }
        self.commit();
        Ok(())
    }

    /// Take another graph of the figure in hand. Not a step of its own: undo goes back to what was last changed.
    pub fn switch_to_graph(&mut self, index: usize) {
        if index == self.graphs.active || index >= self.graphs.list.len() || self.extraction.busy() {
            return;
        }
        self.swap_to(index);
        // the document is in the state it was in, seen from another graph
        let mut doc = self.doc();
        doc.stamp = self.stamp();
        self.history.amend(doc);
    }

    fn swap_to(&mut self, index: usize) {
        let live = self.pack_graph();
        let active = self.graphs.active;
        self.graphs.list[active].waiting = Some(live);
        self.graphs.active = index;
        self.take_active_graph();
        self.note_standing();
    }

    /// Remember the axes of the graph just taken in hand, so that a change of them can be told. One whose calibration is
    /// being changed keeps those it had.
    pub(crate) fn note_standing(&mut self) {
        if self.session.is_calibrated() {
            let now = Arc::new(self.session.standing());
            if let Some(slot) = self.graphs.list.get_mut(self.graphs.active) {
                slot.standing = Some(now);
            }
        }
    }

    /// The graph `graphs.active` names, out of its slot and in hand.
    fn take_active_graph(&mut self) {
        let active = self.graphs.active;
        let Some(g) = self.graphs.list.get_mut(active).and_then(|s| s.waiting.take()) else { return };
        // what was marked as no data is on the picture, whichever graph it was marked under
        let regions = self.session.get_not_data_regions();
        let mut session = g.session(self.image_height());
        session.set_not_data_regions(&regions);
        self.config_id = g.config_id.clone();
        self.session.replace(session);
        self.calibrated_by_agent = g.by_agent.then(|| self.session.generation());
        self.measures = g.measures.clone();
        self.graph_in_hand();
    }

    /// Everything on screen that was about the graph before this one.
    pub(crate) fn graph_in_hand(&mut self) {
        self.reset_figure_ui();
        self.error_bars.forget_figure();
        self.analysis.forget_figure();
        self.restore_heatmap();
        let calibrated = self.session.is_calibrated();
        if !calibrated {
            self.mode = ToolMode::Calibrate;
        } else if self.mode == ToolMode::Calibrate {
            self.mode = ToolMode::Pan;
        }
        self.put_down_unusable_tool();
        self.calib_expanded = !calibrated;
        self.prefill_values();
    }

    /// Do this with a waiting graph in the workspace's place, and put everything back as it was. What the graph is
    /// afterwards is kept when `keep` says so.
    fn with_waiting<R>(&mut self, index: usize, keep: bool, f: impl FnOnce(&mut Workspace) -> R) -> Option<R> {
        let g = self.graphs.list.get(index)?.waiting.clone()?;
        let theirs = g.session(self.image_height());
        let session = std::mem::replace(self.session.quiet(), theirs);
        self.session.touch();
        let config_id = std::mem::replace(&mut self.config_id, g.config_id.clone());
        let measures = std::mem::replace(&mut self.measures, g.measures.clone());
        let heatmap = std::mem::take(&mut self.heatmap);
        self.restore_heatmap();
        let r = f(self);
        if keep {
            let changed = WaitingGraph::of(&self.session, self.measures.clone(), g.by_agent);
            self.graphs.list[index].waiting = Some(Arc::new(changed));
        }
        *self.session.quiet() = session;
        self.session.touch();
        (self.config_id, self.measures, self.heatmap) = (config_id, measures, heatmap);
        Some(r)
    }

    /// The same change made to every waiting graph, such as a turn of the picture under them.
    pub(crate) fn change_waiting_graphs(&mut self, f: impl Fn(&mut Workspace)) {
        for i in 0..self.graphs.list.len() {
            self.with_waiting(i, true, &f);
        }
    }

    /// What `f` gives for every graph of the figure, in their order.
    pub(crate) fn for_every_graph<R>(&mut self, mut f: impl FnMut(&mut Workspace, &str) -> R) -> Vec<R> {
        (0..self.graphs.list.len())
            .map(|i| {
                let name = self.graphs.list[i].name.clone();
                if i == self.graphs.active { f(self, &name) } else { self.with_waiting(i, false, |w| f(w, &name)).expect("a graph that is not in hand waits") }
            })
            .collect()
    }

    /// The other graph whose Y axis reads what is printed along this one.
    pub(crate) fn graph_standing_on(&self, axis: &AxisFromLabels) -> Option<&str> {
        let log = axis.outcome.as_ref().is_ok_and(|r| r.log);
        let scaled = |v: f64| if log { v.log10() } else { v };
        let printed: Vec<f64> = axis.pairs.iter().map(|p| scaled(p.value)).collect();
        let span = printed.iter().fold(f64::MIN, |a, v| a.max(*v)) - printed.iter().fold(f64::MAX, |a, v| a.min(*v));
        let stands = |g: &WaitingGraph| {
            let session = g.session(self.image_height());
            let Some(axes) = session.get_axes().filter(|_| g.calibrated && first_value_step(&session).is_some()) else { return false };
            axis.pairs.iter().zip(&printed).all(|(p, v)| axes.pixel_to_data(p.tick[0], p.tick[1]).last().is_some_and(|at| (scaled(*at) - v).abs() <= SAME_AXIS * span))
        };
        self.graphs.list.iter().find(|s| s.waiting.as_ref().is_some_and(|g| stands(g))).map(|s| s.name.as_str())
    }

    /// The other graph on this one's X axis whose values were clicked at the left axis and not at the right one.
    pub(crate) fn graph_beside(&self, left: &AxisFromLabels, right: &AxisFromLabels) -> Option<&str> {
        let column = |a: &AxisFromLabels| a.pairs.first().map(|p| p.tick[0]);
        let (l, r) = (column(left)?, column(right)?);
        let placed = self.session.get_placed_points();
        let beside = |g: &WaitingGraph| {
            let session = g.session(self.image_height());
            let theirs = session.get_placed_points();
            let shared = ["x1", "c1"].iter().any(|k| placed.has(k) && placed.get(k) == theirs.get(k));
            let at = first_value_step(&session).and_then(|k| theirs.get(k)).map(|p| p.px);
            g.calibrated && shared && at.is_some_and(|x| (x - l).abs() < (x - r).abs())
        };
        self.graphs.list.iter().find(|s| s.waiting.as_ref().is_some_and(|g| beside(g))).map(|s| s.name.as_str())
    }

    /// The axes of the graph in hand changed: the others that stood on them go with them, and are named.
    pub(crate) fn graphs_follow(&mut self) {
        let active = self.graphs.active;
        if !self.graphs.several() || !self.session.is_calibrated() {
            return;
        }
        let now = self.session.standing();
        let Some(was) = self.graphs.list[active].standing.replace(Arc::new(now.clone())).filter(|was| **was != now) else { return };
        let mut went = Vec::new();
        for i in 0..self.graphs.list.len() {
            let Some(g) = self.graphs.list[i].waiting.clone() else { continue };
            let mut session = g.session(self.image_height());
            if session.follow_axes(&was, &self.session) {
                self.graphs.list[i].standing = session.is_calibrated().then(|| Arc::new(session.standing()));
                self.graphs.list[i].waiting = Some(Arc::new(WaitingGraph::of(&session, g.measures.clone(), g.by_agent)));
                went.push(format!("\u{201c}{}\u{201d}", self.graphs.list[i].name));
            }
        }
        if let Some((last, rest)) = went.split_last() {
            let (who, goes) = if rest.is_empty() { (last.clone(), "stands on the same axis and goes with it") } else { (format!("{} and {last}", rest.join(", ")), "stand on the same axis and go with it") };
            self.notice = Some(format!("{who} {goes}: the values there have changed too."));
        }
    }

    pub(crate) fn waiting_graphs_have_work(&self) -> bool {
        self.graphs.waiting().any(|g| g.has_work())
    }

    /// Remove a graph, asking first when it holds points.
    pub fn request_delete_graph(&mut self, index: usize) {
        if !self.graphs.several() || index >= self.graphs.list.len() || self.extraction.busy() {
            return;
        }
        match self.graph_points(index) {
            0 => self.delete_graph(index),
            points => self.confirm = Some(Confirm::DeleteGraph { index, name: self.graphs.list[index].name.clone(), points }),
        }
    }

    pub fn delete_graph(&mut self, index: usize) {
        if !self.graphs.several() || index >= self.graphs.list.len() {
            return;
        }
        if index == self.graphs.active {
            self.swap_to(if index == 0 { 1 } else { index - 1 });
        }
        self.graphs.list.remove(index);
        if self.graphs.active > index {
            self.graphs.active -= 1;
        }
        if !self.graphs.several() {
            self.graphs = Graphs::default();
        }
        self.commit();
    }

    /// Take the name typed for a graph, or say why not.
    pub fn rename_graph(&mut self, index: usize, typed: &str) -> Option<String> {
        let new = typed.trim();
        let slot = self.graphs.list.get(index)?;
        if new == slot.name {
            return None;
        }
        if let Some(e) = dataset_name_error(new, &self.graphs.names_beside(index)) {
            return Some(format!("{e} Kept the previous name."));
        }
        self.graphs.list[index].name = new.to_string();
        self.commit();
        None
    }
}

/// The points of the figure's other graphs: there to be seen, not to be taken.
pub fn waiting_layer(w: &Workspace, o: &mut Overlay) {
    for (at, c) in w.graphs.waiting().flat_map(|g| &g.dots) {
        let c = theme::rgb(*c);
        o.push(Mark::Circle { at: *at, radius: Radius::Screen(3.5), stroke: Stroke::new(1.0, alpha(c, 0.55)), dashed: false, fill: Some(alpha(c, 0.25)) });
    }
}

impl PlotTracerApp {
    /// The graphs of the figure, over the series of the one in hand.
    pub(crate) fn graphs_panel(&mut self, ui: &mut Ui) {
        if !self.w.figure_captured || self.w.challenge.by_hand() {
            return;
        }
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let several = self.w.graphs.several();
        if several {
            heading(ui, "Graphs on this figure");
            self.graph_list(ui);
        }
        if self.sidebar_state.graphs.adding.is_some() {
            self.new_graph_form(ui);
        } else {
            let tip = "The figure shows more than one: bars with a line, a second Y axis, an inset. Each graph has its own type, axes and series; the export holds them all";
            if ui.add(quiet(egui::Button::new(RichText::new("+ Add a graph").size(theme::SMALL)))).on_hover_text(tip).clicked() {
                let kind = self.w.config_id.clone();
                let shared = if self.w.sharing_refused(&kind, SharedAxes::Along).is_none() { SharedAxes::Along } else { SharedAxes::None };
                self.sidebar_state.graphs.adding = Some(NewGraph { kind, shared });
            }
        }
    }

    fn graph_list(&mut self, ui: &mut Ui) {
        let active = self.w.graphs.active;
        let mut go = None;
        for i in 0..self.w.graphs.list.len() {
            let kind = config_by_id(self.w.graph_type_of(i)).map_or("", |c| c.label);
            let points = self.w.graph_points(i);
            let text = format!("{} \u{b7} {kind} ({points})", self.w.graphs.list[i].name);
            let (fill, edge) = if i == active { (theme::PRIMARY_CLICKED, theme::PRIMARY) } else { (theme::BG_PRIMARY, theme::BORDER) };
            let text = RichText::new(text).color(if i == active { egui::Color32::WHITE } else { theme::TEXT });
            let row = egui::Button::new(text).fill(fill).stroke(theme::line(edge)).corner_radius(theme::RADIUS).min_size(vec2(0.0, 26.0)).truncate();
            let r = ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| ui.add(row)).inner;
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, i == active, &self.w.graphs.list[i].name));
            if r.on_hover_text(if i == active { "The graph in hand: its series and its values are below" } else { "Take this graph in hand" }).clicked() {
                go = Some(i);
            }
        }
        if let Some(i) = go.filter(|i| *i != active) {
            self.sidebar_state.graphs = GraphsPanel::default();
            self.w.switch_to_graph(i);
            return;
        }
        ui.horizontal(|ui| {
            let stored = self.w.graphs.active_name().unwrap_or_default().to_string();
            let f = crate::series_panel::field(ui, Id::unique(("graph-name", active)), &stored, (ui.available_width() - 62.0).max(80.0), |t| t);
            name(ui, &f.response, "Graph name");
            f.response.on_hover_text("Rename this graph: its name is over its values in an export");
            if let Some(typed) = f.done {
                self.sidebar_state.graphs.name_notice = self.w.rename_graph(active, &typed);
            }
            let b = ui.button("Delete");
            name(ui, &b, "Delete graph");
            if b.on_hover_text("Delete this graph with its series").clicked() {
                self.w.request_delete_graph(active);
            }
        });
        if let Some(n) = &self.sidebar_state.graphs.name_notice {
            warning_line(ui, &mut self.icons, n);
        }
    }

    fn new_graph_form(&mut self, ui: &mut Ui) {
        let Some(mut new) = self.sidebar_state.graphs.adding.clone() else { return };
        let mut answer = None;
        let frame = egui::Frame::new().fill(theme::BG_PRIMARY).stroke(theme::line(theme::BORDER)).corner_radius(theme::RADIUS).inner_margin(egui::Margin::same(8));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let types = all_axes_type_configs();
            let label = types.iter().find(|c| c.id == new.kind).map_or("", |c| c.label);
            ui.label(RichText::new("Another graph on this figure").font(theme::bold(theme::SMALL)));
            ui.horizontal(|ui| {
                ui.label(RichText::new("Graph type").size(theme::SMALL).color(theme::TEXT_SECONDARY));
                let c = crate::widgets::on_white(ui, theme::CONTROL_EDGE, |ui| egui::ComboBox::from_id_salt("new-graph-type").selected_text(label).icon(crate::widgets::chevron).height(420.0).show_ui(ui, |ui| {
                    for t in &types {
                        if ui.selectable_label(t.id == new.kind, t.label).clicked() {
                            new.kind = t.id.to_string();
                        }
                    }
                }));
                name(ui, &c.response, "Type of the new graph");
            });
            if self.w.sharing_refused(&new.kind, new.shared).is_some() {
                new.shared = SharedAxes::None;
            }
            let (along, values) = config_by_id(&new.kind).map_or(("X axis", "Y axis"), |c| axis_words(&c));
            for (shared, text) in [(SharedAxes::Along, format!("Same {along}, its own {values}")), (SharedAxes::Both, "The same axes".to_string()), (SharedAxes::None, "Its own axes".to_string())] {
                let refused = self.w.sharing_refused(&new.kind, shared);
                let r = radio(ui, refused.is_none(), new.shared == shared, RichText::new(text).size(theme::SMALL));
                if r.clicked() {
                    new.shared = shared;
                }
                if let Some(why) = refused {
                    r.on_disabled_hover_text(why);
                }
            }
            ui.horizontal(|ui| {
                if ending_button(ui, "Add graph").clicked() {
                    answer = Some(true);
                }
                if ui.add(quiet(egui::Button::new(RichText::new("Cancel").size(12.0)))).clicked() {
                    answer = Some(false);
                }
            });
        });
        self.sidebar_state.graphs.adding = match answer {
            None => Some(new),
            Some(false) => None,
            Some(true) => {
                if let Err(e) = self.w.add_graph(&new) {
                    self.w.error = Some(e);
                }
                None
            }
        };
    }
}
