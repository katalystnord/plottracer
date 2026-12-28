//! The Export menu, and what an export writes (`ExportMenu.tsx`; `exportData`, `saveImage` in `Workspace.tsx`). What a
//! file holds is the engine's (`export_assembly`); here is what the person chose and where the bytes go.

use crate::app::PlotTracerApp;
use crate::clock;
use crate::dialogs::Asked;
use crate::documents::{stem, Wanted};
use crate::icons::Icon;
use crate::raster::Raster;
use crate::theme;
use crate::widgets::{bar_button, checkbox};
use crate::workspace::Workspace;
use egui::{vec2, Rect, RichText, Sense, Shape, Stroke, Ui};
use plottracer_core::algorithms::error_extent::has_error_slots;
use plottracer_core::model::axes::xy::XYAxes;
use plottracer_core::model::export_precision::{PixelReadableAxes, PrecisionMode};
use plottracer_core::model::plot_data_axes::AnyAxes;
use plottracer_core::model::math_functions::js;
use plottracer_core::model::measurement_values::{measurement_value, MeasureContext, MeasureTool, PixelToData};
use plottracer_engine::axes_type_configs::option_bool;
use plottracer_engine::common_x::{apart_note, at_common_x, left_out_at_common_x, same_x_axis, several_y, usual_step, CommonX, OnAxes, XValues};
use plottracer_engine::colour_measure::colour_measure_reading;
use plottracer_engine::csv_export::{HeatmapExportCell, HeatmapKeyExport, HeatmapValueSource, MeasurementCsvRow};
use plottracer_engine::curve_fit_panel::get_curve_fit_state;
use plottracer_engine::export_assembly::{build_export_json, build_export_sections, build_geojson, rows_on_axes, ExportAssemblyInput, ExportScope};
use plottracer_engine::export_capability::{export_omission_note, format_limitation_note, ExportContent, ExportTarget};
use plottracer_engine::export_naming::{export_base_name, export_filter_name, NamedExportFormat};
use plottracer_engine::geometry_panel::get_geometry_state;
use plottracer_engine::graphs::{graphs_json, titled_by_graph};
use plottracer_engine::ods_export::sections_to_ods;
use plottracer_engine::table_formats::{render_table, RenderOptions, TableFormat, TableSection};
use plottracer_engine::xlsx_export::sections_to_xlsx;
use std::time::Duration;
use web_time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Data(ExportTarget),
    /// The figure with its marks, not the numbers.
    Picture,
}

impl ExportFormat {
    pub const CSV: ExportFormat = ExportFormat::Data(ExportTarget::Table(TableFormat::Csv));
}

/// In the menu's order; a spreadsheet is no text, so it has no copy button.
const FORMATS: [(ExportTarget, &str, bool); 10] = [
    (ExportTarget::Table(TableFormat::Csv), "CSV (.csv)", true),
    (ExportTarget::Table(TableFormat::Tsv), "TSV (.tsv)", true),
    (ExportTarget::Json, "JSON (.json)", true),
    (ExportTarget::GeoJson, "GeoJSON (.geojson)", true),
    (ExportTarget::Ods, "OpenDocument (.ods)", false),
    (ExportTarget::Xlsx, "Excel (.xlsx)", false),
    (ExportTarget::Table(TableFormat::Latex), "LaTeX table (.tex)", true),
    (ExportTarget::Table(TableFormat::Matlab), "MATLAB (.m)", true),
    (ExportTarget::Table(TableFormat::Python), "Python (.py)", true),
    (ExportTarget::Table(TableFormat::R), "R (.R)", true),
];

/// The refusal for GeoJSON off the Area type.
pub const NO_GEOJSON: &str = "GeoJSON holds the shapes of an Area figure; this one is of another graph type.";

/// The part of the sidebar's grip that stands on the canvas.
const GRIP: f32 = 4.0;

const COPIED_FOR: Duration = Duration::from_millis(1500);

#[derive(Default)]
pub struct ExportMenu {
    /// As ticked in the menu; None: the starting value from Settings.
    pub full_precision: Option<bool>,
    copied: Option<(ExportTarget, Instant)>,
    picture: Snapshot,
}

/// Saving the picture of the figure: one frame is drawn without what floats over it, and that frame is the picture.
#[derive(Default)]
enum Snapshot {
    #[default]
    No,
    /// The next frame leaves the floating things out and is taken.
    Asked(Asked),
    Drawing,
}

/// The rendered export: text, or a workbook still to be packed.
pub enum Rendered {
    Text(String),
    Ods(Vec<TableSection>),
    Xlsx(Vec<TableSection>),
}

