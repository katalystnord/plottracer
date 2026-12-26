//! The shapes of an Area figure: what the series in hand records (points, a line, an area), the buttons that begin
//! another one or another ring, what it measures, and its line and shading on the figure. Cases: docs/v3.3-area-cases.md.

use crate::app::PlotTracerApp;
use crate::extraction_card::pick_button;
use crate::overlays::{alpha, LineMark, Mark, Overlay, Px};
use crate::theme;
use crate::workspace::Workspace;
use egui::epaint::Mesh;
use egui::{Color32, RichText, Shape, Ui};
use plottracer_core::algorithms::curve_fit::js_to_precision;
use plottracer_core::model::math_functions::js;
use plottracer_engine::calibration_session::CalibrationSession;
use plottracer_engine::shapes::{inside, rings, too_few, ShapeKind, Trapezoid};
use plottracer_engine::tool_mode::ToolMode;
use std::sync::Arc;

/// A shape as it is drawn: its rings and what lies inside them, in image pixels.
pub struct Drawn {
    color: Color32,
    active: bool,
    closed: bool,
    rings: Vec<Vec<Px>>,
    inside: Vec<Trapezoid>,
}

pub(crate) fn drawn(s: &CalibrationSession) -> Vec<Drawn> {
    if !s.records_shapes() {
        return Vec::new();
    }
    let infos = s.get_dataset_infos();
    let one = |i: &plottracer_engine::calibration_session::DatasetInfo| {
        let kind = s.get_shape(i.index as i64);
        if kind == ShapeKind::Points {
            return None;
        }
        let at = rings(&s.all_series()[i.index]);
        let area = kind == ShapeKind::Area;
        Some(Drawn {
            color: theme::rgb(i.color),
            active: i.active,
            closed: area,
            inside: if area { inside(&at) } else { Vec::new() },
            rings: at.into_iter().map(|r| r.into_iter().map(|p| (p.x, p.y)).collect()).collect(),
        })
    };
    infos.iter().filter_map(one).collect()
}

/// Every line and area, under the points of the series in hand.
pub fn shape_layer(w: &Workspace, o: &mut Overlay) {
    for d in &w.analysis.shapes {
        if !d.inside.is_empty() {
            let (cut, fill) = (d.inside.clone(), alpha(d.color, if d.active { 0.28 } else { 0.18 }));
            o.push(Mark::Draw(Arc::new(move |place| {
                let mut m = Mesh::default();
                for t in &cut {
                    let n = m.vertices.len() as u32;
                    for at in [(t.at_top[0], t.top), (t.at_top[1], t.top), (t.at_bottom[1], t.bottom), (t.at_bottom[0], t.bottom)] {
                        m.colored_vertex(place.at(at), fill);
                    }
                    m.add_triangle(n, n + 1, n + 2);
                    m.add_triangle(n, n + 2, n + 3);
                }
                vec![Shape::mesh(m)]
            })));
        }
        for r in d.rings.iter().filter(|r| r.len() > 1) {
            let mut l = LineMark::new(r.clone()).color(d.color).width(if d.active { 2.0 } else { 1.5 });
            l.closed = d.closed && r.len() > 2;
            o.push(Mark::Line(l));
        }
    }
}

fn word(k: ShapeKind) -> &'static str {
    match k {
        ShapeKind::Points => "Points",
        ShapeKind::Line => "Line",
        ShapeKind::Area => "Area",
    }
}

/// The hover of the button that ends the shape in hand and begins the next.
fn next_label(k: ShapeKind) -> &'static str {
    if k == ShapeKind::Line { "Next line" } else { "Next area" }
}

impl Workspace {
    /// What the series in hand records.
    pub fn shape_in_hand(&self) -> ShapeKind {
        self.session.get_shape(self.session.get_active_dataset_index() as i64)
    }

    pub fn set_shape_in_hand(&mut self, kind: ShapeKind) {
        let i = self.session.get_active_dataset_index() as i64;
        if self.session.get_shape(i) != kind {
            self.session.set_shape(i, kind);
            self.canvas.new_ring = None;
            self.commit();
        }
    }

