//! What an agent is told of the window (`agentTools.ts`): the facts gathered elsewhere, the words and the plan of a
//! picture decided here. A series and a point are counted from 1, as on screen; every result names the series it is
//! about.

use plottracer_core::algorithms::curve_fit::js_to_precision;
use plottracer_core::algorithms::find_lines::geom::js as v8;
use plottracer_core::model::math_functions::js;

pub const NOT_CALIBRATED: &str = "This figure is not calibrated yet. Run detect_axes to place its calibration points (capture_figure and set_graph_type first, if get_state says they are not done); the user then checks the points and presses Calibrate in PlotTracer. Or ask the user to calibrate it. Then call get_state.";
pub const CHALLENGE_REFUSAL: &str = "The Trace Challenge is traced by hand.";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// What Find lines read off a line's printed label.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelOffer {
    pub text: String,
    pub value: Option<f64>,
    pub refused: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SeriesFacts {
    /// From 0; the agent sees it from 1.
    pub index: usize,
    pub name: String,
    pub color: [f64; 3],
    pub points: usize,
    pub level: Option<(f64, String)>,
    pub selected: bool,
    /// What it holds when its record is not points.
    pub record: Option<String>,
    pub label_read: Option<LabelOffer>,
    pub curve_fit: Option<String>,
    pub geometry: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct FigureFacts {
    pub name: Option<String>,
    pub width: f64,
    pub height: f64,
    pub page: Option<(usize, usize)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalibPoint {
    pub label: String,
    pub px: f64,
    pub py: f64,
    pub values: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScreenTool {
    pub name: String,
    pub greyed: Option<String>,
    pub choices: Vec<String>,
    pub greyed_choices: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GraphType {
    pub id: String,
    pub label: String,
    pub suggested: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarksUp {
    pub count: usize,
    pub up: bool,
}

/// Where the work stands. An `Option` of an `Option` is the web app's "not said" beside "there is none".
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Facts {
    pub figure: Option<FigureFacts>,
    /// Where the figure has several: each graph's name, type and points, and whether it is the one in hand.
    pub graphs: Vec<(String, String, usize, bool)>,
    pub graph_type: String,
    pub calibrated: bool,
    pub by_agent: bool,
    /// The step the walk is on, how many there are, and its label.
    pub step: Option<(usize, usize, String)>,
    pub tip: Option<String>,
    pub series: Vec<SeriesFacts>,
    /// What kind, where, and the sentence.
    pub places: Vec<(String, [f64; 2], String)>,
    pub working: Option<String>,
    pub calibration: Vec<CalibPoint>,
    pub screen_tools: Vec<ScreenTool>,
    pub resolution: Option<String>,
    /// Kind, value, note.
    pub measurements: Vec<(String, String, Option<String>)>,
    pub measure_scale: Option<String>,
    pub marks: Option<MarksUp>,
    pub figure_kind: Option<String>,
    pub captured: Option<bool>,
    pub graph_types: Vec<GraphType>,
    pub data_area: Option<Option<Region>>,
    pub legend: Option<Option<Region>>,
    pub challenge: bool,
    pub names_offered: Vec<String>,
}

pub fn num(v: f64) -> String {
    js::number_to_string(v)
}

/// A number to so many figures, without the zeros that pad it.
pub fn figures(v: f64, n: usize) -> String {
    num(js::string_to_number(&js_to_precision(v, n)))
}

pub fn fixed(v: f64, n: usize) -> String {
    num(js::string_to_number(&v8::to_fixed(v, n)))
}

/// To one decimal.
pub fn r1(v: f64) -> String {
    num(js::round(v * 10.0) / 10.0)
}

fn whole(v: f64) -> String {
    num(js::round(v))
}

/// A rectangle in figure pixels, as every agent result gives one.
pub fn box_text(r: &Region) -> String {
    format!("x {} to {}, y {} to {}", whole(r.x), whole(r.x + r.width), whole(r.y), whole(r.y + r.height))
}

pub fn graph_types_list(types: &[GraphType]) -> String {
    types.iter().map(|t| format!("{} ({}{})", t.id, t.label, if t.suggested { ", suggested" } else { "" })).collect::<Vec<_>>().join(", ")
}

pub fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

pub fn describe_series(s: &SeriesFacts) -> String {
    let level = s.level.as_ref().map_or("no level".into(), |(v, source)| format!("level {} ({source})", num(*v)));
    let offered = match &s.label_read {
        None => String::new(),
        Some(l) => match l.value {
            Some(v) if !s.level.as_ref().is_some_and(|(lv, source)| source == "label" && *lv == v) => format!(", its label reads \"{}\" = {} (offered; use_label_read takes it)", l.text, num(v)),
            Some(_) => String::new(),
            None => {
                let read = if l.text.is_empty() { "could not be read".to_string() } else { format!("read as \"{}\"", l.text) };
                format!(", its label {read} was not used{}", l.refused.as_ref().filter(|r| !r.is_empty()).map(|r| format!(" - {r}")).unwrap_or_default())
            }
        },
    };
    let holds = s.record.clone().unwrap_or_else(|| counted(s.points, "point", "points"));
    let hex: String = s.color.iter().map(|&c| format!("{:02x}", js::round(c) as i64)).collect();
    let fit = s.curve_fit.as_ref().map(|f| format!(", curve fit {f}")).unwrap_or_default();
    let geometry = s.geometry.as_ref().map(|g| format!(", geometry: {g}")).unwrap_or_default();
    format!("[{}] \"{}\" - {holds}, {level}{offered}, color #{hex}{fit}{geometry}{}", s.index + 1, s.name, if s.selected { ", selected on screen" } else { "" })
}

pub fn series_list(series: &[SeriesFacts]) -> String {
    if series.is_empty() {
        return "There are no series.".into();
    }
    format!("The series are:\n{}", series.iter().map(|s| format!("  {}", describe_series(s))).collect::<Vec<_>>().join("\n"))
}

fn calib_points(points: &[CalibPoint]) -> String {
    let one = |p: &CalibPoint| format!("{} at pixel ({}, {}){}", p.label, r1(p.px), r1(p.py), p.values.iter().map(|(l, v)| format!(", {l} = {v}")).collect::<String>());
    points.iter().map(one).collect::<Vec<_>>().join("; ")
}

fn screen_tool(t: &ScreenTool) -> String {
    let mut s = t.name.clone();
    if !t.choices.is_empty() {
        s += &format!(", whose card offers {}", t.choices.join(", "));
        if !t.greyed_choices.is_empty() {
            s += &format!(", and grays {}", t.greyed_choices.iter().map(|(n, why)| format!("{n} (\"{why}\")")).collect::<Vec<_>>().join(", "));
        }
    }
    if let Some(why) = &t.greyed {
        s += &format!(", grayed: \"{why}\"");
    }
    s
}

pub fn describe_state(st: &Facts) -> String {
    let Some(f) = &st.figure else {
        return "No figure is open in PlotTracer. Open one with open_figure (list_folder shows what you may open), or ask the user to open one.".into();
    };
    let mut out: Vec<String> = Vec::new();
    let page = f.page.map(|(p, n)| format!(", page {p} of {n}")).unwrap_or_default();
    out.push(format!("Figure: {}{page}, {} × {} pixels.", f.name.as_deref().unwrap_or("unnamed"), num(f.width), num(f.height)));
    if let Some(k) = &st.figure_kind {
        out.push(format!("The calibration card says: \"{k}\""));
    }
    if st.challenge {
        out.push(format!("A Trace Challenge round is being played. {CHALLENGE_REFUSAL} Your tools that change data are refused until it ends."));
    }
    if st.captured == Some(false) {
        out.push("The figure is not captured yet: capture_figure makes it (or a region of it) the figure to calibrate and trace on, as Capture figure does.".into());
    }
    if !st.graphs.is_empty() {
        let one = |(i, (name, kind, points, active)): (usize, &(String, String, usize, bool))| format!("[{}] \"{name}\" ({kind}, {}{})", i + 1, counted(*points, "point", "points"), if *active { ", in hand" } else { "" });
        out.push(format!("Graphs on this figure: {}. All below, and every tool, is about the one in hand; go_to_graph takes another.", st.graphs.iter().enumerate().map(one).collect::<Vec<_>>().join(", ")));
    }
    out.push(format!("Graph type: {}.", st.graph_type));
    if !st.calibrated && !st.graph_types.is_empty() {
        out.push(format!("Graph types: {}. set_graph_type picks one.", graph_types_list(&st.graph_types)));
    }
    if let Some(area) = &st.data_area {
        out.push(match area {
            Some(a) => format!("Data area: {}. The automatic tools search only inside it.", box_text(a)),
            None => "Data area: not marked (mark_data_area, or detect_axes finds it).".into(),
        });
    }
    if let Some(legend) = &st.legend {
        out.push(match legend {
            Some(l) => format!("Legend: marked, {}; every reader leaves it out, and auto_extract reads its entries.", box_text(l)),
            None => "Legend: not marked (detect_legend, or mark_legend).".into(),
        });
    }
    if !st.names_offered.is_empty() {
        let names: Vec<String> = st.names_offered.iter().map(|n| format!("\"{n}\"")).collect();
        out.push(format!("Category names offered (read from the labels): {}. use_category_names takes them.", names.join(", ")));
    }
    let placed = |lead: &str| if st.calibration.is_empty() { String::new() } else { format!(" {lead}: {}.", calib_points(&st.calibration)) };
    out.push(if st.calibrated && st.by_agent {
        format!("Calibration: done by the agent, not checked by a person.{}", placed("The points Automatic axis detection placed"))
    } else if st.calibrated {
        format!("Calibration: done (by the user).{}", placed("The points they placed"))
    } else {
        let step = st.step.as_ref().map(|(i, n, label)| format!(" The walk is on step {} of {n}: \"{label}\".", i + 1)).unwrap_or_default();
        format!("Calibration: not done.{step}{} {NOT_CALIBRATED}", placed("Placed so far"))
    });
    if st.calibrated {
        out.extend(st.resolution.clone());
    }
    out.extend(st.working.clone());
    if let Some(m) = &st.marks {
        out.push(if m.up { format!("Your marks on the figure: {}, up.", m.count) } else { "Your marks on the figure: taken down by the person.".into() });
    }
    if let Some(t) = st.tip.as_ref().filter(|t| !t.is_empty()) {
        out.push(format!("On screen now: \"{t}\""));
    }
    if !st.screen_tools.is_empty() {
        out.push(format!("The user's tools on screen (the left rail, top to bottom): {}.", st.screen_tools.iter().map(screen_tool).collect::<Vec<_>>().join("; ")));
    }
    out.push(format!("Series ({}):", st.series.len()));
    out.extend(st.series.iter().map(|s| format!("  {}", describe_series(s))));
    if !st.measurements.is_empty() {
        out.push(format!("Measurements ({}, newest first, as the Measurements card lists them):", st.measurements.len()));
        out.extend(st.measurements.iter().map(|(kind, value, note)| format!("  - {kind}: {value}{}", note.as_ref().map(|n| format!(" ({n})")).unwrap_or_default())));
    }
    if let Some(s) = &st.measure_scale {
        out.push(format!("Measure scale: {s}."));
    }
    if !st.places.is_empty() {
        out.push(format!("Places to check ({}):", st.places.len()));
        out.extend(st.places.iter().map(|(kind, at, text)| format!("  - {kind} at ({}, {}): {text}", whole(at[0]), whole(at[1]))));
    }
    out.join("\n")
}

/// What one figure pixel is worth on each axis, at a place. None where the axes are not two numbers.
pub fn pixel_resolution(to_data: impl Fn(f64, f64) -> Vec<f64>, x: f64, y: f64) -> Option<String> {
    let at = |v: Vec<f64>, i: usize| v.get(i).copied().unwrap_or(f64::NAN);
    let dx = (at(to_data(x + 1.0, y), 0) - at(to_data(x, y), 0)).abs();
    let dy = (at(to_data(x, y + 1.0), 1) - at(to_data(x, y), 1)).abs();
    (dx > 0.0 && dy > 0.0 && dx.is_finite() && dy.is_finite()).then(|| {
        format!(
            "One figure pixel is about {} in X and {} in Y here, so neighboring points can read the same value: that is the figure's resolution, not a fault.",
            figures(dx, 3),
            figures(dy, 3)
        )
    })
}

/// The longest side a picture may have: what a vision model takes in without shrinking it again.
pub const MAX_PICTURE_SIDE: f64 = 1568.0;

#[derive(Debug, Clone, PartialEq)]
pub struct ViewPlan {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Picture pixels per figure pixel.
    pub scale: f64,
    pub out_width: usize,
    pub out_height: usize,
    pub note: Option<String>,
}

pub fn plan_view(w: f64, h: f64, region: Option<Region>, zoom: Option<f64>) -> Result<ViewPlan, String> {
    let r = region.unwrap_or(Region { x: 0.0, y: 0.0, width: w, height: h });
    let (x0, y0) = (r.x.floor().max(0.0), r.y.floor().max(0.0));
    let (x1, y1) = ((r.x + r.width).ceil().min(w), (r.y + r.height).ceil().min(h));
    if !(x1 > x0 && y1 > y0) {
        return Err(format!("That region is outside the figure, which is {} × {} pixels.", num(w), num(h)));
    }
    let (width, height) = (x1 - x0, y1 - y0);
    let fit = MAX_PICTURE_SIDE / width.max(height);
    let zoom = zoom.filter(|z| z.is_finite());
    let scale = zoom.filter(|z| *z > 0.0).unwrap_or(fit.min(1.0)).min(fit);
    let note = zoom.filter(|z| scale < *z).map(|z| {
        format!("The zoom was reduced from {} to {} to keep the picture within {} pixels; ask for a smaller region to see it closer.", num(z), fixed(scale, 2), num(MAX_PICTURE_SIDE))
    });
    let side = |v: f64| js::round(v * scale).max(0.0) as usize;
    Ok(ViewPlan { x: x0, y: y0, width, height, scale, out_width: side(width), out_height: side(height), note })
}

/// A close-up around these pixels, at a zoom that makes a point's placement checkable.
pub fn close_up_plan(points: &[(f64, f64)], w: f64, h: f64) -> Result<ViewPlan, String> {
    let span = |v: &dyn Fn(&(f64, f64)) -> f64| {
        let (lo, hi) = points.iter().map(v).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
        let (lo, hi) = (lo - 30.0, hi + 30.0);
        if hi - lo < 80.0 { ((lo + hi) / 2.0 - 40.0, (lo + hi) / 2.0 + 40.0) } else { (lo, hi) }
    };
    let ((x0, x1), (y0, y1)) = (span(&|p| p.0), span(&|p| p.1));
    let zoom = (640.0 / (x1 - x0).max(y1 - y0)).min(4.0).max(1.0);
    plan_view(w, h, Some(Region { x: x0, y: y0, width: x1 - x0, height: y1 - y0 }), Some(zoom))
}