impl Rendered {
    pub(crate) fn bytes(self) -> Result<Vec<u8>, String> {
        match self {
            Rendered::Text(t) => Ok(t.into_bytes()),
            Rendered::Ods(s) => sections_to_ods(&s, &clock::now()),
            Rendered::Xlsx(s) => sections_to_xlsx(&s, &clock::now()),
        }
    }
}

/// The dialog's filter name and the extension.
pub(crate) fn file_kind(t: ExportTarget) -> (&'static str, &'static str) {
    match t {
        ExportTarget::Json => (export_filter_name(NamedExportFormat::Json), "json"),
        ExportTarget::GeoJson => ("GeoJSON", "geojson"),
        ExportTarget::Ods => ("OpenDocument spreadsheet", "ods"),
        ExportTarget::Xlsx => ("Excel workbook", "xlsx"),
        ExportTarget::Table(f) => (export_filter_name(NamedExportFormat::Table(f)), f.extension()),
    }
}

impl Workspace {
    /// The measurements as an export writes them: the raw number and its unit, never the card's wording.
    pub fn measurement_rows(&self) -> Vec<MeasurementCsvRow> {
        let to_data = |x: f64, y: f64| self.session.get_axes().map(|a| a.pixel_to_data(x, y)).unwrap_or_default();
        let axes: Option<&dyn PixelToData> = if self.session.is_calibrated() { Some(&to_data) } else { None };
        let row = |m: &crate::measures::Measurement| {
            let tool = m.tool.as_str().to_string();
            let Some(kind) = MeasureTool::parse(&tool) else {
                let rgb = m.rgb?;
                let read = colour_measure_reading(rgb, self.color_key());
                return Some(MeasurementCsvRow { tool, value: read.value, range: read.range, unit: String::new(), colour: Some(crate::measures::rgb_to_hex(rgb)) });
            };
            let v = measurement_value(kind, &m.points, MeasureContext { scale: self.measures.scale.as_ref(), axes })?;
            Some(MeasurementCsvRow { tool, value: v.values.first().copied(), range: None, unit: v.unit.to_string(), colour: None })
        };
        self.measures.list.iter().filter_map(row).collect()
    }

    /// What the export would hold, for the note over the formats.
    pub fn export_content(&self) -> ExportContent {
        let ds = self.session.get_dataset();
        // a table at common X values holds none of these
        let recorded = !self.at_common_x();
        let (fit, geometry) = (recorded && get_curve_fit_state(ds).is_some(), recorded && get_geometry_state(ds).is_some());
        let measured = recorded && !self.measures.is_empty();
        let graphs = if self.exports_every_graph() { self.graphs.list.len() } else { 1 };
        ExportContent {
            section_count: graphs as f64 + [measured, fit, geometry].into_iter().filter(|b| *b).count() as f64,
            has_text_cells: self.session.get_dataset_infos().len() > 1 || measured || fit,
            has_source_document: self.documents.source.is_some(),
        }
    }

    pub fn render_export(&mut self, target: ExportTarget, full_precision: bool, decimal_comma: bool) -> Result<Rendered, String> {
        self.refresh_color_key();
        if self.exports_every_graph() && target != ExportTarget::GeoJson {
            return self.render_every_graph(target, full_precision, decimal_comma);
        }
        let Some(axes) = self.session.get_axes() else { return Err("Calibrate the axes before exporting data.".into()) };
        let measures = self.measurement_rows();
        let (cells, key) = self.heatmap_export();
        let precision = if full_precision { PrecisionMode::Full } else { PrecisionMode::Auto };
        let common = self.common_x(precision).transpose()?;
        let input = ExportAssemblyInput {
            session: &*self.session,
            axes,
            config_id: &self.config_id,
            scope: if self.export_all { ExportScope::All } else { ExportScope::Active },
            precision,
            measures: &measures,
            heatmap_cells: Some(&cells),
            heatmap_key: key.as_ref(),
            common_x: common.as_ref(),
        };
        Ok(match target {
            ExportTarget::Json => Rendered::Text(build_export_json(&input)),
            ExportTarget::GeoJson if self.session.records_shapes() => Rendered::Text(build_geojson(&input)),
            ExportTarget::GeoJson => return Err(NO_GEOJSON.into()),
            ExportTarget::Ods => Rendered::Ods(build_export_sections(&input)),
            ExportTarget::Xlsx => Rendered::Xlsx(build_export_sections(&input)),
            ExportTarget::Table(f) => Rendered::Text(render_table(&build_export_sections(&input), f, RenderOptions { decimal_comma })),
        })
    }

