//! What an agent may do (`agentDoing.ts`): each tool once, through the action a person takes, one undo step a call,
//! refused with the reason the screen gives and nothing half done. Every result names the series it is about.

use crate::app::PlotTracerApp;
use crate::export_menu::Rendered;
use crate::extraction::RunKind;
use crate::graphs::NewGraph;
use crate::mcp::args::{as_text, number, read_xy, Args};
use crate::mcp::cards::Card;
use crate::mcp::facts::{points_of, record_count, resolve_series, Seen};
use crate::mcp::marks::read_point;
use crate::mcp::reply::{made, refuse, settled, text, when, Content, Reply, Stage};
use crate::mcp::state::{close_up_plan, counted, describe_series, figures, fixed, graph_types_list, num, series_list, SeriesFacts, CHALLENGE_REFUSAL, NOT_CALIBRATED};
use crate::mcp::folder;
use crate::overlays::Px;
use crate::workspace::Workspace;
use plottracer_core::algorithms::curve_fit::CURVE_FIT_MAX_DEGREE;
use plottracer_core::algorithms::find_lines::geom::js as v8;
use plottracer_core::algorithms::nonlinear_fit::FIT_MODELS;
use plottracer_core::algorithms::sample_pixel::{sample_ink_rgb, PixelSource};
use plottracer_core::model::math_functions::js;
use plottracer_core::model::measurement_values::RecordedMeasureTool;
use plottracer_engine::graphs::SharedAxes;
use plottracer_engine::contour_level::ContourLevelSource;
use plottracer_engine::common_x::{apart_note, several_y, XValues};
use plottracer_engine::export_capability::ExportTarget;
use plottracer_engine::curve_fit_panel::{curve_fit_report, run_curve_fit, set_curve_fit_state, RunCurveFitOptions, POLYNOMIAL};
use plottracer_engine::geometry_panel::{geometry_summary, run_geometry, set_geometry_state, GeometryState};
use plottracer_engine::measure_capture::{scale_from_draft, AREA_NEEDS_THREE};
use plottracer_engine::shapes::ShapeKind;
use plottracer_engine::table_formats::TableFormat;
use plottracer_engine::tool_mode::{data_extraction_tool_greyed, ToolMode};
use serde_json::Value;

const BUSY: &str = "Find lines is still reading the figure, so nothing was undone. Call undo again when it has finished.";
const MAY_NOT_CALIBRATE: &str = "The user approves the calibration: they check the points and press Calibrate. (Settings \u{25b8} Agents \u{25b8} Agents may calibrate without me lets you press it.)";
const CALIBRATION_IS_THE_USERS: &str = "The figure is calibrated, and the calibration is the user's now: ask the user if it needs changing.";
const NEEDS_REGION: &str = "Give the rectangle as region: { x, y, width, height } in figure pixels (x right, y down from the top-left corner).";

/// The longest series name an agent may give, in characters.
const MAX_NAME: usize = 200;

const NEEDS_CALIBRATION: [&str; 29] = [
    "check_extraction", "find_error_bars", "add_series", "rename_series", "remove_series", "place_points", "place_guide_points", "move_point", "select_points", "delete_points", "split_line", "keep_markers", "join_lines", "move_to_line", "set_level", "set_shape",
    "use_label_read", "find_lines", "mask_area", "export", "auto_extract", "curve_fit", "clear_curve_fit", "geometry", "clear_geometry", "colour_trace", "fill_region", "erase", "use_category_names",
];
const BEFORE_CALIBRATE: [&str; 4] = ["capture_figure", "set_graph_type", "detect_axes", "calibrate"];
const DURING_CHALLENGE: [&str; 5] = ["list_folder", "list_points", "select_points", "export", "undo"];

/// Every tool of this file, so that a name that is none of them is told apart before anything else is said.
const TOOLS: [&str; 43] = [
    "check_extraction", "find_error_bars", "add_graph", "go_to_graph", "list_folder", "open_figure", "capture_figure", "set_graph_type", "mark_data_area", "detect_axes", "calibrate", "detect_legend", "mark_legend", "mark_size_key", "auto_extract", "colour_trace", "fill_region", "erase",
    "use_category_names", "add_series", "rename_series", "remove_series", "list_points", "place_points", "place_guide_points", "move_point", "select_points", "delete_points", "split_line", "keep_markers", "join_lines",
    "move_to_line", "set_level", "set_shape", "use_label_read", "find_lines", "mask_area", "curve_fit", "clear_curve_fit", "geometry", "clear_geometry", "measure", "set_scale",
];

/// The Data extraction card's tool a call uses: refused where the card grays it.
fn card_tool(name: &str) -> Option<ToolMode> {
    Some(match name {
        "find_lines" => ToolMode::FindLines,
        "colour_trace" => ToolMode::ColorTrace,
        "fill_region" => ToolMode::SegmentFill,
        "place_guide_points" => ToolMode::Interpolate,
        "place_points" => ToolMode::PlacePoint,
        "split_line" => ToolMode::Cut,
        _ => return None,
    })
}

fn fmt(v: f64) -> String {
    if v.fract() == 0.0 { num(v) } else { figures(v, 6) }
}

fn values_text(v: &Option<Vec<f64>>) -> String {
    let Some(v) = v else { return "no values".into() };
    format!("({})", v.iter().map(|&d| if d.is_finite() { fmt(d) } else { "?".into() }).collect::<Vec<_>>().join(", "))
}

/// What a point is worth, in words where it has names.
fn values_of(p: &crate::mcp::facts::Seen) -> String {
    p.said.clone().unwrap_or_else(|| values_text(&p.values))
}

fn quoted(names: impl IntoIterator<Item = String>) -> String {
    names.into_iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", ")
}

fn runs_of(idx: &[usize]) -> String {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for &i in idx {
        match runs.last_mut() {
            Some((_, b)) if i == *b + 1 => *b = i,
            _ => runs.push((i, i)),
        }
    }
    if runs.is_empty() {
        return "none".into();
    }
    runs.iter().map(|(a, b)| if a == b { a.to_string() } else { format!("{a}-{b}") }).collect::<Vec<_>>().join(", ")
}

/// Point numbers as the agent gives them, as indices.
fn read_indices(v: Option<&Value>) -> Option<Vec<usize>> {
    let mut out = Vec::new();
    for i in v?.as_array()?.iter().map(|i| read_point(Some(i))) {
        let i = i?;
        if !out.contains(&i) {
            out.push(i);
        }
    }
    Some(out)
}

fn pick_points(args: &Args, pts: &[Seen]) -> Result<Vec<usize>, String> {
    match (args.get("points"), args.get("region")) {
        (Some(_), Some(_)) => Err("Give points or region, not both.".into()),
        (Some(p), None) => {
            let mut idx = read_indices(Some(p)).ok_or("points has to be a list of point numbers from list_points.")?;
            let missing: Vec<String> = idx.iter().filter(|&&i| i >= pts.len()).map(|i| (i + 1).to_string()).collect();
            if !missing.is_empty() {
                return Err(format!("There is no point {}; this series' points are numbered 1 to {}.", missing.join(", "), pts.len()));
            }
            idx.sort_unstable();
            Ok(idx)
        }
        (None, Some(_)) => {
            let r = args.region("region").ok_or("region needs x, y, width and height in figure pixels, with width and height above 0.")?;
            Ok(pts.iter().enumerate().filter(|(_, p)| p.x >= r.x && p.x <= r.x + r.width && p.y >= r.y && p.y <= r.y + r.height).map(|(k, _)| k).collect())
        }
        (None, None) => Err("Give points (numbers from list_points) or region (a rectangle in figure pixels).".into()),
    }
}

