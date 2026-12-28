//! The ruler (`tools/useMeasure.ts`, `tools/measureDisplay.ts`): the recorded measurements, which are part of the
//! document, and the instrument's own state. A measurement is its pixels; its value is worked out each time it is
//! shown, so a scale set later re-reads every one. Only a color is kept as it was read.

use crate::workspace::Workspace;
use plottracer_core::algorithms::color_filter::Rgb;
use plottracer_core::algorithms::color_scale::ColorScale;
use plottracer_core::algorithms::curve_fit::js_to_precision;
use plottracer_core::algorithms::sample_pixel::{sample_pixel_rgb, PixelSource};
use plottracer_core::model::math_functions::js;
use plottracer_core::model::measurement_values::{
    measurement_pixel_value, measurement_value, slope_deltas, MeasureContext, MeasureScale, MeasureTool, PixelToData, Point2D, RecordedMeasureTool,
};
use plottracer_core::model::plot_data_format::Json;
use plottracer_engine::colour_measure::colour_measure_reading;
use plottracer_engine::guidance_tip::GuidanceMeasureTool;
use plottracer_engine::heatmap_run::{build_color_key, build_color_scale, SourceImage};
use plottracer_engine::measure_capture::{resolve_measure_click, scale_from_draft, snap_to_nearest_point, MeasureClickResult, AREA_NEEDS_THREE};
use plottracer_engine::project_file;

#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    pub id: String,
    pub tool: RecordedMeasureTool,
    /// Image pixels.
    pub points: Vec<Point2D>,
    pub closed: bool,
    /// Only carried through the file: what is shown is worked out from the points and the scale. The web app writes a
    /// slope's figure here when it is taken, nothing for the others, and keeps what an opened file had.
    pub label: String,
    pub label_at: Point2D,
    /// What the Color instrument saw, for it alone.
    pub rgb: Option<Rgb>,
}

/// What the document holds of the ruler: saved with the project and brought back by undo.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Measures {
    /// Newest first.
    pub list: Vec<Measurement>,
    pub scale: Option<MeasureScale>,
}

/// About four significant figures, trailing zeros off.
pub fn fmt_num(n: f64) -> String {
    if !n.is_finite() {
        return "\u{221e}".into();
    }
    js::number_to_string(js_to_precision(n, 4).parse().unwrap_or(n))
}

pub fn rgb_to_hex(c: Rgb) -> String {
    let b = c.map(|v| v.round().clamp(0.0, 255.0) as u8);
    format!("#{:02x}{:02x}{:02x}", b[0], b[1], b[2])
}

fn centroid(points: &[Point2D]) -> Point2D {
    let n = points.len().max(1) as f64;
    Point2D { x: points.iter().map(|p| p.x).sum::<f64>() / n, y: points.iter().map(|p| p.y).sum::<f64>() / n }
}

fn geometric(tool: RecordedMeasureTool) -> Option<MeasureTool> {
    MeasureTool::parse(tool.as_str())
}

fn point_json(p: Point2D) -> Json {
    Json::Obj(vec![("x".into(), Json::Num(p.x)), ("y".into(), Json::Num(p.y))])
}

fn number(v: Option<&Json>) -> Option<f64> {
    if let Some(Json::Num(n)) = v { Some(*n) } else { None }
}

fn point_from(v: &Json) -> Option<Point2D> {
    Some(Point2D { x: number(v.get("x"))?, y: number(v.get("y"))? })
}

impl Measures {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Carry every measurement through an edit of the picture.
    pub fn transform(&mut self, map: impl Fn(f64, f64) -> (f64, f64)) {
        let at = |p: Point2D| {
            let (x, y) = map(p.x, p.y);
            Point2D { x, y }
        };
        for m in &mut self.list {
            m.points.iter_mut().for_each(|p| *p = at(*p));
            m.label_at = at(m.label_at);
        }
    }