    /// The file is of every graph of the figure. A table at common X values is about the X of the graph in hand.
    fn exports_every_graph(&self) -> bool {
        self.graphs.several() && self.export_all && (self.export_x == XValues::Recorded || self.x_axis().is_none())
    }

    fn render_every_graph(&mut self, target: ExportTarget, full_precision: bool, decimal_comma: bool) -> Result<Rendered, String> {
        let inner = if target == ExportTarget::Json { ExportTarget::Json } else { ExportTarget::Ods };
        let parts = self.for_every_graph(|w, name| {
            let holds = w.graph_has_work() && !(w.session.is_calibrated() && w.graph_is_empty());
            if !holds {
                return Ok(None);
            }
            if !w.session.is_calibrated() {
                return Err(format!("Calibrate the axes of \"{name}\" before exporting data: it holds points."));
            }
            // by itself, as if the figure had no other
            let several = std::mem::take(&mut w.graphs);
            // rows at common X values are of the graph they were asked for: here each is its record
            let rows = std::mem::take(&mut w.export_x);
            let made = w.render_export(inner, full_precision, decimal_comma);
            (w.graphs, w.export_x) = (several, rows);
            made.map(|r| Some((name.to_string(), w.config_id.clone(), r)))
        });
        let parts: Vec<_> = parts.into_iter().collect::<Result<Vec<_>, String>>()?.into_iter().flatten().collect();
        if parts.is_empty() {
            return Err("No graph of this figure holds any data yet.".into());
        }
        let mut sections = Vec::new();
        let mut json = Vec::new();
        for (name, kind, made) in parts {
            match made {
                Rendered::Text(t) => json.push((name, kind, t)),
                Rendered::Ods(s) | Rendered::Xlsx(s) => sections.extend(titled_by_graph(&name, s)),
            }
        }
        Ok(match target {
            ExportTarget::Json | ExportTarget::GeoJson => Rendered::Text(graphs_json(&json)),
            ExportTarget::Ods => Rendered::Ods(sections),
            ExportTarget::Xlsx => Rendered::Xlsx(sections),
            ExportTarget::Table(f) => Rendered::Text(render_table(&sections, f, RenderOptions { decimal_comma })),
        })
    }

    /// Calibrated, but nothing has been read on it.
    fn graph_is_empty(&self) -> bool {
        self.session.all_series().iter().all(|s| s.get_count() == 0) && self.measures.is_empty() && self.heatmap.cells.is_empty()
    }

    /// Whether an export is one table at common X values instead of the points as recorded.
    fn at_common_x(&self) -> bool {
        self.export_x != XValues::Recorded && self.x_axis().is_some()
    }

    /// The rows chosen in the menu follow the active series, also while the menu is closed.
    fn rows_of_the_active_series(&mut self) {
        if matches!(self.export_x, XValues::Series(_)) {
            self.export_x = XValues::Series(self.session.get_active_dataset_index());
        }
    }