impl Workspace {
    pub(crate) fn in_figure(&self, p: Px) -> bool {
        self.image.as_ref().is_some_and(|i| p.0 >= 0.0 && p.1 >= 0.0 && p.0 <= i.width as f64 && p.1 <= i.height as f64)
    }

    /// The series on screen is the one the step is about.
    fn take_series(&mut self, i: usize) {
        if self.session.get_active_dataset_index() != i {
            self.select_series(i);
        }
    }

    fn has_points(&self, i: usize) -> usize {
        self.session.all_series().get(i).map_or(0, |d| d.get_count())
    }

    /// Show these as the selection, as the user's own would be: kept, and drawn, in Select.
    fn show_selection(&mut self, series: usize, points: &[usize]) {
        self.take_series(series);
        if !points.is_empty() {
            self.set_mode(ToolMode::Select);
        }
        self.canvas.lines.clear();
        self.canvas.picked = None;
        self.selected = points.to_vec();
        self.active_point = if let [one] = points { Some(*one) } else { None };
    }

    /// The color under a pixel, as Find lines' own pipette reads it.
    fn ink_at(&self, (x, y): Px) -> Option<String> {
        let i = self.image.as_ref()?;
        let c = sample_ink_rgb(&PixelSource { data: &i.rgba, width: i.width, height: i.height }, x, y, 3)?;
        Some(crate::format::rgb_to_hex(c.map(|c| c as f64)))
    }

    /// A measurement, whole: the ruler's own clicks, one after another, snapped as they are with the figure at 100%:
    /// the person's zoom is not the agent's.
    fn measure_whole(&mut self, tool: RecordedMeasureTool, points: &[Px]) -> Result<(String, Option<String>), String> {
        let (was_view, was) = (self.view.scale, self.ruler.clone());
        self.view.scale = 1.0;
        self.select_measure_tool(tool);
        let before = self.measures.list.len();
        for &(x, y) in points {
            self.measure_click(x, y);
            if self.ruler.error.is_some() || self.measures.list.len() > before {
                break;
            }
        }
        if tool == RecordedMeasureTool::Area && self.ruler.error.is_none() {
            self.finish_area();
        }
        let refused = self.ruler.error.take();
        // the key is read only while a color is what is measured
        self.refresh_color_key();
        let shown = self.measures.list.first().map(|m| self.measure_view(m));
        self.view.scale = was_view;
        self.ruler.pending = was.pending;
        self.ruler.error = was.error;
        self.ruler.setting_scale = was.setting_scale;
        self.ruler.scale_px = was.scale_px;
        self.ruler.tool = was.tool;
        match (refused, shown) {
            (Some(why), _) => Err(why),
            (None, Some(m)) if self.measures.list.len() > before => Ok((m.value, m.note)),
            _ => Err("Those pixels did not make a measurement.".into()),
        }
    }
}

/// What a call has to know of its series and of its arguments.
struct Call<'a> {
    app: &'a mut PlotTracerApp,
    args: Args,
    series: Vec<SeriesFacts>,
}

impl Call<'_> {
    fn which(&self, key: &str, what: &str) -> Result<usize, String> {
        resolve_series(self.args.get(key), &self.series, what)
    }

    /// One series or several, each once.
    fn several(&self) -> Vec<Result<usize, String>> {
        match self.args.get("series") {
            Some(Value::Array(a)) => a.iter().map(|v| resolve_series(Some(v), &self.series, "series")).collect(),
            one => vec![resolve_series(one, &self.series, "series")],
        }
    }

    fn name(&self, i: usize) -> String {
        self.app.w.session.all_series().get(i).map(|d| d.name.clone()).unwrap_or_default()
    }

    fn named(&self, i: usize) -> String {
        let Some(d) = self.app.w.session.all_series().get(i) else { return format!("series [{}]", i + 1) };
        let record = record_count(&self.app.w.session, i).unwrap_or_else(|| counted(d.get_count(), "point", "points"));
        format!("series [{}] \"{}\" (now {record})", i + 1, d.name)
    }

    fn describe(&self, i: usize) -> String {
        self.app.agent_series().get(i).map(describe_series).unwrap_or_default()
    }

    fn list(&self) -> String {
        series_list(&self.app.agent_series())
    }

    fn ids_changed(&self) -> String {
        if self.app.w.session.series_count() == self.series.len() { String::new() } else { format!("\nThe series ids have changed. {}", self.list()) }
    }

    fn step(&mut self, label: impl Into<String>) {
        self.app.w.commit();
        self.app.agent_step(label);
    }

    /// The points asked for, each inside the figure.
    fn asked_points(&self) -> Result<Vec<Px>, String> {
        let list = self.args.get("points").and_then(Value::as_array).filter(|l| !l.is_empty()).ok_or("points has to be a list of {x, y} figure pixels, at least one.")?;
        self.inside(list, "placed")
    }

    fn inside(&self, list: &[Value], done: &str) -> Result<Vec<Px>, String> {
        let mut out = Vec::new();
        for (i, p) in list.iter().enumerate() {
            let Some(p) = read_xy(p).filter(|&p| self.app.w.in_figure(p)) else {
                let (w, h) = self.app.w.image.as_ref().map_or((0, 0), |i| (i.width, i.height));
                return Err(format!("Point {} is not a figure pixel: each point needs x and y as numbers inside the figure, which is {w} × {h}. Nothing was {done}.", i + 1));
            };
            out.push(p);
        }
        Ok(out)
    }

    fn at(&self, key: &str) -> Option<Px> {
        self.args.xy(key).filter(|&p| self.app.w.in_figure(p))
    }

    fn card(self, card: Card) -> Result<Stage, String> {
        Ok(self.app.agent_card(card))
    }
}

/// The words, and a picture of what the step touched once the screen shows it.
fn close_up(words: String, points: Vec<Px>) -> Stage {
    if points.is_empty() {
        return text(words).into();
    }
    settled(move |app, ctx| {
        let plan = app.w.image.as_ref().and_then(|i| close_up_plan(&points, i.width as f64, i.height as f64).ok());
        let Some(plan) = plan else { return text(words).into() };
        let Some(rx) = app.agent_picture(ctx, &plan, true) else { return text(words).into() };
        made(rx, move |_, png| {
            let Some(png) = png.flatten() else { return text(words).into() };
            let under = format!(
                "Close-up: figure pixels x {} to {}, y {} to {}, at zoom {}. The points this step touched are ringed as selected.",
                num(plan.x),
                num(plan.x + plan.width),
                num(plan.y),
                num(plan.y + plan.height),
                fixed(plan.scale, 3)
            );
            Reply { content: vec![Content::Text(words), Content::Picture(png), Content::Text(under)], refused: false }.into()
        })
    })
}

impl PlotTracerApp {
    fn agent_undo(&mut self) -> Reply {
        if self.w.extraction.busy() {
            return refuse(BUSY);
        }
        match self.agents.steps.check(self.w.stamp()) {
            Err(why) => refuse(why),
            Ok(label) => {
                self.w.undo();
                self.agents.step_undone();
                text(format!("Undid your last step: {label}."))
            }
        }
    }

