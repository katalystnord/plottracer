//! Where the work stands, read off the window itself: the bottom bar's sentence, the rail as it is drawn, the series
//! list, the places to check.

use crate::app::PlotTracerApp;
use crate::mcp::marks::{read_point, FindPoint};
use crate::mcp::state::{pixel_resolution, CalibPoint, Facts, FigureFacts, GraphType, LabelOffer, MarksUp, Region, ScreenTool, SeriesFacts};
use crate::measures::fmt_num;
use crate::overlays::Px;
use crate::places::PlaceSort;
use crate::rail::RailTool;
use crate::workspace::Workspace;
use plottracer_core::model::math_functions::js;
use plottracer_core::model::plot_data_axes::AnyAxes;
use plottracer_engine::auto_extract::shapes_counted;
use plottracer_engine::axes_type_configs::{all_axes_type_configs, config_by_id, AxesKind, ExportShape};
use plottracer_engine::calibration_session::CalibrationSession;
use plottracer_core::algorithms::curve_fit::js_to_precision;
use plottracer_engine::shapes::{too_few, ShapeKind};
use plottracer_engine::curve_fit_panel::{format_curve_fit_equation, get_curve_fit_state};
use plottracer_engine::data_area::DataArea;
use plottracer_engine::geometry_panel::{geometry_summary, get_geometry_state, run_geometry};
use plottracer_engine::tool_mode::{data_extraction_label, data_extraction_tool_greyed, DATA_EXTRACTION_TOOLS};
use serde_json::Value;

pub fn region(r: DataArea) -> Region {
    Region { x: r.x, y: r.y, width: r.width, height: r.height }
}

pub fn area(r: Region) -> DataArea {
    DataArea { x: r.x, y: r.y, width: r.width, height: r.height }
}

pub fn values_at(axes: &AnyAxes, x: f64, y: f64) -> Vec<f64> {
    axes.pixel_to_data(x, y)
}

/// How many of a series' shapes (bars, bins, boxes) have every corner placed.
pub fn whole_shapes(s: &CalibrationSession, i: usize) -> usize {
    s.get_tuple_rows(Some(i)).iter().filter(|r| r.points.iter().all(Option::is_some)).count()
}

/// A tuple type's record, counted as it is recorded: "8 points" for four bars would say nothing true. None where the
/// record is points.
pub fn record_count(s: &CalibrationSession, i: usize) -> Option<String> {
    let kind = s.get_shape(i as i64);
    if kind != ShapeKind::Points {
        let vertices = s.all_series().get(i).map_or(0, |d| d.get_count());
        let measure = s.measure_shape(i as i64).map_or(too_few(kind).to_string(), |m| {
            let unit = s.shape_units().map_or(String::new(), |u| format!(" {u}"));
            let six = |v: f64| js_to_precision(v, 6);
            m.area.map_or(format!("length {}{unit}", six(m.length)), |a| format!("area {} square{unit}, outline {}{unit}", six(a), six(m.length)))
        });
        return Some(format!("{} of {} ({measure})", if kind == ShapeKind::Area { "an area" } else { "a line" }, crate::mcp::state::counted(vertices, "vertex", "vertices")));
    }
    if !matches!(s.get_export_shape(), ExportShape::Tuples | ExportShape::Bins | ExportShape::Tiles) {
        return None;
    }
    let noun = s.get_config().tuple_noun.unwrap_or("box");
    let whole = whole_shapes(s, i);
    let half = s.get_tuple_rows(Some(i)).len() - whole;
    let clicks = s.all_series().get(i).map_or(0, |d| d.get_count());
    let half = if half > 0 { format!(", and {half} more half placed") } else { String::new() };
    Some(format!("{}{half} ({})", shapes_counted(whole as f64, noun), crate::mcp::state::counted(clicks, "click", "clicks")))
}

pub fn place_word(p: PlaceSort) -> &'static str {
    match p {
        PlaceSort::Bridge => "bridge",
        PlaceSort::Split => "split",
        PlaceSort::End => "end",
        PlaceSort::Unresolved => "unresolved",
        PlaceSort::Overlap => "overlap",
        PlaceSort::Markers => "markers",
        PlaceSort::Label => "label",
        PlaceSort::ErrorBars => "errorbars",
        PlaceSort::Legend => "legend",
        PlaceSort::Style => "style",
        PlaceSort::Shape => "shape",
        PlaceSort::Check => "check",
    }
}

/// A point as an agent is shown it.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub x: f64,
    pub y: f64,
    pub values: Option<Vec<f64>>,
    pub role: Option<String>,
    /// A bubble with a name or a value of its color: all of it in words.
    pub said: Option<String>,
}

/// A bubble's values: its size after them, or with no size key its diameter in pixels.
fn with_width(s: &CalibrationSession, series: usize, point: usize, mut v: Vec<f64>) -> Vec<f64> {
    if s.records_bubbles() {
        let d = s.bubble_diameter(series as i64, point as i64);
        v.push(d.map_or(f64::NAN, |d| s.size_scale().map_or((d * 10.0).round() / 10.0, |k| k.shown(d))));
    }
    v
}