    /// What was recorded and is not in a table at common X values, in words.
    pub(crate) fn left_out_of_common_x(&self) -> Vec<&'static str> {
        let shown = |i: usize| self.export_all || i == self.session.get_active_dataset_index();
        let height = self.image.as_ref().map_or(0, |i| i.height);
        let waiting: Vec<_> = self.graphs.waiting().filter(|_| self.export_all).map(|g| g.session(height)).collect();
        let series = || {
            let here = self.session.all_series().iter().enumerate().filter(|(i, _)| shown(*i)).map(|(_, s)| s);
            here.chain(waiting.iter().flat_map(|w| w.all_series()))
        };
        [
            (series().any(|s| has_error_slots(s.get_slot_names())), "error bars"),
            (series().any(|s| get_curve_fit_state(s).is_some()), "fitted curves"),
            (series().any(|s| get_geometry_state(s).is_some()), "lengths and areas"),
            (!self.measures.is_empty(), "measurements"),
        ]
        .into_iter()
        .filter_map(|(there, what)| there.then_some(what))
        .collect()
    }

    /// The series at common X values, when the menu asks for that: those of every graph of the figure on this X axis,
    /// each read on its own Y axis.
    pub(crate) fn common_x(&self, precision: PrecisionMode) -> Option<Result<CommonX, String>> {
        self.over_common_x(precision, |graphs, wanted| at_common_x(graphs, wanted, precision)).map(|r| r.map(|(c, apart)| CommonX { apart, ..c }))
    }

    /// The series that table leaves out, and the graphs with another X axis, or why there is none; without filling the
    /// table, which the menu asks for at every frame.
    pub(crate) fn common_x_left_out(&self) -> Option<Result<(Vec<String>, Vec<String>), String>> {
        self.over_common_x(PrecisionMode::Auto, left_out_at_common_x)
    }

    fn over_common_x<T>(&self, precision: PrecisionMode, make: impl FnOnce(&[OnAxes], XValues) -> Result<T, String>) -> Option<Result<(T, Vec<String>), String>> {
        if self.export_x == XValues::Recorded {
            return None;
        }
        let scope = if self.export_all { ExportScope::All } else { ExportScope::Active };
        let in_hand = rows_on_axes(&*self.session, self.session.get_axes()?, &self.config_id, scope, precision)?;
        let mut wanted = self.export_x;
        if let XValues::Series(index) = wanted {
            match in_hand.1.iter().position(|i| *i == index) {
                Some(at) => wanted = XValues::Series(at),
                None => return Some(Err("The series whose X values were asked for is not among those exported.".into())),
            }
        }
        if !self.graphs.several() || !self.export_all {
            return Some(make(&[in_hand.0], wanted).map(|t| (t, Vec::new())));
        }
        let height = self.image.as_ref().map_or(0, |i| i.height);
        let sessions: Vec<_> = self.graphs.list.iter().map(|g| (&g.name, g.waiting.as_ref().map(|w| (w.session(height), &w.config_id)))).collect();
        let x_axis = in_hand.0.axes;
        let mut in_hand = Some(in_hand.0);
        let (mut on_it, mut names, mut apart) = (Vec::new(), Vec::new(), Vec::new());
        for (name, waiting) in &sessions {
            let graph = match waiting {
                None => in_hand.take(),
                Some((s, kind)) => s.get_axes().and_then(|a| rows_on_axes(s, a, kind, scope, precision)).map(|g| g.0).filter(|g| same_x_axis(x_axis, g)),
            };
            let Some(graph) = graph else {
                apart.push(name.to_string());
                continue;
            };
            if let (None, XValues::Series(at)) = (waiting, wanted) {
                wanted = XValues::Series(at + on_it.iter().map(|g: &OnAxes| g.rows.len()).sum::<usize>());
            }
            on_it.push(graph);
            names.push(name.as_str());
        }
        if on_it.len() > 1 {
            // as the graphs' own tables are titled
            for (g, name) in on_it.iter_mut().zip(names) {
                for s in &mut g.rows {
                    s.name = format!("{name}: {}", s.name);
                    if let Some(r) = &mut s.relation {
                        r.of = format!("{name}: {}", r.of);
                    }
                }
            }
        }
        Some(make(&on_it, wanted).map(|t| (t, apart)))
    }

    /// The X axis, where rows at common X values mean something, and how far the points go along it.
    pub(crate) fn x_axis(&self) -> Option<(&XYAxes, f64, f64)> {
        let AnyAxes::XY(a) = self.session.get_axes()? else { return None };
        let xs = self.session.all_series().iter().flat_map(|s| s.all_points()).filter_map(|p| PixelReadableAxes::pixel_to_data(a, p.x, p.y).first().copied()).filter(|x| x.is_finite());
        let (low, high) = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), x| (l.min(x), h.max(x)));
        (self.config_id == "xy" && low <= high).then_some((a, low, high))
    }

    /// Which X values the rows stand at.
    fn x_values_group(&mut self, ui: &mut Ui, icons: &mut crate::icons::Icons) {
        let Some((axes, low, high)) = self.x_axis() else {
            self.export_x = XValues::Recorded;
            return;
        };
        let (log, date, usual) = (axes.is_log_x(), axes.is_date(0), usual_step(axes, low, high));
        let small = |t: &str| RichText::new(t).size(theme::SMALL).color(theme::TEXT_SECONDARY);
        if self.export_step.is_empty() {
            self.export_step = usual.to_string();
        }
        let active = self.session.get_active_dataset_index();
        let named = self.session.all_series().get(active).map(|s| s.name.clone()).unwrap_or_default();
        self.rows_of_the_active_series();
        ui.label(small("Rows at"));
        let now = self.export_x;
        let mut pick = |ui: &mut Ui, on: bool, to: XValues, text: &str, tip: &str| {
            if crate::widgets::radio(ui, true, on, small(text)).on_hover_text(tip).clicked() {
                self.export_x = to;
            }
        };
        pick(ui, now == XValues::Recorded, XValues::Recorded, "the recorded points", "Every point as recorded, each series with X values of its own");
        pick(ui, now == XValues::EverySeries, XValues::EverySeries, "the X values of every series", "One table: one X column, and the Y of every exported series there");
        pick(ui, matches!(now, XValues::Series(_)), XValues::Series(active), &format!("the X values of \u{201c}{named}\u{201d}"), "One table: the X values of the active series, and the Y of every exported series there");
        let typed = |t: &str| js::string_to_number(&t.replace(',', "."));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let on = matches!(now, XValues::Step(_));
            let (before, after) = if log { ("", "X values a decade") } else if date { ("every", "days") } else { ("every", "along X") };
            let mut picked = crate::widgets::radio(ui, true, on, small(if before.is_empty() { " " } else { before })).on_hover_text("One table: evenly spaced X values, and the Y of every exported series there").clicked();
            let r = crate::widgets::on_white(ui, theme::CONTROL_EDGE, |ui| ui.add(egui::TextEdit::singleline(&mut self.export_step).desired_width(52.0).margin(vec2(3.0, 1.0))));
            crate::widgets::name(ui, &r, "Step between X values");
            picked |= r.gained_focus() || r.changed();
            ui.label(small(after));
            if picked || on {
                self.export_x = XValues::Step(typed(&self.export_step));
            }
        });
        let Some(common) = self.common_x_left_out() else { return };
        match common {
            Err(e) => crate::widgets::warning_line(ui, icons, &e),
            Ok((left_out, apart)) => {
                ui.add(egui::Label::new(small("Between two recorded points Y is read off the straight line joining them; past a series' ends it is blank. The file holds this one table.")).wrap());
                let missing = self.left_out_of_common_x();
                if !missing.is_empty() {
                    ui.add(egui::Label::new(small(&format!("Not in it: {}. The recorded points carry those.", missing.join(", ")))).wrap());
                }
                if !left_out.is_empty() {
                    crate::widgets::warning_line(ui, icons, &format!("{}. Not in this table.", several_y(&left_out)));
                }
                if let Some(note) = apart_note(&apart) {
                    ui.add(egui::Label::new(small(&note)).wrap());
                }
                let others = self.session.all_series().iter().filter(|s| s.get_count() > 0).count();
                if !self.export_all && others > 1 {
                    ui.add(egui::Label::new(small(&format!("Only \u{201c}{named}\u{201d}: Export is set to Active, beside the table."))).wrap());
                }
            }
        }
    }

    /// Whether the file holds everything recorded, so that writing it counts as saving the work.
    pub fn export_is_whole(&self) -> bool {
        // the recorded points are not in a table at common X values
        if self.at_common_x() {
            return false;
        }
        if !self.export_all && self.waiting_graphs_have_work() {
            return false;
        }
        let scope = if self.export_all { ExportScope::All } else { ExportScope::Active };
        let height = self.image.as_ref().map_or(0, |i| i.height);
        let whole = |s: &plottracer_engine::calibration_session::CalibrationSession| plottracer_engine::export_assembly::export_holds_all_work(s, scope, 1);
        if !self.graphs.waiting().all(|g| whole(&g.session(height))) {
            return false;
        }
        plottracer_engine::export_assembly::export_holds_all_work(&*self.session, scope, self.documents.figures.count())
    }

    pub fn export_file_name(&self, target: ExportTarget) -> String {
        let source = self.provenance.source.as_ref().and_then(|s| s.name.as_deref());
        format!("{}.{}", export_base_name(Some(&self.image_name), source), file_kind(target).1)
    }
}