    /// As the project file holds them.
    pub fn to_project(&self) -> project_file::Measures {
        let measurements = self
            .list
            .iter()
            .map(|m| {
                let mut o = Json::obj();
                o.set("id", Json::Str(m.id.clone()));
                o.set("tool", Json::Str(m.tool.as_str().into()));
                o.set("points", Json::Arr(m.points.iter().map(|&p| point_json(p)).collect()));
                if m.closed {
                    o.set("closed", Json::Bool(true));
                }
                o.set("label", Json::Str(m.label.clone()));
                o.set("labelAt", point_json(m.label_at));
                if let Some(c) = m.rgb {
                    o.set("rgb", Json::nums(&c));
                }
                o
            })
            .collect();
        let scale = self.scale.as_ref().map(|s| project_file::MeasureScale { unit_per_px: s.unit_per_px, unit: s.unit.clone() });
        project_file::Measures { measurements, scale }
    }

    /// What an opened project holds. An entry that is no measurement is left out.
    pub fn from_project(measurements: &[Json], scale: Option<&project_file::MeasureScale>) -> Measures {
        let list = measurements
            .iter()
            .filter_map(|m| {
                let text = |k: &str| if let Some(Json::Str(s)) = m.get(k) { Some(s.clone()) } else { None };
                let points: Vec<Point2D> = if let Some(Json::Arr(a)) = m.get("points") { a.iter().filter_map(point_from).collect() } else { return None };
                let rgb = if let Some(Json::Arr(a)) = m.get("rgb") { Some([number(a.first())?, number(a.get(1))?, number(a.get(2))?]) } else { None };
                Some(Measurement {
                    id: text("id")?,
                    tool: RecordedMeasureTool::parse(&text("tool")?)?,
                    closed: matches!(m.get("closed"), Some(Json::Bool(true))),
                    label_at: m.get("labelAt").and_then(point_from).unwrap_or_else(|| centroid(&points)),
                    label: text("label").unwrap_or_default(),
                    points,
                    rgb,
                })
            })
            .collect();
        Measures { list, scale: scale.map(|s| MeasureScale { unit_per_px: s.unit_per_px, unit: s.unit.clone() }) }
    }
}

/// The instrument: which tool is armed, what is placed so far, and the refusal on screen.
#[derive(Debug, Clone)]
pub struct Ruler {
    pub tool: RecordedMeasureTool,
    pub pending: Vec<Point2D>,
    pub error: Option<String>,
    pub setting_scale: bool,
    /// The pixel distance between the two scale points, once both are placed.
    pub scale_px: Option<f64>,
    pub scale_value: String,
    pub scale_unit: String,
    /// Put the keyboard in the scale's value box at the next draw.
    pub focus_scale: bool,
    /// The vertex the arrow keys move: a measurement's id and which of its points.
    pub active: Option<(String, usize)>,
    next_id: u64,
    key: Option<(KeyInputs, Option<std::sync::Arc<ColorScale>>)>,
}

impl Default for Ruler {
    fn default() -> Self {
        Ruler {
            tool: RecordedMeasureTool::Slope,
            pending: Vec::new(),
            error: None,
            setting_scale: false,
            scale_px: None,
            scale_value: String::new(),
            scale_unit: "mm".into(),
            focus_scale: false,
            active: None,
            next_id: 0,
            key: None,
        }
    }
}

/// What the color key is sampled from: it is read again when any of these changes.
#[derive(Debug, Clone, PartialEq)]
struct KeyInputs {
    image: u64,
    points: Vec<(String, f64, f64, Vec<String>)>,
    log: bool,
    /// The values typed for the edges of its bands.
    typed: Vec<(f64, f64)>,
}

impl Ruler {
    /// Drop what is half placed.
    pub fn abandon(&mut self) {
        self.pending.clear();
        self.error = None;
        self.setting_scale = false;
        self.scale_px = None;
    }

    pub fn guidance_tool(&self) -> GuidanceMeasureTool {
        match self.tool {
            RecordedMeasureTool::Distance => GuidanceMeasureTool::Distance,
            RecordedMeasureTool::Angle => GuidanceMeasureTool::Angle,
            RecordedMeasureTool::Area => GuidanceMeasureTool::Area,
            RecordedMeasureTool::Slope => GuidanceMeasureTool::Slope,
            RecordedMeasureTool::Color => GuidanceMeasureTool::Colour,
        }
    }
}

/// How a measurement reads now.
#[derive(Debug, Clone, PartialEq)]
pub struct MeasureView {
    pub id: String,
    pub tool: RecordedMeasureTool,
    pub value: String,
    pub note: Option<String>,
    pub swatch: Option<Rgb>,
}