pub fn points_of(s: &CalibrationSession, i: usize) -> Vec<Seen> {
    let Some(d) = s.all_series().get(i) else { return Vec::new() };
    let roles = s.get_data_point_roles_for(i as i64);
    let axes = s.get_axes();
    let worded = s.color_is_value() || (0..2).any(|a| s.names_along(a).is_some());
    let said = |k: usize| {
        use plottracer_core::model::export_values::ExportValue;
        let word = |v: ExportValue| match v {
            ExportValue::Num(n) => js::number_to_string(n),
            ExportValue::Text(t) => format!("\"{t}\""),
            ExportValue::Null => "?".into(),
        };
        worded.then(|| format!("({})", s.bubble_row(i as i64, k as i64).into_iter().map(word).collect::<Vec<_>>().join(", ")))
    };
    let one = |(k, p): (usize, &plottracer_core::model::dataset::PixelPoint)| Seen {
        x: p.x,
        y: p.y,
        values: axes.map(|a| values_at(a, p.x, p.y)).map(|v| with_width(s, i, k, v)),
        said: said(k),
        role: roles.get(k).copied().flatten().map(|r| r.as_str().to_string()),
    };
    d.all_points().iter().enumerate().map(one).collect()
}

/// Is this series of a number or a name the agent gave there, and which?
pub fn resolve_series(arg: Option<&Value>, series: &[SeriesFacts], what: &str) -> Result<usize, String> {
    let list = crate::mcp::state::series_list(series);
    match arg {
        None | Some(Value::Null) => {}
        Some(Value::String(s)) if s.is_empty() => {}
        Some(Value::Number(n)) => {
            let n = n.as_f64().unwrap_or(f64::NAN);
            return series.iter().find(|s| s.index as f64 == n - 1.0).map(|s| s.index).ok_or_else(|| format!("There is no series {}. {list}", js::number_to_string(n)));
        }
        Some(Value::String(s)) => {
            let want = js::trim(s);
            let hits: Vec<usize> = series.iter().filter(|s| js::trim(&s.name) == want).map(|s| s.index).collect();
            return match hits.as_slice() {
                [one] => Ok(*one),
                [] => Err(format!("No series is called \"{want}\". {list}")),
                more => Err(format!("{} series are called \"{want}\", so the name does not say which. Pass its number. {list}", more.len())),
            };
        }
        Some(_) => return Err(format!("{what} has to be a series number or a series name. {list}")),
    }
    Err(format!("Name the {what}: pass its number from get_state. {list}"))
}

impl Workspace {
    fn series_facts(&self) -> Vec<SeriesFacts> {
        let s = &self.session;
        let axes = s.get_axes();
        let heatmap = s.get_export_shape() == ExportShape::Heatmap;
        let one = |d: plottracer_engine::calibration_session::DatasetInfo| {
            let i = d.index as i64;
            let ds = &s.all_series()[d.index];
            let geometry = get_geometry_state(ds).zip(axes).map(|(g, a)| match run_geometry(ds, a, g.closed) {
                Ok(m) => geometry_summary(&m).replace('\n', ", "),
                Err(e) => e,
            });
            SeriesFacts {
                index: d.index,
                points: d.point_count,
                level: s.get_contour_level(i).map(|l| (l.value, l.source.as_str().to_string())),
                selected: d.active,
                record: if heatmap {
                    Some(format!("no points: a heatmap's record is its cells, {} read (export gives them)", self.heatmap.cells.len()))
                } else {
                    record_count(s, d.index)
                },
                label_read: s.get_label_read(i).map(|l| LabelOffer { text: l.text, value: l.value, refused: l.refused }),
                curve_fit: get_curve_fit_state(ds).map(|f| format_curve_fit_equation(&f)),
                geometry,
                name: d.name,
                color: d.color,
            }
        };
        s.get_dataset_infos().into_iter().map(one).collect()
    }

    /// What one pixel is worth in the middle of the data area.
    pub(crate) fn pixel_worth(&self) -> Option<String> {
        let axes = self.session.get_axes().filter(|_| self.session.get_config().axes_kind == AxesKind::Xy)?;
        let img = self.image.as_ref()?;
        let (x, y) = match self.session.get_data_area() {
            Some(a) => (a.x + a.width / 2.0, a.y + a.height / 2.0),
            None => (img.width as f64 / 2.0, img.height as f64 / 2.0),
        };
        pixel_resolution(|x, y| values_at(axes, x, y), x, y)
    }
}

impl PlotTracerApp {
    pub(crate) fn agent_series(&self) -> Vec<SeriesFacts> {
        self.w.series_facts()
    }