impl PlotTracerApp {
    pub(crate) fn export(&mut self, f: ExportFormat, ctx: &egui::Context, frame: &eframe::Frame) {
        let target = match f {
            ExportFormat::Data(t) => t,
            ExportFormat::Picture => return self.save_picture(frame),
        };
        self.w.rows_of_the_active_series();
        let rendered = match self.w.render_export(target, self.full_precision(), self.decimal_comma()) {
            Ok(r) => r,
            Err(e) => {
                self.w.error = Some(e);
                return;
            }
        };
        self.w.error = None;
        // the shortcut writes without the menu, which would have said this
        if let Some(Ok((left_out, _))) = self.w.common_x_left_out().filter(|l| l.as_ref().is_ok_and(|l| !l.0.is_empty())) {
            self.w.error = Some(format!("{}. Not in the exported table.", several_y(&left_out)));
        }
        let (filter, ext) = file_kind(target);
        let asked = self.dialogs.save_file(&self.w.export_file_name(target), &[(filter, vec![ext]), ("All Files", vec!["*"])], frame);
        let whole = self.w.export_is_whole();
        self.write_out(ctx, asked, "Could not export the data", whole, move || rendered.bytes());
    }

    fn copy_export(&mut self, target: ExportTarget, ctx: &egui::Context) {
        self.w.rows_of_the_active_series();
        match self.w.render_export(target, self.full_precision(), self.decimal_comma()) {
            Ok(Rendered::Text(t)) => {
                self.w.error = None;
                ctx.copy_text(t);
                self.export_menu.copied = Some((target, Instant::now()));
                ctx.request_repaint_after(COPIED_FOR);
            }
            Ok(_) => {}
            Err(e) => self.w.error = Some(e),
        }
    }