    fn vertices_in_hand(&self) -> usize {
        self.session.get_dataset().get_count()
    }

    /// The next click begins another ring of this shape.
    pub fn ring_waits(&self) -> bool {
        self.canvas.new_ring == Some(self.session.get_active_dataset_index()) && self.vertices_in_hand() > 0
    }

    pub fn ask_ring(&mut self, on: bool) {
        self.canvas.new_ring = on.then(|| self.session.get_active_dataset_index());
    }

    /// The line or area in hand can be left for the next one.
    pub fn shape_is_whole(&self) -> bool {
        let kind = self.shape_in_hand();
        kind != ShapeKind::Points && self.vertices_in_hand() >= kind.least()
    }

    /// Enter while vertices are being placed: the shape is done, the next click begins another. Whether it was that.
    pub fn next_shape_by_key(&mut self) -> bool {
        let placing = matches!(self.mode, ToolMode::PlacePoint | ToolMode::SegmentFill);
        if !placing || !self.shape_is_whole() {
            return false;
        }
        self.add_series();
        true
    }

    /// What the shape in hand measures, as the card and an agent are told; an Err says what it still needs.
    pub fn shape_reading(&self, index: usize) -> Option<Result<String, &'static str>> {
        let kind = self.session.get_shape(index as i64);
        if kind == ShapeKind::Points {
            return None;
        }
        let Some(m) = self.session.measure_shape(index as i64) else { return Some(Err(too_few(kind))) };
        let unit = self.session.shape_units().unwrap_or_default();
        let number = |v: f64| js::number_to_string(js_to_precision(v, 4).parse().unwrap_or(v));
        let with = |v: f64, power: &str| if unit.is_empty() { number(v) } else { format!("{} {unit}{power}", number(v)) };
        Some(Ok(match m.area {
            Some(a) => format!("Area {}, outline {}", with(a, "\u{b2}"), with(m.length, "")),
            None => format!("Length {}", with(m.length, "")),
        }))
    }
}

impl PlotTracerApp {
    /// What the series in hand records, on the Data extraction card and in the series panel alike.
    pub(crate) fn shape_part(&mut self, ui: &mut Ui) {
        if !self.w.session.records_shapes() {
            return;
        }
        let now = self.w.shape_in_hand();
        let small = |t: String| RichText::new(t).size(theme::SMALL).color(theme::TEXT_SECONDARY);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding.x = 2.0;
            let each = (ui.available_width() - 8.0) / 3.0;
            for k in ShapeKind::ALL {
                let tip = match k {
                    ShapeKind::Points => "Each click is a place of its own",
                    ShapeKind::Line => "The clicks are joined into a line: a river, a road, a boundary",
                    ShapeKind::Area => "The clicks go round an area: a region, a lake, a grain",
                };
                if pick_button(ui, each, word(k), now == k, None).on_hover_text(tip).clicked() {
                    self.w.set_shape_in_hand(k);
                }
            }
        });
        if now == ShapeKind::Points {
            return;
        }
        let index = self.w.session.get_active_dataset_index();
        match self.w.shape_reading(index) {
            Some(Ok(t)) => { ui.add(egui::Label::new(small(t)).wrap()); }
            Some(Err(t)) => { ui.add(egui::Label::new(small(t.into())).wrap()); }
            None => {}
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding.x = 2.0;
            let half = (ui.available_width() - 4.0) / 2.0;
            let whole = self.w.shape_is_whole();
            let next = pick_button(ui, half, next_label(now), false, (!whole).then(|| too_few(now)));
            if next.on_hover_text("This one is finished: the next click begins another, in a series of its own. Enter does the same.").clicked() {
                self.w.add_series();
            }
            if now == ShapeKind::Area {
                let waits = self.w.ring_waits();
                let ring = pick_button(ui, half, "Another ring", waits, (!whole).then(|| too_few(now)));
                if ring.on_hover_text("The next click begins another outline of the same area: a lake inside it is taken off, an island beside it is added").clicked() {
                    self.w.ask_ring(!waits);
                }
            }
        });
    }
}