    fn agent_screen_tools(&self) -> Vec<ScreenTool> {
        let one = |(tool, name): (RailTool, &'static str)| {
            let greyed = self.rail_refusal(tool).map(str::to_string);
            let mut t = ScreenTool { name: name.into(), greyed, ..Default::default() };
            // the automatic tools are on the Data extraction card, so they are that entry's choices
            if tool == RailTool::DataExtraction && t.greyed.is_none() {
                let (config, by_hand) = (self.w.session.tool_mode_config(), self.w.challenge.by_hand());
                let all = self.w.auto_extract_greyed().map(str::to_string);
                let rest = DATA_EXTRACTION_TOOLS.iter().map(|&m| (data_extraction_label(m).unwrap_or_default(), data_extraction_tool_greyed(m, &config, by_hand)));
                for (name, why) in std::iter::once(("Auto-extract all series", all)).chain(rest) {
                    match why {
                        None => t.choices.push(name.into()),
                        Some(why) => t.greyed_choices.push((name.into(), why)),
                    }
                }
            }
            t
        };
        self.tools_on_rail().into_iter().map(one).collect()
    }

    pub(crate) fn agent_facts(&self) -> Facts {
        let w = &self.w;
        let s = &w.session;
        let placed = s.get_placed_points();
        let steps = s.get_steps();
        let calibration = steps
            .iter()
            .filter_map(|st| {
                let p = placed.get(&st.key)?;
                let values = st.value_fields.iter().enumerate().map(|(i, f)| (f.label.to_string(), p.values.get(i).cloned().unwrap_or_default())).filter(|(_, v)| !v.is_empty()).collect();
                Some(CalibPoint { label: st.label.clone(), px: p.px, py: p.py, values })
            })
            .collect();
        let suggested = w.suggestion.shown.as_deref();
        let tip = w.calib.refusal.clone().or_else(|| crate::legend_card::legend_tip(w).map(str::to_string)).unwrap_or_else(|| self.tip());
        let measure = |m: crate::measures::MeasureView| (m.tool.as_str().to_string(), m.value, m.note);
        Facts {
            figure: w.image.as_ref().map(|i| FigureFacts {
                name: Some(w.image_name.clone()).filter(|n| !n.is_empty()),
                width: i.width as f64,
                height: i.height as f64,
                page: w.documents.pager.as_ref().map(|p| (p.page, p.file.count())),
            }),
            graphs: w.graphs.list.iter().enumerate().map(|(i, g)| (g.name.clone(), config_by_id(w.graph_type_of(i)).map_or("", |c| c.label).to_string(), w.graph_points(i), i == w.graphs.active)).collect(),
            graph_type: s.get_config().label.into(),
            calibrated: s.get_axes().is_some(),
            by_agent: self.agents.calibrated_by_agent(w),
            step: if s.get_axes().is_none() { s.get_current_step().map(|c| (s.get_step_index(), steps.len(), c.label)) } else { None },
            tip: Some(tip),
            series: w.series_facts(),
            places: w.extraction.places.iter().map(|p| (place_word(p.sort).to_string(), p.at, w.place_text(p))).collect(),
            working: self.agents.rounds.as_ref().map(|(_, r)| r.describe()),
            calibration,
            screen_tools: self.agent_screen_tools(),
            resolution: w.pixel_worth(),
            measurements: w.measure_views().into_iter().map(measure).collect(),
            measure_scale: w.measures.scale.as_ref().map(|s| format!("1 px = {} {}", fmt_num(s.unit_per_px), s.unit)),
            marks: self.agents.marks_held(w).map(|m| MarksUp { count: m.marks.len(), up: m.up }),
            figure_kind: self.page_drawings.line().map(str::to_string),
            captured: Some(w.figure_captured),
            graph_types: all_axes_type_configs().iter().map(|c| GraphType { id: c.id.into(), label: c.label.into(), suggested: Some(c.id) == suggested }).collect(),
            data_area: Some(s.get_data_area().map(region)),
            legend: Some(s.get_legend_region().map(region)),
            challenge: w.challenge.by_hand(),
            names_offered: w.calib.name_offer.as_ref().map(|n| n.names.iter().map(|n| n.text.clone()).collect()).unwrap_or_default(),
        }
    }

    /// A mark that names a data point lands on that point, numbered as list_points numbers it.
    pub(crate) fn agent_marks(&self, args: &crate::mcp::args::Args) -> Result<Vec<crate::mcp::marks::AgentMark>, String> {
        let img = self.w.image.as_ref().ok_or("No figure is open in PlotTracer, so there is nothing to point at.")?;
        let find = |series: Option<&Value>, point: Option<&Value>| -> Result<(Px, String), String> {
            let all = self.agent_series();
            let i = resolve_series(series, &all, "series")?;
            let pts = points_of(&self.w.session, i);
            let which = format!("series [{}] \"{}\"", i + 1, all[i].name);
            match read_point(point).and_then(|k| Some((k, pts.get(k)?))) {
                Some((k, p)) => Ok(((p.x, p.y), format!("point {} of {which}", k + 1))),
                None => Err(format!("There is no point {} in {which}, which has {}.", crate::mcp::args::as_text(point), pts.len())),
            }
        };
        let find: FindPoint = &find;
        crate::mcp::marks::read_marks(args, img.width as f64, img.height as f64, Some(find))
    }
}