    fn save_picture(&mut self, frame: &eframe::Frame) {
        if self.w.image.is_none() {
            self.w.error = Some("Open an image before saving a snapshot.".into());
            return;
        }
        self.w.error = None;
        let source = if self.w.image_name.is_empty() { "figure" } else { stem(&self.w.image_name) };
        let name = format!("{source}-annotated.png");
        let asked = self.dialogs.save_file(&name, &[("PNG image", vec!["png"]), ("All Files", vec!["*"])], frame);
        self.export_menu.picture = Snapshot::Asked(asked);
    }

    /// This frame is the picture being saved: what floats over the canvas stays out of it.
    pub(crate) fn drawing_picture(&mut self, ctx: &egui::Context) -> bool {
        match self.export_menu.picture {
            Snapshot::No => false,
            Snapshot::Asked(_) => {
                egui::Popup::close_all(ctx);
                true
            }
            Snapshot::Drawing => true,
        }
    }

    /// At the end of the frame `drawing_picture` was true for: take it, cut the canvas out of it, and write it.
    pub(crate) fn take_picture(&mut self, ctx: &egui::Context, canvas: Rect) {
        match std::mem::take(&mut self.export_menu.picture) {
            Snapshot::No => {}
            Snapshot::Asked(asked) => {
                let (tx, rx) = std::sync::mpsc::channel();
                let k = ctx.pixels_per_point();
                let repaint = ctx.clone();
                ctx.request_screenshot(move |img| {
                    let _ = tx.send(img);
                    repaint.request_repaint();
                });
                self.export_menu.picture = Snapshot::Drawing;
                let cut = move |img: &egui::ColorImage| {
                    let px = |v: f32| (v * k).round().max(0.0) as usize;
                    let rgba: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
                    let whole = Raster { rgba, width: img.resolution()[0], height: img.resolution()[1] };
                    let (x, y) = (px(canvas.left()), px(canvas.top()));
                    whole.crop(x, y, px(canvas.right() - GRIP).saturating_sub(x), px(canvas.bottom()).saturating_sub(y)).ok_or("the canvas is not on the window")?.to_png()
                };
                // a browser's one thread cannot wait for the picture it is to draw
                #[cfg(target_arch = "wasm32")]
                {
                    let ctx2 = ctx.clone();
                    let mut asked = Some(asked);
                    wasm_bindgen_futures::spawn_local(async move {
                        for _ in 0..100 {
                            crate::web::pause(50).await;
                            let Ok(img) = rx.try_recv() else { continue };
                            if let (Some(Asked::Answer(Some(p))), Ok(b)) = (asked.take(), cut(&img)) {
                                let _ = crate::web::download(&p, &b);
                            }
                            return ctx2.request_repaint();
                        }
                    });
                }
                #[cfg(not(target_arch = "wasm32"))]
                self.write_out(ctx, asked, "Could not save the image", false, move || cut(&*rx.recv().map_err(|_| "the window gave no picture")?));
                ctx.request_repaint();
            }
            Snapshot::Drawing => {}
        }
    }