impl MeasureView {
    pub fn text(&self) -> String {
        match &self.note {
            Some(n) => format!("{} ({n})", self.value),
            None => self.value.clone(),
        }
    }
}

/// What the armed tool measures against, for the line over the list.
#[derive(Debug, Clone, PartialEq)]
pub enum MeasureReference {
    Chart,
    Scale(String),
    Degrees,
    ColorKey,
    ColorOnly,
    NoScale,
    NoXyAxes,
}

impl Workspace {
    fn xy_ready(&self) -> bool {
        self.session.is_calibrated() && self.session.get_config().axes_kind.as_str() == "xy"
    }

    /// The calibrated color key, sampled out of the picture; only once something needs it.
    pub fn refresh_color_key(&mut self) {
        self.sample_color_key();
        // a bubble's value is worked out in the session, which has no picture
        let key = self.ruler.key.as_ref().and_then(|(_, s)| s.clone()).filter(|_| self.session.color_is_value() && self.session.is_calibrated());
        let same = match (&key, self.session.color_key()) {
            (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        if !same {
            self.session.set_color_key(key);
        }
    }

    fn sample_color_key(&mut self) {
        let wanted = self.ruler.tool == RecordedMeasureTool::Color || self.measures.list.iter().any(|m| m.tool == RecordedMeasureTool::Color);
        // a heatmap's card and cells show the bands of its key
        let wanted = wanted || (self.is_heatmap() && self.session.is_calibrated() && (self.calib_expanded || !self.heatmap.cells.is_empty()));
        let wanted = wanted || (self.session.color_is_value() && self.session.is_calibrated());
        let Some(img) = self.image.clone().filter(|_| wanted) else {
            self.ruler.key = None;
            return;
        };
        let placed = &self.session.get_placed_points().0;
        let log = self.session.get_options().get("isLogValue").is_some_and(|v| v == "true");
        let points = placed.iter().map(|(k, p)| (k.clone(), p.px, p.py, p.values.clone())).collect();
        let typed = self.typed_key_edges();
        let inputs = KeyInputs { image: self.image_revision, points, log, typed: typed.clone() };
        if self.ruler.key.as_ref().is_some_and(|(i, _)| *i == inputs) {
            return;
        }
        let map = placed.iter().cloned().collect();
        let picture = SourceImage { data: &img.rgba, width: img.width, height: img.height };
        let scale = if self.is_heatmap() || self.reads_bubbles() { build_color_key(&map, &picture, log, &typed) } else { build_color_scale(&map, &picture, log) }.ok();
        self.ruler.key = Some((inputs, scale.map(std::sync::Arc::new)));
    }

    pub fn color_key(&self) -> Option<&ColorScale> {
        self.ruler.key.as_ref().and_then(|(_, s)| s.as_deref())
    }

    pub fn measure_view(&self, m: &Measurement) -> MeasureView {
        let plain = |value: String, note: Option<String>, swatch| MeasureView { id: m.id.clone(), tool: m.tool, value, note, swatch };
        let Some(tool) = geometric(m.tool) else {
            let Some(rgb) = m.rgb else { return plain("-".into(), None, None) };
            let r = colour_measure_reading(rgb, self.color_key());
            let note = r.calibrated.then(|| match (r.value, r.range) {
                (Some(v), _) => format!("[{}]", fmt_num(v)),
                (None, Some((a, b))) => format!("[{} to {}]", self.edge_text(a), self.edge_text(b)),
                (None, None) => "[not in range]".to_string(),
            });
            return plain(rgb_to_hex(rgb), note, Some(rgb));
        };
        let to_data = |x: f64, y: f64| self.session.get_axes().map(|a| a.pixel_to_data(x, y)).unwrap_or_default();
        let axes: Option<&dyn PixelToData> = if self.session.is_calibrated() { Some(&to_data) } else { None };
        let scale = self.measures.scale.as_ref();
        let Some(raw) = measurement_value(tool, &m.points, MeasureContext { scale, axes }) else { return plain("-".into(), None, None) };
        let n = raw.values.first().copied().unwrap_or(f64::NAN);
        if tool == MeasureTool::Slope {
            let value = if n.is_finite() { format!("slope {}", fmt_num(n)) } else { "slope \u{221e} (vertical)".into() };
            let note = slope_deltas(&m.points, axes).map(|(dx, dy)| format!("\u{394}y {} \u{b7} \u{394}x {}", fmt_num(dy), fmt_num(dx)));
            return plain(value, note, None);
        }
        let value = if raw.unit.is_empty() { fmt_num(n) } else { format!("{} {}", fmt_num(n), raw.unit).replace(" \u{b0}", "\u{b0}") };
        if tool == MeasureTool::Angle {
            return plain(value, None, None);
        }
        let note = if scale.is_some() {
            let px = measurement_pixel_value(tool, &m.points).unwrap_or(0.0);
            format!("{} px{}", fmt_num(px), if tool == MeasureTool::Area { "\u{b2}" } else { "" })
        } else {
            "set a scale for real units".into()
        };
        plain(value, Some(note), None)
    }

    pub fn measure_views(&self) -> Vec<MeasureView> {
        self.measures.list.iter().map(|m| self.measure_view(m)).collect()
    }

    pub fn measure_reference(&self) -> MeasureReference {
        match self.ruler.tool {
            RecordedMeasureTool::Slope if self.xy_ready() => MeasureReference::Chart,
            RecordedMeasureTool::Slope => MeasureReference::NoXyAxes,
            RecordedMeasureTool::Distance | RecordedMeasureTool::Area => match &self.measures.scale {
                Some(s) => MeasureReference::Scale(format!("1 px = {} {}", fmt_num(s.unit_per_px), s.unit)),
                None => MeasureReference::NoScale,
            },
            RecordedMeasureTool::Color if self.color_key().is_some() => MeasureReference::ColorKey,
            RecordedMeasureTool::Color => MeasureReference::ColorOnly,
            RecordedMeasureTool::Angle => MeasureReference::Degrees,
        }
    }

    fn new_measure_id(&mut self) -> String {
        // past every id in the document, so one from an opened project is never given twice
        let used = self.measures.list.iter().filter_map(|m| m.id.strip_prefix("meas-")?.parse::<u64>().ok()).max().unwrap_or(0);
        self.ruler.next_id = self.ruler.next_id.max(used) + 1;
        format!("meas-{}", self.ruler.next_id)
    }

    fn record_measurement(&mut self, tool: RecordedMeasureTool, points: Vec<Point2D>, closed: bool, label: String, label_at: Point2D) {
        let rgb = match (tool, &self.image, points.first()) {
            (RecordedMeasureTool::Color, Some(i), Some(p)) => sample_pixel_rgb(&PixelSource { data: &i.rgba, width: i.width, height: i.height }, p.x, p.y),
            _ => None,
        };
        let id = self.new_measure_id();
        self.measures.list.insert(0, Measurement { id, tool, points, closed, label, label_at, rgb });
        self.ruler.pending.clear();
        self.ruler.error = None;
        self.commit();
    }

    pub fn select_measure_tool(&mut self, tool: RecordedMeasureTool) {
        self.ruler.abandon();
        self.ruler.tool = tool;
    }

    pub fn measure_click(&mut self, x: f64, y: f64) {
        let pts: Vec<(f64, f64)> = self.session.get_data_points().iter().map(|p| (p.px, p.py)).collect();
        let point = snap_to_nearest_point(x, y, &pts, self.view.scale);
        let result = {
            let to_data = |x: f64, y: f64| -> Vec<Option<f64>> { self.session.get_axes().map(|a| a.pixel_to_data(x, y).into_iter().map(Some).collect()).unwrap_or_default() };
            resolve_measure_click(point, &self.ruler.pending, self.ruler.setting_scale, Some(self.ruler.tool), self.xy_ready(), self.session.is_calibrated().then_some(&to_data))
        };
        match result {
            MeasureClickResult::Refuse { message } => self.ruler.error = Some(message),
            MeasureClickResult::Collect { points } => {
                if !self.ruler.setting_scale {
                    self.ruler.error = None;
                }
                self.ruler.pending = points;
            }
            MeasureClickResult::ScaleDraft { points, distance_px } => {
                self.ruler.pending = points;
                self.ruler.scale_px = Some(distance_px);
                self.ruler.focus_scale = true;
            }
            MeasureClickResult::Record { tool, points, label_at, slope } => self.record_measurement(tool, points, false, slope.map(fmt_num).unwrap_or_default(), label_at),
        }
    }

    pub fn finish_area(&mut self) {
        if self.ruler.pending.len() < 3 {
            self.ruler.error = Some(AREA_NEEDS_THREE.into());
            return;
        }
        let points = std::mem::take(&mut self.ruler.pending);
        let at = centroid(&points);
        self.record_measurement(RecordedMeasureTool::Area, points, true, String::new(), at);
    }

    pub fn start_set_scale(&mut self) {
        self.ruler.abandon();
        self.ruler.setting_scale = true;
    }

    pub fn confirm_set_scale(&mut self) {
        match scale_from_draft(self.ruler.scale_px, &self.ruler.scale_value, &self.ruler.scale_unit) {
            Err(e) => self.ruler.error = Some(e),
            Ok(s) => {
                self.measures.scale = Some(MeasureScale { unit_per_px: s.unit_per_px, unit: s.unit });
                self.ruler.abandon();
                self.commit();
            }
        }
    }

    pub fn delete_measurement(&mut self, id: &str) {
        self.measures.list.retain(|m| m.id != id);
        if self.ruler.active.as_ref().is_some_and(|(a, _)| a == id) {
            self.ruler.active = None;
        }
        self.commit();
    }

    /// Take hold of one vertex of a recorded measurement, for the arrow keys.
    pub fn select_measure_vertex(&mut self, id: &str, vertex: usize) {
        if self.measures.list.iter().any(|m| m.id == id && vertex < m.points.len()) {
            self.active_point = None;
            self.active_handle = None;
            self.ruler.active = Some((id.to_string(), vertex));
        }
    }

    /// Move the vertex in hand, in image pixels, its label following. The caller commits once the key is let go.
    pub fn nudge_measure(&mut self, dx: f64, dy: f64) {
        let Some((id, vertex)) = self.ruler.active.clone() else { return };
        let Some(m) = self.measures.list.iter_mut().find(|m| m.id == id) else { return };
        let Some(p) = m.points.get_mut(vertex) else { return };
        p.x += dx;
        p.y += dy;
        m.label_at = centroid(&m.points);
    }

    /// The measurement layer of a new figure: none.
    pub fn clear_measurements(&mut self) {
        self.measures = Measures::default();
        self.ruler.active = None;
        self.ruler.abandon();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::tests::{calibrated, captured};
    use plottracer_engine::tool_mode::ToolMode;

    fn measuring(mut w: Workspace, tool: RecordedMeasureTool) -> Workspace {
        w.set_mode(ToolMode::Measure);
        w.select_measure_tool(tool);
        w
    }

    #[test]
    fn a_slope_reads_in_the_axes_units() {
        let mut w = measuring(calibrated(), RecordedMeasureTool::Slope);
        w.canvas_click(50.0, 250.0);
        w.canvas_click(350.0, 50.0);
        let v = &w.measure_views()[0];
        assert_eq!((v.value.as_str(), v.note.as_deref()), ("slope 10", Some("\u{394}y 100 \u{b7} \u{394}x 10")));
    }

    #[test]
    fn a_slope_without_axes_is_refused_and_says_what_it_needs() {
        let mut w = measuring(captured(), RecordedMeasureTool::Slope);
        w.canvas_click(50.0, 250.0);
        assert!(w.ruler.error.is_some() && w.measures.is_empty());
    }

    #[test]
    fn a_scale_set_later_rereads_the_distance_before_it() {
        let mut w = measuring(captured(), RecordedMeasureTool::Distance);
        w.canvas_click(10.0, 10.0);
        w.canvas_click(110.0, 10.0);
        assert_eq!(w.measure_views()[0].text(), "100 px (set a scale for real units)");
        w.start_set_scale();
        w.canvas_click(0.0, 0.0);
        w.canvas_click(50.0, 0.0);
        w.ruler.scale_value = "5".into();
        w.confirm_set_scale();
        assert_eq!(w.measure_views()[0].text(), "10 mm (100 px)");
        assert_eq!(w.measure_reference(), MeasureReference::Scale("1 px = 0.1 mm".into()));
        w.undo();
        assert_eq!(w.measures.scale, None);
    }

    #[test]
    fn an_area_closes_only_with_three_corners() {
        let mut w = measuring(captured(), RecordedMeasureTool::Area);
        w.canvas_click(0.0, 0.0);
        w.canvas_click(10.0, 0.0);
        w.finish_area();
        assert_eq!(w.ruler.error.as_deref(), Some(AREA_NEEDS_THREE));
        w.canvas_click(10.0, 20.0);
        w.finish_area();
        assert_eq!(w.measure_views()[0].value, "100 px\u{b2}");
        assert!(w.measures.list[0].closed && w.ruler.pending.is_empty());
    }

    #[test]
    fn a_nudged_vertex_changes_the_value() {
        let mut w = measuring(captured(), RecordedMeasureTool::Distance);
        w.canvas_click(10.0, 10.0);
        w.canvas_click(110.0, 10.0);
        w.select_measure_vertex("meas-1", 1);
        w.nudge_measure(10.0, 0.0);
        assert_eq!(w.measure_views()[0].value, "110 px");
        assert_eq!(w.measures.list[0].label_at, Point2D { x: 65.0, y: 10.0 });
    }

    #[test]
    fn a_color_keeps_what_it_saw() {
        let mut w = measuring(captured(), RecordedMeasureTool::Color);
        w.canvas_click(10.0, 10.0);
        let v = &w.measure_views()[0];
        assert_eq!((v.value.as_str(), v.note.as_deref()), ("#ffffff", None));
        assert_eq!(w.measure_reference(), MeasureReference::ColorOnly);
    }

    #[test]
    fn the_project_form_reads_back_the_same() {
        let mut w = measuring(captured(), RecordedMeasureTool::Area);
        for (x, y) in [(0.0, 0.0), (10.0, 0.0), (10.0, 20.0)] {
            w.canvas_click(x, y);
        }
        w.finish_area();
        w.select_measure_tool(RecordedMeasureTool::Color);
        w.canvas_click(3.0, 4.0);
        w.measures.scale = Some(MeasureScale { unit_per_px: 0.5, unit: "\u{b5}m".into() });
        let p = w.measures.to_project();
        assert_eq!(Measures::from_project(&p.measurements, p.scale.as_ref()), w.measures);
        // the next one gets a name of its own
        let mut other = measuring(captured(), RecordedMeasureTool::Color);
        other.measures = w.measures.clone();
        other.canvas_click(1.0, 1.0);
        assert_eq!(other.measures.list[0].id, "meas-3");
    }

    #[test]
    fn the_saved_label_is_what_the_web_app_saves() {
        let label = |w: &Workspace, i: usize| match w.measures.to_project().measurements[i].get("label") {
            Some(Json::Str(s)) => s.clone(),
            other => panic!("{other:?}"),
        };
        let mut w = measuring(calibrated(), RecordedMeasureTool::Slope);
        w.canvas_click(50.0, 250.0);
        w.canvas_click(350.0, 50.0);
        w.select_measure_tool(RecordedMeasureTool::Distance);
        w.canvas_click(50.0, 250.0);
        w.canvas_click(350.0, 250.0);
        assert_eq!((label(&w, 1).as_str(), label(&w, 0).as_str()), ("10", ""), "a slope's figure, and nothing for a distance");
        // an older file's own label goes out as it came in
        let mut p = w.measures.to_project();
        p.measurements[0].set("label", Json::Str("50 mm".into()));
        w.measures = Measures::from_project(&p.measurements, None);
        assert_eq!(label(&w, 0), "50 mm");
    }

    #[test]
    fn a_new_type_starts_without_measurements_and_undo_brings_them_back() {
        let mut w = measuring(calibrated(), RecordedMeasureTool::Distance);
        w.canvas_click(10.0, 10.0);
        w.canvas_click(110.0, 10.0);
        w.change_type("pie");
        assert!(w.measures.is_empty());
        w.undo();
        assert_eq!(w.measures.list.len(), 1);
    }

    #[test]
    fn leaving_the_ruler_drops_what_is_half_placed() {
        let mut w = measuring(captured(), RecordedMeasureTool::Distance);
        w.canvas_click(10.0, 10.0);
        w.set_mode(ToolMode::Pan);
        assert!(w.ruler.pending.is_empty());
    }

    #[test]
    fn numbers_read_to_four_figures() {
        assert_eq!([fmt_num(1234.56), fmt_num(0.1), fmt_num(f64::INFINITY)], ["1235", "0.1", "\u{221e}"]);
    }
}