    /// Answer one of the doing tools; None when the name is not one of them.
    pub(crate) fn agent_do(&mut self, name: &str, args: Args) -> Option<Stage> {
        if name == "undo" {
            return Some(self.agent_undo().into());
        }
        if !TOOLS.contains(&name) && name != "export" {
            return None;
        }
        Some(self.agent_do_known(name, args).unwrap_or_else(|why| refuse(why).into()))
    }

    fn agent_do_known(&mut self, name: &str, args: Args) -> Result<Stage, String> {
        let by_hand = self.w.challenge.by_hand();
        if by_hand && !DURING_CHALLENGE.contains(&name) {
            return Err(CHALLENGE_REFUSAL.into());
        }
        if self.w.image.is_none() {
            return Err("No figure is open in PlotTracer. Ask the user to open one.".into());
        }
        let calibrated = self.w.session.get_axes().is_some();
        // capturing again would cut the picture under the other graphs of the figure
        let cuts = name == "capture_figure" && self.w.waiting_graphs_have_work();
        if BEFORE_CALIBRATE.contains(&name) && calibrated || cuts {
            return Err(CALIBRATION_IS_THE_USERS.into());
        }
        if NEEDS_CALIBRATION.contains(&name) && !calibrated {
            self.agent_waits_for_calibration();
            return Err(NOT_CALIBRATED.into());
        }
        // refused with the card's own reason, before anything runs
        let greyed = match card_tool(name) {
            _ if name == "auto_extract" => self.w.auto_extract_greyed().map(str::to_string),
            _ if name == "check_extraction" && !self.w.can_check() => Some("Only points and lines can be checked against the figure so far: XY and Line.".into()),
            _ if name == "check_extraction" => self.w.check_greyed().map(str::to_string),
            Some(m) => data_extraction_tool_greyed(m, &self.w.session.tool_mode_config(), by_hand),
            None => None,
        };
        if let Some(why) = greyed {
            return Err(why);
        }
        let series = self.agent_series();
        let c = Call { app: self, args, series };
        match name {
            "capture_figure" => {
                let region = c.args.region("region");
                if c.args.get("region").is_some() && region.is_none() {
                    return Err(NEEDS_REGION.into());
                }
                c.card(Card::Capture(region))
            }
            "set_graph_type" => {
                let types = c.app.agent_facts().graph_types;
                let id = c.args.text("type").map(|t| js::trim(t).to_lowercase()).unwrap_or_default();
                match types.iter().find(|g| g.id == id || g.label.to_lowercase() == id) {
                    Some(t) => c.card(Card::GraphType(t.id.clone())),
                    None => {
                        let said = c.args.get("type").filter(|t| !t.is_null()).map(|t| as_text(Some(t))).unwrap_or_default();
                        Err(format!("There is no graph type \"{said}\". The types are: {}.", graph_types_list(&types)))
                    }
                }
            }
            "add_graph" => c.add_graph(),
            "go_to_graph" => c.go_to_graph(),
            "mark_data_area" | "mark_legend" | "mark_size_key" | "erase" => {
                if name == "mark_size_key" && !c.app.w.reads_bubbles() {
                    let label = c.app.w.session.get_config().label;
                    return Err(format!("A {label} figure has no size key; mark_size_key is for Bubble charts."));
                }
                let r = c.args.region("region").ok_or(NEEDS_REGION)?;
                if !c.app.w.in_figure((r.x, r.y)) || !c.app.w.in_figure((r.x + r.width, r.y + r.height)) {
                    let (w, h) = c.app.w.image.as_ref().map_or((0, 0), |i| (i.width, i.height));
                    return Err(format!("That rectangle is not inside the figure, which is {w} × {h} pixels."));
                }
                let values = c.args.get("values").and_then(Value::as_array).map(|v| v.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
                c.card(match name {
                    "mark_data_area" => Card::DataArea(r),
                    "mark_legend" => Card::MarkLegend(r),
                    "mark_size_key" => Card::MarkSizeKey(r, values),
                    _ => Card::Erase(r),
                })
            }
            "detect_axes" => c.card(Card::DetectAxes),
            "calibrate" if !c.app.settings.now.agent_may_calibrate => Err(MAY_NOT_CALIBRATE.into()),
            "calibrate" => c.card(Card::Calibrate),
            "detect_legend" => c.card(Card::DetectLegend),
            "auto_extract" => c.card(Card::AutoExtract),
            "check_extraction" => c.card(Card::Check),
            "find_error_bars" => c.find_error_bars(),
            "use_category_names" => c.card(Card::UseCategoryNames),
            "colour_trace" => {
                let given = c.args.text("colour").filter(|t| is_color(t)).map(str::to_lowercase);
                let color = given.or_else(|| c.app.w.ink_at(c.args.xy("at")?)).ok_or("Give the color as #rrggbb, or at: a figure pixel on the ink to take it from.")?;
                let scattered = c.args.text("shape") == Some("scatter");
                c.card(Card::ColorTrace { color, scattered })
            }
            "fill_region" => c.fill_region(),
            "add_series" => c.add_series(),
            "rename_series" => c.rename_series(),
            "remove_series" => c.remove_series(),
            "list_points" => c.list_points(),
            "place_points" => c.place_points(),
            "place_guide_points" => c.place_guide_points(),
            "move_point" => c.move_point(),
            "select_points" => {
                let i = c.which("series", "series")?;
                let pts = points_of(&c.app.w.session, i);
                let picked = pick_points(&c.args, &pts)?;
                c.app.w.show_selection(i, &picked);
                let numbers: Vec<usize> = picked.iter().map(|k| k + 1).collect();
                Ok(text(format!("Selected {} of the {} points of {} on screen: {}.", picked.len(), pts.len(), c.named(i), runs_of(&numbers))).into())
            }
            "delete_points" => c.delete_points(),
            "split_line" => c.split_line(),
            "keep_markers" => c.keep_markers(),
            "join_lines" => c.join_lines(),
            "move_to_line" => c.move_to_line(),
            "set_level" => c.set_level(),
            "set_shape" => c.set_shape(),
            "use_label_read" => c.use_label_read(),
            "find_lines" => c.find_lines(),
            "mask_area" => c.mask_area(),
            "curve_fit" | "clear_curve_fit" | "geometry" | "clear_geometry" => c.analysis(name),
            "measure" => c.measure(),
            "set_scale" => c.set_scale(),
            "export" => c.export(),
            // answered before a call gets here
            _ => Err("The folder is listed by PlotTracer itself, outside this window; try again.".into()),
        }
    }
}

fn is_color(t: &str) -> bool {
    t.len() == 7 && t.starts_with('#') && t[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

type Done = Result<Stage, String>;

impl Call<'_> {
    fn fill_region(self) -> Done {
        let i = self.which("series", "series")?;
        let at = self.at("at").ok_or("at has to be a figure pixel {x, y} inside the figure, on the region to fill.")?;
        self.app.w.take_series(i);
        let before: Vec<Px> = points_of(&self.app.w.session, i).iter().map(|p| (p.x, p.y)).collect();
        let said = self.app.agent_fill(at)?;
        // an area that has its outline already is left as it is: the region is the next one's
        let i = self.app.w.session.get_active_dataset_index();
        let all = points_of(&self.app.w.session, i);
        let had: std::collections::HashSet<(u64, u64)> = before.iter().map(|p| (p.0.to_bits(), p.1.to_bits())).collect();
        let added: Vec<usize> = (0..all.len()).filter(|&k| !had.contains(&(all[k].x.to_bits(), all[k].y.to_bits()))).collect();
        self.app.w.show_selection(i, &added);
        let words = format!("{said}\nInto {}.", self.named(i));
        Ok(close_up(words, added.iter().map(|&k| (all[k].x, all[k].y)).collect()))
    }

    /// The name given, or `missing`. The side panel draws it in every frame.
    fn asked_name(&self, missing: &str) -> Result<String, String> {
        let name = self.args.text("name").map(js::trim).unwrap_or_default();
        match name.chars().count() {
            0 => Err(missing.into()),
            1..=MAX_NAME => Ok(name.to_string()),
            _ => Err(format!("name has to be at most {MAX_NAME} characters.")),
        }
    }

    fn add_graph(self) -> Done {
        let types = self.app.agent_facts().graph_types;
        let id = self.args.text("type").map(|t| js::trim(t).to_lowercase()).unwrap_or_default();
        let Some(kind) = types.iter().find(|g| g.id == id || g.label.to_lowercase() == id) else {
            return Err(format!("type has to be a graph type. The types are: {}.", graph_types_list(&types)));
        };
        let shared = match self.args.text("axes") {
            Some("own_values") => SharedAxes::Along,
            Some("same") => SharedAxes::Both,
            Some("own") => SharedAxes::None,
            _ => return Err("axes has to be own_values, same or own.".into()),
        };
        self.app.w.add_graph(&NewGraph { kind: kind.id.clone(), shared })?;
        let name = self.app.w.graphs.active_name().unwrap_or_default().to_string();
        self.app.agent_step(format!("Added \"{name}\", a graph of type {}", kind.label));
        let next = if self.app.w.session.is_calibrated() {
            "It is calibrated, on the axes of the graph before it."
        } else if shared == SharedAxes::Along {
            "It has the X axis (or the categories) of the graph before it. The user places the two points of its own value axis and presses Calibrate; no tool places them."
        } else {
            "Next: detect_axes, or the user calibrates it."
        };
        Ok(text(format!("Added \"{name}\" ({}). It is the graph in hand: every tool is about it, and series are numbered from 1 in it. {next}", kind.label)).into())
    }

    fn go_to_graph(self) -> Done {
        let w = &mut self.app.w;
        let names: Vec<String> = w.graphs.list.iter().map(|g| g.name.clone()).collect();
        if names.is_empty() {
            return Err("This figure has one graph. add_graph adds another.".into());
        }
        let list = || names.iter().enumerate().map(|(i, n)| format!("[{}] \"{n}\"", i + 1)).collect::<Vec<_>>().join(", ");
        let by_number = self.args.get("graph").and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()?.checked_sub(1)).filter(|i| *i < names.len());
        let Some(i) = by_number.or_else(|| names.iter().position(|n| Some(n.as_str()) == self.args.text("graph").map(js::trim))) else {
            return Err(format!("graph has to be the number or the name of one. The graphs are: {}.", list()));
        };
        if w.extraction.busy() {
            return Err(BUSY.into());
        }
        w.switch_to_graph(i);
        Ok(text(format!("\"{}\" is the graph in hand. {}", names[i], series_list(&self.app.agent_series()))).into())
    }

    fn add_series(mut self) -> Done {
        let name = self.asked_name("name has to be the series' name.")?;
        let s = &mut self.app.w.session;
        let before = s.get_active_dataset_index();
        let i = s.add_dataset(None);
        if let Some(why) = s.rename_dataset(i, &name) {
            s.remove_dataset(i as i64);
            s.set_active_dataset(before as i64);
            return Err(format!("{why} {}", self.list()));
        }
        self.app.w.clear_selection();
        self.step(format!("Added series \"{name}\""));
        Ok(text(format!("Added {}. It is the selected series on screen. {}", self.named(i), self.list())).into())
    }

    fn rename_series(mut self) -> Done {
        let i = self.which("series", "series")?;
        let name = self.asked_name("name has to be the new name.")?;
        let old = self.name(i);
        if js::trim(&old) == name {
            return Ok(text(format!("{} already has that name.", self.named(i))).into());
        }
        if let Some(why) = self.app.w.session.rename_dataset(i, &name) {
            return Err(why);
        }
        self.app.w.take_series(i);
        self.step(format!("Renamed \"{old}\" to \"{name}\""));
        Ok(text(format!("Renamed \"{old}\" to {}.", self.named(i))).into())
    }

    fn remove_series(mut self) -> Done {
        let mut picked = Vec::new();
        for r in self.several() {
            let i = r.map_err(|e| format!("{e}\nNothing was removed."))?;
            if !picked.contains(&i) {
                picked.push(i);
            }
        }
        let names = quoted(picked.iter().map(|&i| self.name(i)));
        let was = self.app.w.session.get_active_dataset_index();
        // highest first, so those still to go stay where they are
        let mut down = picked.clone();
        down.sort_unstable_by(|a, b| b.cmp(a));
        for i in down {
            self.app.w.session.remove_dataset(i as i64);
        }
        let now = if picked.contains(&was) { self.app.w.session.get_active_dataset_index() } else { was - picked.iter().filter(|&&i| i < was).count() };
        self.app.w.show_selection(now, &[]);
        self.step(format!("Removed {names}"));
        Ok(text(format!("Removed {names}.\nThe series ids have changed. {}", self.list())).into())
    }

    fn list_points(self) -> Done {
        let i = self.which("series", "series")?;
        let pts = points_of(&self.app.w.session, i);
        let from = read_point(self.args.get("from")).unwrap_or(0).min(pts.len());
        // counted as a slice is: a negative end is from the back
        let end = (from as f64 + self.args.number("count").unwrap_or(50.0)).trunc();
        let end = if end < 0.0 { pts.len() as f64 + end } else { end }.clamp(from as f64, pts.len() as f64) as usize;
        let line = |k: usize| {
            let p = &pts[k];
            format!("  {}: pixel ({}, {}) \u{2192} {}{}", k + 1, fmt(p.x), fmt(p.y), values_of(p), p.role.as_ref().map(|r| format!(", {r}")).unwrap_or_default())
        };
        let lines: Vec<String> = (from..end).map(line).collect();
        let more = if end < pts.len() { format!("\n({} more; pass from: {} to see them.)", pts.len() - end, end + 1) } else { String::new() };
        let s = &self.app.w.session;
        let third = if !self.app.w.reads_bubbles() {
            String::new()
        } else if pts.iter().any(|p| p.said.is_some()) {
            format!("\nEach bubble: {}.", s.get_export_fields().join(", "))
        } else if s.size_scale().is_some() {
            "\nThe third value is the size, by the size key.".into()
        } else {
            "\nThe third value is the bubble's diameter in pixels; mark_size_key turns it into its size.".into()
        };
        let worth = self.app.w.pixel_worth().map(|r| format!("\n{r}")).unwrap_or_default();
        let lines = if lines.is_empty() { "  (no points)".into() } else { lines.join("\n") };
        Ok(text(format!("{}{third}{worth}\n{lines}{more}", self.describe(i))).into())
    }

    fn not_taken(&self, what: &str) -> String {
        format!("PlotTracer did not take these {what}. The screen says: \"{}\". Call get_state.", self.app.agent_facts().tip.unwrap_or_default())
    }

    fn place_points(mut self) -> Done {
        let i = self.which("series", "series")?;
        let pts = self.asked_points()?;
        let refusal = self.not_taken("points");
        self.app.w.take_series(i);
        let before = self.app.w.has_points(i);
        for &(x, y) in &pts {
            // the places are given, not aimed at: they do not depend on how large the figure is on the screen
            self.app.w.place_point_like_a_click(x, y, 0.0);
        }
        let took = self.app.w.has_points(i).saturating_sub(before);
        if took == 0 {
            return Err(refusal);
        }
        // a point placed into a line goes where it belongs, so it is not always the last
        let all = points_of(&self.app.w.session, i);
        let mut placed: Vec<usize> = Vec::new();
        for &(x, y) in &pts {
            if let Some(k) = (0..all.len()).find(|k| !placed.contains(k) && all[*k].x == x && all[*k].y == y) {
                placed.push(k);
            }
        }
        // a bubble's point stands in its middle, not where the click was
        if self.app.w.reads_bubbles() {
            placed = (before..all.len()).collect();
        }
        self.step(format!("Placed {} in \"{}\"", counted(took, "point", "points"), self.name(i)));
        self.app.w.show_selection(i, &placed);
        let at: Vec<Px> = placed.iter().map(|&k| (all[k].x, all[k].y)).collect();
        let words = if record_count(&self.app.w.session, i).is_some() {
            // a click is one corner of a bar, not a reading of its own: the record is what the agent is shown
            let clicks: Vec<String> = at.iter().enumerate().map(|(n, p)| format!("  click {}: pixel ({}, {})", n + 1, fmt(p.0), fmt(p.1))).collect();
            let recorded = self.app.agent_export(ExportTarget::Table(TableFormat::Csv), false, XValues::Recorded).map(|t| format!("\nAs PlotTracer records them now:\n{t}")).unwrap_or_default();
            format!("Placed {} in {}:\n{}{recorded}", counted(took, "click", "clicks"), self.named(i), clicks.join("\n"))
        } else {
            let rows: Vec<String> = placed.iter().map(|&k| format!("  {}: pixel ({}, {}) \u{2192} {}", k + 1, fmt(all[k].x), fmt(all[k].y), values_of(&all[k]))).collect();
            let moved = took.saturating_sub(placed.len());
            let shifted = if moved > 0 { format!("\n{moved} point(s) were moved onto the axis they belong to, as a click would be; list_points shows where.") } else { String::new() };
            format!("Placed {} in {}, recorded as clicks:\n{}{shifted}", counted(took, "point", "points"), self.named(i), rows.join("\n"))
        };
        Ok(close_up(words, at))
    }

    fn place_guide_points(mut self) -> Done {
        let i = self.which("series", "series")?;
        let pts = self.asked_points()?;
        let refusal = self.not_taken("guide points");
        self.app.w.take_series(i);
        let guides = |w: &Workspace| -> Vec<Seen> { points_of(&w.session, i) };
        let count = |all: &[Seen]| all.iter().filter(|p| p.role.as_deref() == Some("anchor")).count();
        let before = count(&guides(&self.app.w));
        for &(x, y) in &pts {
            self.app.w.session.add_anchor_point(x, y);
        }
        let all = guides(&self.app.w);
        let took = count(&all).saturating_sub(before);
        if took == 0 {
            return Err(refusal);
        }
        self.step(format!("Laid {} in \"{}\"", counted(took, "guide point", "guide points"), self.name(i)));
        let at: Vec<usize> = (0..all.len()).filter(|&k| all[k].role.as_deref() == Some("anchor")).collect();
        self.app.w.show_selection(i, &at);
        let rows: Vec<String> = pts.iter().enumerate().map(|(n, p)| format!("  guide point {}: pixel ({}, {})", n + 1, fmt(p.0), fmt(p.1))).collect();
        let words = format!(
            "Laid {} in {}: PlotTracer drew the curve through them, so the {} points between them come from that curve, not from the ink.\n{}",
            counted(took, "guide point", "guide points"),
            self.named(i),
            all.len() - at.len(),
            rows.join("\n")
        );
        Ok(close_up(words, at.iter().map(|&k| (all[k].x, all[k].y)).collect()))
    }

    fn move_point(mut self) -> Done {
        let i = self.which("series", "series")?;
        let pts = points_of(&self.app.w.session, i);
        let Some(k) = read_point(self.args.get("point")).filter(|k| *k < pts.len()) else {
            return Err(format!("{} has no point {}; its points are numbered 1 to {}.", self.describe(i), as_text(self.args.get("point")), pts.len()));
        };
        let to = self.at("to").ok_or("to has to be a figure pixel {x, y} inside the figure.")?;
        self.app.w.take_series(i);
        self.app.w.session.update_data_point_pixel(k as i64, to.0, to.1);
        let (was, now) = (&pts[k], points_of(&self.app.w.session, i).swap_remove(k));
        if (now.x, now.y) == (was.x, was.y) {
            return Err(if was.role.as_deref() == Some("interpolated") {
                format!("Point {} is interpolated between guide points, so it cannot be moved; move a guide point instead.", k + 1)
            } else {
                format!("Point {} did not move.", k + 1)
            });
        }
        self.step(format!("Moved point {} of \"{}\"", k + 1, self.name(i)));
        self.app.w.show_selection(i, &[k]);
        let snapped = if (now.x, now.y) == to { String::new() } else { format!(" It was kept on the axis it belongs to, as a drag would be, at pixel ({}, {}).", fmt(now.x), fmt(now.y)) };
        let words = format!("Moved point {} of {} from ({}, {}) to ({}, {}) \u{2192} {}.{snapped}", k + 1, self.named(i), fmt(was.x), fmt(was.y), fmt(now.x), fmt(now.y), values_text(&now.values));
        Ok(close_up(words, vec![(now.x, now.y)]))
    }

    fn delete_points(mut self) -> Done {
        let i = self.which("series", "series")?;
        let picked = pick_points(&self.args, &points_of(&self.app.w.session, i))?;
        if picked.is_empty() {
            return Err(format!("No point of {} is there, so nothing was deleted.", self.named(i)));
        }
        let name = self.name(i);
        self.app.w.take_series(i);
        let s = &mut self.app.w.session;
        if s.get_line_points(i as i64).is_some() {
            let which: Vec<(i64, i64)> = picked.iter().map(|&k| (i as i64, k as i64)).collect();
            s.remove_line_points(&which).map_err(|_| "A closed line's last point is its first one again: select the first point too, or delete another.")?;
        } else {
            s.remove_data_points(&picked.iter().map(|&k| k as i64).collect::<Vec<_>>());
        }
        self.app.w.clear_selection();
        let n = counted(picked.len(), "point", "points");
        self.step(format!("Deleted {n} from \"{name}\""));
        Ok(text(format!("Deleted {n} from series [{}] \"{name}\".{}", i + 1, self.ids_changed())).into())
    }

    fn split_line(mut self) -> Done {
        let i = self.which("series", "series")?;
        let n = self.app.w.session.get_line_points(i as i64).map_or(0, |l| l.len());
        let Some(k) = read_point(self.args.get("point")).filter(|k| *k < n) else {
            return Err(format!("{} has no point {} to cut at.", self.describe(i), as_text(self.args.get("point"))));
        };
        if let Some(why) = self.app.w.session.cut_line_at(i as i64, k as i64) {
            return Err(why);
        }
        self.app.w.take_series(i);
        self.app.w.clear_selection();
        self.step(format!("Cut \"{}\" at point {}", self.name(i), k + 1));
        Ok(text(format!("Cut {} at point {}.{}", self.named(i), k + 1, self.ids_changed())).into())
    }

    fn keep_markers(self) -> Done {
        let i = self.which("series", "series")?;
        let line = self.app.w.session.found_line_id(i as i64);
        let place = self.app.w.extraction.places.iter().find(|p| !p.markers.is_empty() && line.is_some_and(|id| p.line_ids.contains(&id)));
        let Some((place, n)) = place.map(|p| (p.id, p.markers.len())) else {
            return Err(format!("No markers are listed on {} in Places to check. Its points can be deleted or moved one by one.", self.describe(i)));
        };
        self.app.w.take_series(i);
        // a step of its own already
        self.app.w.keep_only_markers(&[place]);
        let n = counted(n, "marker", "markers");
        self.app.agent_step(format!("Kept only the {n} of \"{}\"", self.name(i)));
        Ok(text(format!("Kept only the {n} of {}.", self.named(i))).into())
    }

    fn join_lines(mut self) -> Done {
        let i = self.which("series", "series")?;
        let o = self.which("other", "other line")?;
        let (keep, other) = (self.name(i), self.name(o));
        if let Some(why) = self.app.w.session.join_lines(i as i64, o as i64) {
            return Err(why);
        }
        self.app.w.clear_selection();
        self.step(format!("Joined \"{other}\" onto \"{keep}\""));
        Ok(text(format!("Joined \"{other}\" onto \"{keep}\"; the gap between them is marked bridged.\nThe series ids have changed. {}", self.list())).into())
    }

    fn move_to_line(mut self) -> Done {
        let i = self.which("series", "series")?;
        let t = self.which("to", "line to move to")?;
        let idx = read_indices(self.args.get("points")).filter(|i| !i.is_empty()).ok_or("points has to be a list of point numbers from list_points.")?;
        let moved = self.app.w.session.move_points_to_line(i as i64, &idx.iter().map(|&k| k as i64).collect::<Vec<_>>(), t as i64);
        if moved == 0 {
            return Err("Nothing moved: both have to be lines (not guide-point curves or slotted series), different ones, and the points have to exist.".into());
        }
        self.app.w.take_series(t);
        self.app.w.clear_selection();
        let n = counted(moved, "point", "points");
        self.step(format!("Moved {n} from \"{}\" to \"{}\"", self.name(i), self.name(t)));
        Ok(text(format!("Moved {n} from {} to {}.", self.named(i), self.named(t))).into())
    }

    fn contours_only(&self, tool: &str) -> Result<(), String> {
        let c = self.app.w.session.get_config();
        if c.id == "contour" { Ok(()) } else { Err(format!("A {} figure has no levels; {tool} is for contour plots.", c.label)) }
    }

    /// What a series of an Area figure records, and whether its next point begins another ring.
    fn set_shape(mut self) -> Done {
        let i = self.which("series", "series")?;
        if !self.app.w.session.records_shapes() {
            let c = self.app.w.session.get_config();
            return Err(format!("A {} figure records no lines or areas of its own; set_shape is for Area figures.", c.label));
        }
        let kind = match self.args.text("shape") {
            Some(t) => Some(ShapeKind::parse(t).ok_or("shape has to be one of points, line, area.")?),
            None => None,
        };
        let ring = self.args.get("another_ring") == Some(&Value::Bool(true));
        if kind.is_none() && !ring {
            return Err("Give shape, another_ring, or both.".into());
        }
        let after = kind.unwrap_or(self.app.w.session.get_shape(i as i64));
        if ring && (after != ShapeKind::Area || self.app.w.has_points(i) < after.least()) {
            return Err(format!("{} is no area yet: another ring needs one of three points or more.", self.named(i)));
        }
        self.app.w.take_series(i);
        let mut said = Vec::new();
        if let Some(k) = kind {
            self.app.w.session.set_shape(i as i64, k);
            said.push(format!("{} records {}.", self.named(i), match k { ShapeKind::Points => "points", ShapeKind::Line => "a line", ShapeKind::Area => "an area" }));
        }
        if ring {
            self.app.w.ask_ring(true);
            said.push("The next point placed in it, or region filled, begins another ring.".into());
        }
        if let Some(r) = self.app.w.shape_reading(i) {
            said.push(r.unwrap_or_else(str::to_string));
        }
        if kind.is_some() {
            self.step(format!("Set what \"{}\" records", self.name(i)));
        }
        Ok(text(said.join(" ")).into())
    }

    fn set_level(mut self) -> Done {
        let i = self.which("series", "series")?;
        self.contours_only("set_level")?;
        let level = match self.args.get("level") {
            Some(Value::Null) => None,
            v => Some(number(v).ok_or("level has to be a number, or null to clear it.")?),
        };
        let s = &mut self.app.w.session;
        let before = s.get_contour_level(i as i64);
        if let Some(why) = s.set_contour_level(i as i64, level, ContourLevelSource::Typed) {
            return Err(why);
        }
        if s.get_contour_level(i as i64) == before {
            return Ok(text(format!("{} already has that level.", self.named(i))).into());
        }
        self.app.w.take_series(i);
        let (label, said) = match level {
            None => (format!("Cleared the level of \"{}\"", self.name(i)), format!("Cleared the level of {}.", self.named(i))),
            Some(v) => (format!("Set the level of \"{}\" to {}", self.name(i), fmt(v)), format!("Set the level of {} to {}, recorded as typed.", self.named(i), fmt(v))),
        };
        self.step(label);
        Ok(text(said).into())
    }

    /// The Error bars card's button; the name is this call's own, and the card keeps what the person typed.
    fn find_error_bars(self) -> Done {
        let name = self.args.text("name").map(js::trim).filter(|n| !n.is_empty()).ok_or("Give name: what the figure or its caption calls the error bars or the band, such as SD or 95% CI.")?;
        if name.chars().count() > MAX_NAME {
            return Err(format!("That name is longer than {MAX_NAME} characters."));
        }
        let name = name.to_string();
        let w = &mut self.app.w;
        let before = w.stamp();
        let theirs = std::mem::replace(&mut w.error_bars.base_name, name.clone());
        w.find_error_bars();
        w.error_bars.base_name = theirs;
        if let Some(why) = w.error_bars.notice.take() {
            return Err(why);
        }
        let said: Vec<String> = w.error_bars.found.iter().flatten().map(|(t, _)| t.clone()).collect();
        self.app.agent_step_if_changed(before, format!("Found error bars and bands ({name})"));
        Ok(text(said.join("\n")).into())
    }

    fn use_label_read(mut self) -> Done {
        self.contours_only("use_label_read")?;
        let mut picked: Vec<(usize, f64)> = Vec::new();
        for r in self.several() {
            let i = r.map_err(|e| format!("{e}\nNo level was taken."))?;
            let read = self.app.w.session.get_label_read(i as i64);
            let Some(v) = read.as_ref().and_then(|r| r.value) else {
                let why = read.and_then(|r| r.refused).filter(|r| !r.is_empty()).map(|r| format!(" ({r})")).unwrap_or_default();
                return Err(format!("{} has no label read on offer{why}; set_level types a level instead. No level was taken.", self.describe(i)));
            };
            if !picked.iter().any(|(p, _)| *p == i) {
                picked.push((i, v));
            }
        }
        let s = &mut self.app.w.session;
        picked.retain(|(i, v)| !s.get_contour_level(*i as i64).is_some_and(|l| l.source == ContourLevelSource::Label && l.value == *v));
        let Some(&(last, _)) = picked.last() else { return Ok(text("Those lines already have their label reads as levels.").into()) };
        for &(i, v) in &picked {
            s.set_contour_level(i as i64, Some(v), ContourLevelSource::Label);
        }
        self.app.w.take_series(last);
        self.step(format!("Took the label levels of {}", quoted(picked.iter().map(|(i, _)| self.name(*i)))));
        let took: Vec<String> = picked.iter().map(|(i, v)| format!("[{}] \"{}\" = {}", i + 1, self.name(*i), fmt(*v))).collect();
        Ok(text(format!("Took the label read as the level of {}, recorded as read from the label.", took.join(", "))).into())
    }

    fn find_lines(self) -> Done {
        let given = self.args.text("colour");
        if given.is_some_and(|c| !is_color(c)) {
            return Err("color has to be #rrggbb.".into());
        }
        let at = self.at("at");
        if self.args.get("at").is_some() && at.is_none() {
            return Err("at has to be a figure pixel {x, y} inside the figure.".into());
        }
        let color = given.map(str::to_lowercase).or_else(|| self.app.w.ink_at(at?)).ok_or("Give the lines' color as #rrggbb, or at: a figure pixel on a line to take it from.")?;
        let one = self.args.is_true("this_line_only");
        if one && at.is_none() {
            return Err("this_line_only needs at: a figure pixel on the line to find.".into());
        }
        let at = at.filter(|_| one);
        // the card shows what the agent asked for: its tool, its color, its result
        Ok(when(
            |app| !app.w.extraction.busy(),
            move |app, _| {
                app.w.pick_extraction_tool(ToolMode::FindLines);
                app.w.type_color(color.clone());
                app.w.extraction.applied = None;
                app.w.ask_run(at.map_or(RunKind::FindLines, |(x, y)| RunKind::FindOne([x, y])));
                when(
                    |app| !app.w.extraction.busy(),
                    move |app, _| {
                        let mut said = app.w.extraction.said.summary.clone().unwrap_or_default();
                        if said.ends_with("so its result was dropped.") {
                            said += " Call get_state.";
                        }
                        let Some(stamp) = app.w.extraction.applied.take() else { return refuse(said).into() };
                        app.agent_step_at(
                            stamp,
                            match at {
                                Some((x, y)) => format!("Found the line at ({}, {})", num(js::round(x)), num(js::round(y))),
                                None => format!("Found lines of color {color}"),
                            },
                        );
                        let places: Vec<String> = app
                            .w
                            .extraction
                            .places
                            .iter()
                            .map(|p| format!("  - {} at ({}, {}): {}", crate::mcp::facts::place_word(p.sort), num(js::round(p.at[0])), num(js::round(p.at[1])), app.w.place_text(p)))
                            .collect();
                        let places = if places.is_empty() { String::new() } else { format!("\nPlaces to check:\n{}", places.join("\n")) };
                        text(format!("The Find lines card says: \"{said}\"{places}\nColour {color}. {}", series_list(&app.agent_series()))).into()
                    },
                )
            },
        ))
    }

    fn mask_area(self) -> Done {
        let r = self.args.region("region").ok_or("region needs x, y, width and height in figure pixels, with width and height above 0.")?;
        let before = self.app.w.stamp();
        self.app.w.mask_area(crate::mcp::facts::area(r));
        if self.app.w.stamp() == before {
            return Err(self.app.w.calib.refusal.clone().unwrap_or_default());
        }
        self.app.agent_step("Masked an area");
        Ok(text(format!("Masked x {} to {}, y {} to {}: painted out, and Find lines will bridge a line across it.", fmt(r.x), fmt(r.x + r.width), fmt(r.y), fmt(r.y + r.height))).into())
    }

    fn analysis(mut self, name: &str) -> Done {
        let curve = name.contains("curve");
        let c = self.app.w.session.get_config();
        if (if curve { c.supports_curve_fit } else { c.supports_geometry }) != Some(true) {
            return Err(format!("{} is offered on XY graphs only, as its card is; this graph is {}.", if curve { "Curve Fit" } else { "Geometry" }, c.label));
        }
        let i = self.which("series", "series")?;
        self.app.w.take_series(i);
        let called = self.name(i);
        if name.starts_with("clear") {
            let d = self.app.w.session.get_dataset_mut();
            if curve {
                set_curve_fit_state(d, None);
            } else {
                set_geometry_state(d, None);
            }
            self.step(format!("Cleared the {} of \"{called}\"", if curve { "curve fit" } else { "geometry" }));
            return Ok(text(format!("Cleared the {} {}.", if curve { "curve fit on" } else { "geometry of" }, self.named(i))).into());
        }
        let s = &mut self.app.w.session;
        let Some(axes) = s.get_axes() else { return Err(NOT_CALIBRATED.into()) };
        if name == "geometry" {
            let closed = self.args.is_true("closed");
            let said = geometry_summary(&run_geometry(s.get_dataset(), axes, closed)?);
            set_geometry_state(s.get_dataset_mut(), Some(GeometryState { closed }));
            self.step(format!("Computed the geometry of \"{called}\""));
            return Ok(text(format!("Geometry of {}:\n{said}", self.named(i))).into());
        }
        let models: Vec<&str> = std::iter::once(POLYNOMIAL).chain(FIT_MODELS.iter().map(|m| m.id.as_str())).collect();
        let model = self.args.text("model").filter(|m| models.contains(m)).ok_or_else(|| format!("model has to be one of {}.", models.join(", ")))?;
        // the degree means something to a polynomial only, as on the card
        let degree = if model == POLYNOMIAL {
            let asked = self.args.get("degree").map_or(Some(1.0), Value::as_f64);
            asked.filter(|d| d.fract() == 0.0 && *d >= 1.0 && *d <= CURVE_FIT_MAX_DEGREE as f64).ok_or_else(|| format!("degree has to be a whole number from 1 to {CURVE_FIT_MAX_DEGREE}."))? as usize
        } else {
            1
        };
        let (x_min, x_max) = (self.args.number("x_min"), self.args.number("x_max"));
        if x_min.is_some() != x_max.is_some() {
            return Err("Give both x_min and x_max to fit part of the series, or neither to fit all of it.".into());
        }
        let fit = run_curve_fit(s.get_dataset(), axes, &RunCurveFitOptions { model: Some(model.into()), degree, restrict: x_min.is_some(), x_min, x_max })?;
        let said = curve_fit_report(&fit);
        set_curve_fit_state(s.get_dataset_mut(), Some(&fit));
        self.step(format!("Fitted a curve to \"{called}\""));
        Ok(text(format!("Curve fit on {}:\n{said}", self.named(i))).into())
    }

    fn measure(self) -> Done {
        let Some(kind) = self.args.text("kind").and_then(RecordedMeasureTool::parse) else { return Err("kind has to be one of distance, angle, area, slope, color.".into()) };
        let none = Vec::new();
        let pts = self.inside(self.args.get("points").and_then(Value::as_array).unwrap_or(&none), "measured")?;
        let (enough, why) = match kind {
            RecordedMeasureTool::Distance => (pts.len() == 2, "A distance takes 2 pixels: point A, then point B."),
            RecordedMeasureTool::Angle => (pts.len() == 3, "An angle takes 3 pixels: the vertex, then the two arms."),
            RecordedMeasureTool::Area => (pts.len() >= 3, AREA_NEEDS_THREE),
            RecordedMeasureTool::Slope => (pts.len() == 2, "A slope takes 2 pixels: two points on the line."),
            RecordedMeasureTool::Color => (pts.len() == 1, "A color takes 1 pixel."),
        };
        if !enough {
            return Err(why.into());
        }
        let (value, note) = self.app.w.measure_whole(kind, &pts)?;
        let word = kind.as_str();
        let done = format!("Measured {} {word}", if matches!(kind, RecordedMeasureTool::Angle | RecordedMeasureTool::Area) { "an" } else { "a" });
        self.app.agent_step(done.clone());
        let note = note.map(|n| format!(" ({n})")).unwrap_or_default();
        Ok(text(format!("{done}: {value}{note}. It is in the Measurements card and drawn on the figure.")).into())
    }

    fn set_scale(mut self) -> Done {
        let (Some(a), Some(b)) = (self.at("from"), self.at("to")) else { return Err("from and to need x and y as numbers inside the figure.".into()) };
        let distance = num(self.args.number("distance").unwrap_or(f64::NAN));
        let s = scale_from_draft(Some(v8::hypot(&[b.0 - a.0, b.1 - a.1])), &distance, self.args.text("unit").unwrap_or(""))?;
        let said = format!("1 px = {} {}", crate::measures::fmt_num(s.unit_per_px), s.unit);
        self.app.w.measures.scale = Some(plottracer_core::model::measurement_values::MeasureScale { unit_per_px: s.unit_per_px, unit: s.unit });
        self.step("Set the measure scale");
        Ok(text(format!("Scale set: {said}. Distances and areas now read in it, those already measured included.")).into())
    }

    /// Which X values the rows of an export stand at.
    fn rows_at(&self) -> Result<XValues, String> {
        let every = match self.args.text("x_values") {
            Some("every_series") => Some(XValues::EverySeries),
            Some("recorded") | None => None,
            _ => return Err("x_values has to be recorded or every_series.".into()),
        };
        let of = if self.args.get("x_values_of").is_some() { Some(XValues::Series(self.which("x_values_of", "x_values_of")?)) } else { None };
        let step = match self.args.get("x_step") {
            Some(_) => Some(XValues::Step(self.args.number("x_step").filter(|n| *n > 0.0).ok_or("x_step has to be a number above 0.")?)),
            None => None,
        };
        let asked: Vec<XValues> = [every, of, step].into_iter().flatten().collect();
        match asked[..] {
            [] => Ok(XValues::Recorded),
            [_] if self.app.w.x_axis().is_none() => Err("Rows at common X values need calibrated XY axes and a point.".into()),
            [one] => Ok(one),
            _ => Err("Give one of x_values, x_values_of and x_step.".into()),
        }
    }

    fn export(self) -> Done {
        let format = self.args.text("format").unwrap_or("");
        let target = match format {
            "csv" => ExportTarget::Table(TableFormat::Csv),
            "tsv" => ExportTarget::Table(TableFormat::Tsv),
            "json" => ExportTarget::Json,
            "geojson" => ExportTarget::GeoJson,
            _ => return Err("format has to be one of csv, tsv, json, geojson.".into()),
        };
        let mut which = format!("every series ({})", quoted(self.series.iter().map(|s| s.name.clone())));
        let one = self.args.get("series").is_some();
        if one {
            let i = self.which("series", "series")?;
            self.app.w.show_selection(i, &[]);
            which = format!("series [{}] \"{}\" alone", i + 1, self.name(i));
        }
        let rows_at = self.rows_at()?;
        let content = self.app.agent_export(target, !one, rows_at)?;
        let common = if rows_at == XValues::Recorded { String::new() } else {
            let left_out = self.app.agent_left_out(!one, rows_at);
            let left = left_out.join("");
            format!(" One table at common X values: between two recorded points Y is read off the straight line joining them, and it is blank past a series' ends. It is not the recorded points themselves.{left}")
        };
        let now = &self.app.settings.now;
        let shaped = format!(
            "The record of {which}. Shaped by the user's choices in PlotTracer (the Export menu and Settings): {}{}.",
            if self.app.full_precision() { "full precision" } else { "rounded to the figure's own resolution" },
            match (target, now.decimal_comma) {
                (ExportTarget::Json | ExportTarget::GeoJson, _) => "",
                (_, true) => ", decimal comma",
                _ => ", decimal point",
            }
        ) + &common;
        let both = |first: String, content: String, refused: bool| Reply { content: vec![Content::Text(first), Content::Text(content)], refused };
        let Some(name) = self.args.get("save_as") else { return Ok(both(shaped, content, false).into()) };
        let name = name.as_str().filter(|n| !js::trim(n).is_empty()).ok_or("save_as has to be a file name.")?.to_string();
        let allowed = self.app.agents.allowed();
        let edits = self.app.w.edits();
        let was = std::mem::replace(&mut self.app.w.export_all, !one);
        let whole = rows_at == XValues::Recorded && self.app.w.export_is_whole();
        self.app.w.export_all = was;
        let (tx, rx) = std::sync::mpsc::channel();
        let written = content.clone();
        std::thread::spawn(move || tx.send(folder::save(&allowed, &name, &written)));
        Ok(made(rx, move |app, saved| match saved.unwrap_or_else(|| Err("The file could not be written.".into())) {
            Ok(path) => {
                // as the Export menu's: written means saved, unless something changed meanwhile. One series of several
                // is not the work: marked saved, the next open_figure would discard the others
                if app.w.edits() == edits && whole {
                    app.w.mark_clean();
                }
                both(format!("{shaped} Saved to {}.", path.display()), content, false).into()
            }
            Err(why) => both(format!("{why} The data is below.\n{shaped}"), content, true).into(),
        }))
    }
}

impl PlotTracerApp {
    /// Sentences on what a table at common X values leaves out: series, and what hangs on them.
    fn agent_left_out(&mut self, all: bool, rows_at: XValues) -> Vec<String> {
        let was = (std::mem::replace(&mut self.w.export_all, all), std::mem::replace(&mut self.w.export_x, rows_at));
        let (series, apart) = self.w.common_x_left_out().and_then(Result::ok).unwrap_or_default();
        let other = self.w.left_out_of_common_x();
        (self.w.export_all, self.w.export_x) = was;
        let mut said: Vec<String> = apart_note(&apart).map(|n| format!(" {n}")).into_iter().collect();
        if !series.is_empty() {
            said.push(format!(" {}: not in this table.", several_y(&series)));
        }
        if !other.is_empty() {
            said.push(format!(" Not in it either: {}.", other.join(", ")));
        }
        said
    }

    /// The export's text: every series, or the active one alone.
    fn agent_export(&mut self, target: ExportTarget, all: bool, rows_at: XValues) -> Result<String, String> {
        let was = std::mem::replace(&mut self.w.export_all, all);
        let was_at = std::mem::replace(&mut self.w.export_x, rows_at);
        let (full, comma) = (self.full_precision(), self.decimal_comma());
        let r = self.w.render_export(target, full, comma);
        self.w.export_all = was;
        self.w.export_x = was_at;
        match r? {
            Rendered::Text(t) => Ok(t),
            _ => Err("That format is not text.".into()),
        }
    }
}