    pub(crate) fn export_group(&mut self, ui: &mut Ui) {
        let enabled = self.w.session.is_calibrated() || self.w.image.is_some();
        let r = bar_button(ui, &mut self.icons, Icon::Export, "Export", true, enabled, "Export the extracted data (CSV/TSV/JSON) or a PNG snapshot of the figure");
        crate::keys::bar_tip(ui.ctx(), r.rect, &crate::keys::shortcut("S", true), enabled);
        if r.clicked() {
            self.export_menu.copied = None;
        }
        let ctx = ui.ctx().clone();
        let mut picked = None;
        let mut copy = None;
        let menu = egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        // it holds a check box and wrapped text: a menu's own style draws no box and stretches the words
        menu.style(egui::style::StyleModifier::default()).layout(egui::Layout::top_down(egui::Align::Min)).show(|ui| {
            ui.set_width(272.0);
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            let small = |t: String| egui::Label::new(RichText::new(t).size(theme::SMALL).color(theme::TEXT_SECONDARY)).wrap();
            let label = RichText::new("Full precision").size(theme::SMALL).color(theme::TEXT_SECONDARY);
            let mut full = self.full_precision();
            if checkbox(ui, true, &mut full, label).on_hover_text("Off: round each value to the figure's own resolution (~half a pixel). On: export every computed digit.").changed() {
                self.export_menu.full_precision = Some(full);
            }
            if self.decimal_comma() {
                ui.add(small("CSV and TSV: decimal comma, and ; between CSV fields (Settings).".into()));
            }
            ui.separator();
            if self.w.x_axis().is_some() {
                self.w.x_values_group(ui, &mut self.icons);
                ui.separator();
            }
            let content = self.w.export_content();
            ui.add(small(export_omission_note(&content)));
            ui.add_space(4.0);
            let shapes = self.w.session.records_shapes();
            for (target, label, copyable) in FORMATS.into_iter().filter(|f| shapes || f.0 != ExportTarget::GeoJson) {
                ui.horizontal(|ui| {
                    let width = ui.available_width() - if copyable { 31.0 } else { 0.0 };
                    let r = menu_row(ui, label, width);
                    let note = format_limitation_note(target, &content);
                    let r = if note.is_empty() { r } else { r.on_hover_text(note) };
                    if r.clicked() {
                        picked = Some(ExportFormat::Data(target));
                    }
                    if copyable {
                        let done = self.export_menu.copied.is_some_and(|(t, at)| t == target && at.elapsed() < COPIED_FOR);
                        if copy_button(ui, label, done).clicked() {
                            copy = Some(target);
                        }
                    }
                });
            }
            ui.separator();
            ui.add(small("The figure itself, not the numbers".into()));
            if menu_row(ui, "PNG image (.png)", ui.available_width()).clicked() {
                picked = Some(ExportFormat::Picture);
            }
            if picked.is_some() {
                ui.close();
            }
        });
        if let Some(t) = copy {
            self.copy_export(t, &ctx);
        }
        if let Some(f) = picked {
            self.w.ask_for(Wanted::Export(f));
        }
    }

    /// Open and Save Project, a pair in one group.
    pub(crate) fn project_group(&mut self, ui: &mut Ui) {
        let b = bar_button(ui, &mut self.icons, Icon::Open, "Open Project", false, true, "Open a saved project");
        crate::keys::bar_tip(ui.ctx(), b.rect, &crate::keys::shortcut("O", true), true);
        if b.clicked() {
            self.w.ask_for(Wanted::PickProject);
        }
        let save = "Save the whole project - image, calibration and points - as a PlotTracer project file you can reopen later";
        let b = bar_button(ui, &mut self.icons, Icon::Save, "Save Project", false, true, save);
        crate::keys::bar_tip(ui.ctx(), b.rect, &crate::keys::shortcut("S", false), true);
        if b.clicked() {
            self.w.ask_for(Wanted::SaveProject);
        }
        let open = self.w.image.is_some() || self.w.is_dirty();
        let b = bar_button(ui, &mut self.icons, Icon::Cross, "Close", false, open, "Close what is open and start again with an empty window");
        if cfg!(not(target_arch = "wasm32")) {
            crate::keys::bar_tip(ui.ctx(), b.rect, &crate::keys::shortcut("W", false), open);
        }
        if b.clicked() {
            self.w.ask_for(Wanted::CloseDocument);
        }
    }
}

fn menu_row(ui: &mut Ui, label: &str, width: f32) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    if r.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS, theme::BG_CANVAS);
    }
    ui.painter().text(rect.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, label, theme::font(theme::REGULAR), theme::TEXT);
    r
}

/// Two overlapping cards; a tick once copied.
fn copy_button(ui: &mut Ui, label: &str, done: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(29.0, 26.0), Sense::click());
    let what = label.split(" (").next().unwrap_or(label);
    let tip = if done { "Copied to clipboard".to_string() } else { format!("Copy {what} to the clipboard") };
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &tip));
    if r.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS, theme::BG_CANVAS);
    }
    let k = 13.0 / 16.0;
    let at = |x: f32, y: f32| rect.center() + vec2(x - 8.0, y - 8.0) * k;
    if done {
        ui.painter().add(Shape::line(vec![at(3.0, 8.5), at(6.5, 12.0), at(13.0, 4.0)], Stroke::new(1.8 * k, theme::PRIMARY)));
    } else {
        let ink = Stroke::new(1.4 * k, theme::TEXT);
        ui.painter().rect_stroke(Rect::from_min_max(at(5.0, 5.0), at(13.0, 13.0)), 1.0, ink, egui::StrokeKind::Middle);
        ui.painter().add(Shape::line(vec![at(3.0, 11.0), at(3.0, 2.0), at(11.0, 2.0)], ink));
    }
    r.on_hover_text(tip)
}

impl Workspace {
    /// The heatmap's cells and key as an export writes them.
    fn heatmap_export(&self) -> (Vec<HeatmapExportCell>, Option<HeatmapKeyExport>) {
        use plottracer_engine::heatmap_run::CellSource;
        let cell = |r: &plottracer_engine::heatmap_run::HeatmapRow| HeatmapExportCell {
            col: r.col as f64,
            row: r.row as f64,
            x_min: r.x_min,
            x_max: r.x_max,
            y_min: r.y_min,
            y_max: r.y_max,
            x_centre: r.x_centre,
            y_centre: r.y_centre,
            value: r.value,
            range: r.range,
            uniformity: r.uniformity,
            source: Some(match r.source {
                CellSource::Colour => HeatmapValueSource::Colour,
                CellSource::User => HeatmapValueSource::User,
                CellSource::Ocr => HeatmapValueSource::Ocr,
            }),
            x_label: Some(r.x_label.clone()),
            y_label: Some(r.y_label.clone()),
            x_is_category: Some(r.x_is_category),
            y_is_category: Some(r.y_is_category),
        };
        let log = option_bool(self.session.get_options(), "isLogValue");
        let mut edges: Vec<(f64, bool)> = self.key_edges().iter().map(|e| (e.value, e.typed)).collect();
        edges.sort_by(|a, b| a.0.total_cmp(&b.0));
        let key = self.key_span().map(|k| HeatmapKeyExport { from: k.from, to: k.to, log, half_step: Some(k.half_step), edges });
        (self.heatmap.cells.iter().map(cell).collect(), key)
    }
}

impl PlotTracerApp {
    pub(crate) fn full_precision(&self) -> bool {
        self.export_menu.full_precision.unwrap_or(self.settings.now.export_full_precision)
    }

    pub(crate) fn decimal_comma(&self) -> bool {
        self.settings.now.decimal_comma
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plottracer_engine::heatmap_run::{CellSource, HeatmapRow};

    #[test]
    fn a_heatmap_exports_the_cells_it_shows() {
        let mut w = Workspace::default();
        w.heatmap.cells = vec![HeatmapRow {
            range: None,
            col: 1,
            row: 2,
            x_min: 1.0,
            x_max: 2.0,
            y_min: 3.0,
            y_max: 5.0,
            x_centre: 1.5,
            y_centre: 4.0,
            value: Some(7.0),
            rgb: None,
            key_rgb: None,
            source: CellSource::User,
            key_position: None,
            uniformity: 0.9,
            warning: String::new(),
            x_label: "a".into(),
            y_label: String::new(),
            x_is_category: true,
            y_is_category: false,
        }];
        let (cells, key) = w.heatmap_export();
        assert!(key.is_none(), "no key was calibrated");
        let c = &cells[0];
        assert_eq!((c.col, c.row, c.x_min, c.x_max, c.y_min, c.y_max, c.x_centre, c.y_centre), (1.0, 2.0, 1.0, 2.0, 3.0, 5.0, 1.5, 4.0));
        assert_eq!((c.value, c.uniformity, c.source), (Some(7.0), 0.9, Some(HeatmapValueSource::User)));
        assert_eq!((c.x_label.as_deref(), c.x_is_category, c.y_is_category), (Some("a"), Some(true), Some(false)));
    }

    #[test]
    fn a_measurement_exports_its_number_and_unit() {
        let mut w = Workspace::default();
        let points = |v: &str| serde_json::from_str::<serde_json::Value>(v).unwrap();
        let json = |v: &str| plottracer_core::model::plot_data_format::Json::from_value(&points(v));
        let kept = [
            json(r#"{"id":"m1","tool":"distance","points":[{"x":0,"y":0},{"x":30,"y":40}],"label":"","labelAt":{"x":0,"y":0}}"#),
            json(r#"{"id":"m2","tool":"colour","points":[{"x":0,"y":0}],"label":"","labelAt":{"x":0,"y":0},"rgb":[255,0,16]}"#),
        ];
        let scale = plottracer_engine::project_file::MeasureScale { unit_per_px: 0.5, unit: "mm".into() };
        w.measures = crate::measures::Measures::from_project(&kept, Some(&scale));
        let rows = w.measurement_rows();
        assert_eq!((rows[0].value, rows[0].unit.as_str(), rows[0].colour.as_deref()), (Some(25.0), "mm", None));
        assert_eq!((rows[1].value, rows[1].colour.as_deref()), (None, Some("#ff0010")));
    }
}
