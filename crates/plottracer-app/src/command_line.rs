//! `plottracer export` and `plottracer read`: the window's own work without a window
//! (`docs/v3.2-command-line-cases.md`). What is written comes from the same code as the Export menu and Save Project.

use plottracer_core::reading_record;
use crate::app::PlotTracerApp;
use crate::dialogs::write_whole;
use crate::documents::{read_file, stem, Door};
use crate::export_menu::file_kind;
use crate::extraction::RunKind;
use plottracer_core::model::export_precision::PrecisionMode;
use plottracer_engine::common_x::{apart_note, several_y, XValues};
use plottracer_engine::export_capability::ExportTarget;
use plottracer_engine::image_edit::CropRect;
use plottracer_models::Models;
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const HELP: &str = "PlotTracer reads the data out of the figures of papers.

  plottracer [FILE]                    open the window, with a picture, a PDF or a project in it
  plottracer export FILE... --to FORMAT
                                       write the data of projects, PlotTracer's or another program's
  plottracer read PICTURE... [--to FORMAT]
                                       read axes and series automatically and save each as a project to check,
                                       and its data too with --to

  --to FORMAT       csv, tsv, json, ods, xlsx, latex, matlab, python, r, or project (a PlotTracer project)
  --out PATH        a folder, or the file to write when there is one; - writes text to the standard output.
                    Otherwise each file is written beside the one it comes from. With read, a file or - gets
                    what --to names and no project is saved
  --overwrite       replace files that are there already
  --record          for read: also save how the figure was read, step by step, as NAME.reading.json, to see where a
                    reading went wrong
  --type TYPE       for read: the graph type, instead of the one recognized. One of
                    TYPES
  --errors NAME     for read: what the caption calls the error bars or the band, such as SD. Without it their
                    columns are called Error
  --x-values every  one table with every series' Y at the X values of all of them
  --x-values STEP   one table at even steps of X; on a log axis so many a decade, on a date axis every so many days
  --full-precision  every digit, not those the figure's pixels support
  --decimal-comma   1,5 for 1.5, in csv and tsv

What was written is listed on the standard output, everything else on the standard error. The exit code is 0 when all
went well, 1 when a file could not be done, 2 when the command itself was wrong.
";

/// Whether these arguments (without the program's own name) are for here and not a file for the window.
pub fn is_command(args: &[String]) -> bool {
    matches!(args.first().map(String::as_str), Some("export" | "read" | "help" | "--help" | "-h" | "--version" | "-V"))
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum To {
    Data(ExportTarget),
    Project,
}

impl To {
    fn from_text(t: &str) -> Option<To> {
        let t = t.to_ascii_lowercase();
        Some(match t.as_str() {
            "project" | "zip" => To::Project,
            "tex" => To::from_text("latex")?,
            "m" => To::from_text("matlab")?,
            "py" => To::from_text("python")?,
            id => To::Data(ExportTarget::from_id(id)?),
        })
    }

    fn extension(self) -> &'static str {
        match self {
            To::Data(t) => file_kind(t).1,
            To::Project => "zip",
        }
    }

    fn is_text(self) -> bool {
        matches!(self, To::Data(ExportTarget::Json | ExportTarget::GeoJson | ExportTarget::Table(_)))
    }
}

#[derive(Debug, Default)]
struct Wish {
    read: bool,
    files: Vec<PathBuf>,
    to: Option<To>,
    out: Option<String>,
    overwrite: bool,
    record: bool,
    kind: Option<String>,
    errors: Option<String>,
    x_values: XValues,
    full_precision: bool,
    decimal_comma: bool,
}

impl Wish {
    /// `--out` where it is one place for one text or file: the standard output, or a name with an ending.
    fn one_place(&self) -> Option<&str> {
        let folder = |o: &str| o.ends_with(['/', std::path::MAIN_SEPARATOR]) || Path::new(o).is_dir();
        self.out.as_deref().filter(|o| *o == "-" || (!folder(o) && Path::new(o).extension().is_some()))
    }
}

fn types() -> Vec<String> {
    plottracer_engine::axes_type_configs::all_axes_type_configs().into_iter().map(|c| if c.id == "map" { "area".to_string() } else { c.id.to_string() }).collect()
}

fn understood(args: &[String]) -> Result<Wish, String> {
    let mut w = Wish { read: args[0] == "read", ..Default::default() };
    let mut rest = args[1..].iter();
    let mut options = true;
    while let Some(a) = rest.next() {
        if !options || !a.starts_with('-') || a == "-" {
            w.files.push(a.into());
            continue;
        }
        let (name, mut given) = match a.split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (a.as_str(), None),
        };
        let mut value = |what: &str| given.take().or_else(|| rest.next().cloned()).ok_or(format!("{name} needs {what} after it."));
        match name {
            "--" => options = false,
            "--to" => {
                let v = value("a format")?;
                w.to = Some(To::from_text(&v).ok_or(format!("There is no format \"{v}\". The formats are csv, tsv, json, ods, xlsx, latex, matlab, python, r and project."))?);
            }
            "--out" => w.out = Some(value("a file or a folder")?),
            "--errors" => w.errors = Some(value("a name, such as SD")?.trim().to_string()).filter(|n| !n.is_empty()),
            "--type" => {
                let v = value("a graph type")?;
                // as the window calls it; projects keep the name the type had before it held areas
                let v = if v == "area" { "map".to_string() } else { v };
                if v != "map" && !types().contains(&v) {
                    return Err(format!("There is no graph type \"{v}\". The types are {}.", types().join(", ")));
                }
                w.kind = Some(v);
            }
            "--x-values" => {
                let v = value("\"every\" or a step")?;
                w.x_values = match (v.as_str(), v.replace(',', ".").parse::<f64>()) {
                    ("every", _) => XValues::EverySeries,
                    (_, Ok(step)) if step > 0.0 && step.is_finite() => XValues::Step(step),
                    _ => return Err(format!("--x-values takes \"every\" or a step above 0, not \"{v}\".")),
                };
            }
            "--overwrite" => w.overwrite = true,
            "--record" => w.record = true,
            "--full-precision" => w.full_precision = true,
            "--decimal-comma" => w.decimal_comma = true,
            _ => return Err(format!("There is no option {name}.")),
        }
        if given.is_some() {
            return Err(format!("{name} takes no value."));
        }
    }
    if w.files.is_empty() {
        return Err(format!("Name the {} to {}.", if w.read { "pictures" } else { "projects" }, args[0]));
    }
    if w.kind.is_some() && !w.read {
        return Err("--type is for read: a project knows its graph type.".into());
    }
    if w.record && !w.read {
        return Err("--record is for read: it says how a figure was read.".into());
    }
    if let Some(out) = w.out.as_deref().filter(|o| *o != "-") {
        // the name says the format, where it names a file
        let named = Path::new(out).extension().and_then(|e| e.to_str()).and_then(To::from_text);
        w.to = w.to.or(named.filter(|_| !Path::new(out).is_dir()));
    }
    if !w.read && w.to.is_none() {
        return Err("Say what to write: --to csv, tsv, json, ods, xlsx, latex, matlab, python, r or project.".into());
    }
    if w.out.as_deref() == Some("-") {
        match w.to {
            Some(t) if t.is_text() => {}
            Some(_) => return Err("Only text goes to the standard output: csv, tsv, json, latex, matlab, python or r.".into()),
            None => return Err("--out - needs --to with a format of text, such as csv.".into()),
        }
    }
    if w.x_values != XValues::Recorded && !matches!(w.to, Some(To::Data(_))) {
        return Err("--x-values is about the rows of a table: name its format with --to.".into());
    }
    Ok(w)
}

/// `*.zip` as every such file, where the shell has not done it already: Windows' does not.
fn every_file_of(asked: &Path) -> Vec<PathBuf> {
    let as_it_is = vec![asked.to_path_buf()];
    let Some((before, after)) = asked.file_name().and_then(|n| n.to_str()).and_then(|n| n.split_once('*')) else { return as_it_is };
    if asked.exists() || after.contains('*') {
        return as_it_is;
    }
    let folder = asked.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let fits = |p: &PathBuf| p.is_file() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.len() >= before.len() + after.len() && n.starts_with(before) && n.ends_with(after));
    let mut all: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(fits).collect();
    all.sort();
    if all.is_empty() { as_it_is } else { all }
}

/// A file to be: its name without a folder, what it is, and what is in it.
struct Made {
    name: String,
    to: To,
    bytes: Vec<u8>,
}

/// A path as this system tells it from others: Windows and the Mac take "Run a" and "Run A" for one name.
fn as_the_disk_has_it(p: &Path) -> PathBuf {
    if cfg!(any(windows, target_os = "macos")) { p.to_string_lossy().to_lowercase().into() } else { p.to_path_buf() }
}

/// One run of the command: where its words go, and what it has written.
struct Run<'a> {
    wish: Wish,
    out: &'a mut dyn Write,
    err: &'a mut dyn Write,
    written: HashSet<PathBuf>,
    /// The figures read with something to check.
    to_check: Vec<PathBuf>,
}

/// Do as the arguments say. `models` is asked for only when a picture is to be read. Gives the exit code.
pub fn run(args: &[String], models: impl FnOnce() -> Models, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => {
            let _ = writeln!(out, "PlotTracer {}", crate::help::VERSION);
            return 0;
        }
        Some("export" | "read") if !args.iter().any(|a| a == "--help" || a == "-h") => {}
        _ => {
            let _ = write!(out, "{}", HELP.replace("TYPES", &types().join(", ")));
            return 0;
        }
    }
    let wish = match understood(args) {
        Ok(w) => w,
        Err(why) => {
            let _ = writeln!(err, "{why}\nplottracer --help lists what there is.");
            return 2;
        }
    };
    let files: Vec<PathBuf> = wish.files.iter().flat_map(|f| every_file_of(f)).collect();
    if let Some(o) = wish.one_place().filter(|o| *o != "-" && files.len() > 1) {
        let _ = writeln!(err, "{o} is one file, and there are {} to do. Name a folder.", files.len());
        return 2;
    }
    let models = wish.read.then(models);
    let wish = Wish { files: files.clone(), ..wish };
    let mut run = Run { wish, out, err, written: HashSet::new(), to_check: Vec::new() };
    let mut failed = 0;
    for f in &files {
        let done = match &models {
            Some(m) => run.read(f, m),
            None => run.export(f),
        };
        if let Err(why) = done {
            failed += 1;
            run.say(f, &why);
        }
    }
    if files.len() > 1 {
        let _ = writeln!(run.err, "{} of {} done.", files.len() - failed, files.len());
        // of 145 published figures, 78% of those with nothing to check were read right, and 32% of the others
        if models.is_some() {
            let sure = files.len() - failed - run.to_check.len();
            let look = match run.to_check.len() { 0 => ".".into(), 1 => ". Look first at this one:".into(), n => format!(". Look first at these {n}:") };
            let _ = writeln!(run.err, "Read with nothing to check: {sure}{look}");
            for f in &run.to_check {
                let _ = writeln!(run.err, "  {}", f.display());
            }
        }
    }
    i32::from(failed > 0)
}

const RIGHT_UNREAD: &str = "check: there is a second Y axis at the right, and its series were read on the numbers of the left one. Open the project, add a graph for that axis and read them on it.";

/// What came of the axis at the right.
enum Right {
    /// Its series, and the places to check about them.
    Read(Vec<String>, Vec<String>),
    /// It has the numbers of the left one: the same axis, drawn twice.
    SameNumbers,
    /// The figure says by color whose it is, but the axis or its series could not be read.
    NotRead,
    /// No color says whose it is.
    NotTold,
}

fn place_texts(app: &PlotTracerApp) -> Vec<String> {
    app.w.extraction.places.iter().map(|p| format!("check: {}", app.w.place_text(p))).collect()
}

impl Run<'_> {
    fn say(&mut self, file: &Path, what: &str) {
        let _ = writeln!(self.err, "{}: {what}", file.display());
    }

    fn export(&mut self, file: &Path) -> Result<(), String> {
        let mut app = PlotTracerApp::default();
        if let Err(why) = app.open_project_whole(file) {
            // the numbers are there also where the picture they were read from cannot be drawn
            if !app.w.session.is_calibrated() {
                return Err(why);
            }
            self.say(file, &why);
        }
        if let Some(n) = app.w.notice.take() {
            self.say(file, &n);
        }
        let to = self.wish.to.ok_or("Nothing to write.")?;
        let made = self.make(&mut app, file, to)?;
        self.put(file, made)
    }

    fn read(&mut self, file: &Path, models: &Models) -> Result<(), String> {
        if !self.wish.record {
            return self.read_in(file, models);
        }
        reading_record::start();
        let read = self.read_in(file, models);
        let steps = reading_record::take();
        // a figure that could not be read is the one whose record is wanted most
        let said = serde_json::json!({ "figure": file.file_name().map(|n| n.to_string_lossy()), "refused": read.as_ref().err(), "steps": steps });
        let recorded = self.put_record(file, said.to_string().as_bytes());
        read.and(recorded)
    }

    /// The record goes beside what is written of the figure.
    fn put_record(&mut self, file: &Path, bytes: &[u8]) -> Result<(), String> {
        let folder = match self.wish.out.as_deref().filter(|o| *o != "-") {
            Some(_) if self.wish.one_place().is_some() => Path::new(self.wish.out.as_deref().unwrap_or("")).parent().unwrap_or(Path::new("")).to_path_buf(),
            Some(o) => PathBuf::from(o),
            None => file.parent().unwrap_or(Path::new("")).to_path_buf(),
        };
        let path = folder.join(format!("{}.reading.json", file.file_stem().unwrap_or_default().to_string_lossy()));
        if path.exists() && !self.wish.overwrite {
            return Err(format!("{} is there already. --overwrite replaces it.", path.display()));
        }
        std::fs::create_dir_all(&folder).and_then(|()| write_whole(&path, bytes)).map_err(|e| format!("{} could not be written: {e}", path.display()))?;
        let _ = writeln!(self.err, "{}", path.display());
        Ok(())
    }

    fn read_in(&mut self, file: &Path, models: &Models) -> Result<(), String> {
        let mut app = PlotTracerApp::default();
        app.use_models(models.clone());
        app.open_picture(file)?;
        let name = plottracer_engine::axes_type_configs::config_by_id;
        // as in the window: the type is recognized, unless it was picked
        match self.wish.kind.clone() {
            Some(t) => app.w.change_type(&t),
            None => app.wait_for_the_readers(),
        }
        let kind = name(&app.w.config_id).map_or_else(|| app.w.config_id.clone(), |c| c.label.to_string());
        if self.wish.kind.is_none() && app.w.suggestion.shown.is_none() {
            self.say(file, &format!("its graph type was not recognized, so it is read as {kind}. --type names another."));
        }
        // no window is open to look at a part of it: the whole picture
        let (width, height) = app.w.image.as_ref().map_or((0.0, 0.0), |i| (i.width as f64, i.height as f64));
        app.w.capture_rect(&CropRect { x: 0.0, y: 0.0, width, height })?;
        // the capture asks for the type again
        if self.wish.kind.is_some() {
            app.w.suggestion.forget();
        }
        app.wait_for_the_readers();
        let axes = |app: &mut PlotTracerApp| {
            app.detect_axes(&egui::Context::default());
            app.wait_for_the_readers();
            let refused = app.w.calib.refusal.take();
            app.w.run_calibration();
            refused
        };
        let mut refused = axes(&mut app);
        let mut kind = kind;
        // five types look like another to the classifiers, and are told by their marks
        if let Some(t) = app.w.type_by_marks().filter(|_| self.wish.kind.is_none()) {
            app.w.change_type(t);
            kind = name(t).map_or(kind, |c| c.label.to_string());
            if !app.w.session.is_calibrated() {
                refused = axes(&mut app);
            }
        }
        if !app.w.session.is_calibrated() {
            let why = refused.or_else(|| app.w.session.get_calibration_error().map(|e| e.to_string())).unwrap_or_else(|| "its axes cannot be read automatically.".into());
            return Err(format!("not read, as {kind}. {why}"));
        }
        // the window says there what to press; here it is one of the places to check
        let second_axis = app.w.second_axis;
        for said in refused.into_iter().chain(app.w.notice.take().filter(|_| !second_axis)) {
            self.say(file, &said);
        }
        app.w.commit();
        // the window offers the names it read along the axis; nobody is here to take them
        app.wait_for_the_readers();
        if let Some(names) = app.w.calib.name_offer.clone() {
            app.w.use_names(&names);
        }
        let axis_doubted = app.w.axis_doubted;
        let picked = self.wish.kind.is_some() || app.w.suggestion.shown.is_some();
        let mut said = self.series_of(&mut app);
        let mut places = place_texts(&app);
        if second_axis {
            match self.at_the_right(&mut app) {
                Right::Read(more, their_places) => {
                    said.extend(more);
                    places.extend(their_places);
                }
                Right::SameNumbers => (said, places) = self.all_on_the_left(&mut app),
                Right::NotRead => {
                    (said, places) = self.all_on_the_left(&mut app);
                    said.push(RIGHT_UNREAD.into());
                }
                Right::NotTold => said.push(RIGHT_UNREAD.into()),
            }
        }
        // each pie of a figure in a graph of its own
        let pies = if app.w.is_pie() { app.w.image.clone().and_then(|i| app.w.pies_on(&i).ok()).map_or(1, |p| p.len()) } else { 1 };
        if pies > 1 {
            said.retain(|s| !s.starts_with("This is pie "));
            said.insert(0, format!("Pie 1 of {pies}, each in a graph of its own:"));
        }
        for i in 1..pies {
            let new = crate::graphs::NewGraph { kind: "pie".into(), shared: plottracer_engine::graphs::SharedAxes::None };
            app.w.add_graph(&new)?;
            let refused = axes(&mut app);
            said.push(format!("Pie {} of {pies}:", i + 1));
            said.extend(refused);
            if app.w.session.is_calibrated() {
                app.w.commit();
                said.extend(self.series_of(&mut app).into_iter().filter(|s| !s.starts_with("This is pie ")));
                places.extend(place_texts(&app));
                app.w.commit();
            }
        }
        app.w.switch_to_graph(0);
        said.extend(places);
        let doubt = |s: &String| s.starts_with("check: ") || s.contains(", see Places to check") || s.contains("they disagree at");
        if said.iter().any(doubt) || !picked || axis_doubted {
            self.to_check.push(file.to_path_buf());
        }
        reading_record::note("recorded", || {
            let of = |s: &plottracer_core::model::dataset::Dataset| serde_json::json!({ "name": s.name, "points": s.all_points().iter().map(|p| [p.x, p.y]).collect::<Vec<_>>() });
            serde_json::json!(app.w.session.all_series().iter().map(of).collect::<Vec<_>>())
        });
        reading_record::note("read", || serde_json::json!({ "as": kind, "said": said }));
        self.say(file, &format!("read as {kind}"));
        for s in said {
            let _ = writeln!(self.err, "  {s}");
        }
        let mut made = Vec::new();
        let data = self.wish.to.filter(|t| *t != To::Project);
        if data.is_none() || self.wish.one_place().is_none() {
            made.extend(self.make(&mut app, file, To::Project)?);
        }
        if let Some(to) = data {
            made.extend(self.make(&mut app, file, to)?);
        }
        self.put(file, made)
    }

    /// The series the axis at the right has the color of, read on it in a graph of their own.
    fn at_the_right(&self, app: &mut PlotTracerApp) -> Right {
        let told = |w: &crate::workspace::Workspace| w.extraction.said.auto.iter().flatten().any(|s| s.contains("read on the axis at the right"));
        if !told(&app.w) {
            return Right::NotTold;
        }
        // over bars, what is on the other axis is a line
        let kind = if app.w.config_id == "bar" { "categorical".to_string() } else { app.w.config_id.clone() };
        let new = crate::graphs::NewGraph { kind, shared: plottracer_engine::graphs::SharedAxes::Along };
        if app.w.add_graph(&new).is_err() {
            return Right::NotRead;
        }
        app.detect_axes(&egui::Context::default());
        app.wait_for_the_readers();
        let refused = app.w.calib.refusal.take();
        app.w.notice = None;
        app.w.run_calibration();
        let last = app.w.graphs.list.len() - 1;
        let mut said = Vec::new();
        if refused.is_none() && app.w.session.is_calibrated() {
            app.w.commit();
            said = self.series_of(app);
        }
        if app.w.graph_points(last) == 0 {
            app.w.delete_graph(last);
            // the axis at the right with the numbers of the left one is the same axis drawn twice
            return if refused.is_some_and(|r| r.starts_with("The axes found are those of")) { Right::SameNumbers } else { Right::NotRead };
        }
        let places = place_texts(app);
        app.w.commit();
        app.w.switch_to_graph(0);
        // what the first said of these series is done
        said.retain(|s| !s.contains("read on the axis at the left"));
        said.insert(0, "On the axis at the right, in a graph of their own:".into());
        Right::Read(said, places)
    }

    /// Every series on the axis at the left, whatever its color says.
    fn all_on_the_left(&self, app: &mut PlotTracerApp) -> (Vec<String>, Vec<String>) {
        app.w.second_axis = false;
        let said = self.series_of(app);
        (said, place_texts(app))
    }

    /// The series of the graph in hand, by its legend, and what was said of them.
    fn series_of(&self, app: &mut PlotTracerApp) -> Vec<String> {
        if !app.w.is_heatmap() {
            // a figure without a legend is an ordinary one: that none was found is no news here
            app.w.run_now(RunKind::DetectLegend);
            app.w.extraction.said.refusal = None;
        }
        app.w.run_now(RunKind::AutoExtract);
        let errors = self.error_bars_seen(app);
        let found = &app.w.extraction;
        // its last words are about the window: where the places are listed, and Undo
        let mut said: Vec<String> = found.said.auto.iter().flatten().filter(|s| !s.contains("Undo ")).cloned().collect();
        // where they disagree is in the places below
        said.extend(found.said.check.iter().map(|t| t.replace(", listed under Places to check", "")));
        said.extend(errors);
        said.extend(found.said.refusal.clone().or_else(|| app.w.calib.refusal.clone()));
        said
    }

    /// The error bars and bands the figure has are recorded too; the window asks for their name first. What was
    /// said of them.
    fn error_bars_seen(&self, app: &mut PlotTracerApp) -> Vec<String> {
        app.w.error_bars.base_name = self.wish.errors.clone().unwrap_or_else(|| "Error".into());
        if !app.w.record_error_bars_seen() {
            return Vec::new();
        }
        let mut said: Vec<String> = app.w.error_bars.found.iter().flatten().map(|(t, _)| t.replace(", listed in Places to check", "")).collect();
        said.extend(app.w.error_bars.notice.take());
        if self.wish.errors.is_none() && !said.is_empty() {
            said.push("The picture does not say what the error bars are, so their columns are called Error. --errors SD, or what the caption calls them, names them.".into());
        }
        said
    }

    fn make(&mut self, app: &mut PlotTracerApp, file: &Path, to: To) -> Result<Vec<Made>, String> {
        let base = stem(&file.file_name().unwrap_or_default().to_string_lossy()).to_string();
        let To::Data(target) = to else {
            return Ok(vec![Made { name: base, to, bytes: app.w.project_to_save()?.bytes()? }]);
        };
        let figures: Vec<String> = app.w.documents.figures.list.iter().map(|f| f.name.clone()).collect();
        let mut made: Vec<Made> = Vec::new();
        for i in 0..figures.len().max(1) {
            let figure = figures.get(i);
            let of = |why: String| figure.map_or(why.clone(), |f| format!("{f}: {why}"));
            app.w.switch_to_figure(i);
            if let Some(why) = app.w.error.take() {
                self.say(file, &of(why));
            }
            app.w.export_x = self.wish.x_values;
            app.w.export_all = true;
            if self.wish.x_values != XValues::Recorded {
                if app.w.x_axis().is_none() {
                    return Err(of("--x-values needs an XY graph with points on it.".into()));
                }
                let common = app.w.common_x(PrecisionMode::Auto).and_then(Result::ok);
                if let Some(c) = &common {
                    let left = (!c.left_out.is_empty()).then(|| format!("{}. Not in the table.", several_y(&c.left_out)));
                    for note in apart_note(&c.apart).into_iter().chain(left) {
                        self.say(file, &of(note));
                    }
                }
            }
            let text = app.w.render_export(target, self.wish.full_precision, self.wish.decimal_comma).map_err(of)?;
            let name = match figure {
                Some(f) => {
                    let name = format!("{base} - {}", f.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_"));
                    let taken = |n: &str| made.iter().any(|m| m.name.to_lowercase() == n.to_lowercase());
                    let numbered = (2..).map(|i| format!("{name} ({i})"));
                    std::iter::once(name.clone()).chain(numbered).find(|n| !taken(n)).unwrap_or(name)
                }
                None => base.clone(),
            };
            made.push(Made { name, to, bytes: text.bytes()? });
        }
        Ok(made)
    }

    /// Where each goes, all looked at before the first is written.
    fn put(&mut self, from: &Path, made: Vec<Made>) -> Result<(), String> {
        if self.wish.out.as_deref() == Some("-") {
            return made.iter().try_for_each(|m| self.out.write_all(&m.bytes)).and_then(|()| self.out.flush()).map_err(|e| e.to_string());
        }
        let own = from.parent().unwrap_or(Path::new("")).to_path_buf();
        let one = made.len() == 1 && self.wish.files.len() == 1;
        let folder = match &self.wish.out {
            None => own,
            Some(o) => {
                let o = PathBuf::from(o);
                let names_a_file = self.wish.one_place().is_some();
                if names_a_file && !one {
                    return Err(format!("{} is one file, and there is more than one to write. Name a folder.", o.display()));
                }
                if names_a_file {
                    return self.write(vec![(o, made)]);
                }
                std::fs::create_dir_all(&o).map_err(|e| format!("The folder {} could not be made: {e}", o.display()))?;
                o
            }
        };
        let placed = made.into_iter().map(|m| (folder.join(format!("{}.{}", m.name, m.to.extension())), vec![m])).collect();
        self.write(placed)
    }

    fn write(&mut self, placed: Vec<(PathBuf, Vec<Made>)>) -> Result<(), String> {
        let mut taken = self.written.clone();
        let whole = |p: &Path| p.canonicalize().ok();
        for (path, _) in &placed {
            // also with --overwrite: a project is not worth less than its own table
            if whole(path).is_some_and(|p| self.wish.files.iter().any(|f| whole(f).as_ref() == Some(&p))) {
                return Err(format!("{} is the file it is read from. Name another place with --out.", path.display()));
            }
            if !taken.insert(as_the_disk_has_it(path)) {
                return Err(format!("{} was written from another file just now. Nothing more was written.", path.display()));
            }
            if path.exists() && !self.wish.overwrite {
                return Err(format!("{} is there already. --overwrite replaces it.", path.display()));
            }
        }
        for (path, made) in placed {
            for m in made {
                write_whole(&path, &m.bytes).map_err(|e| format!("{} could not be written: {e}", path.display()))?;
            }
            let _ = writeln!(self.out, "{}", path.display());
            self.written.insert(as_the_disk_has_it(&path));
        }
        Ok(())
    }
}

impl PlotTracerApp {
    fn open_project_whole(&mut self, file: &Path) -> Result<(), String> {
        match read_file(file, Door::Any).every_figure() {
            crate::documents::Arrived::Image { .. } | crate::documents::Arrived::Page(_) => Err("this is a picture, not a project. plottracer read reads pictures.".into()),
            a => self.take_opened(a),
        }
    }

    fn open_picture(&mut self, file: &Path) -> Result<(), String> {
        match read_file(file, Door::Any) {
            a @ (crate::documents::Arrived::Image { .. } | crate::documents::Arrived::Refused(_)) => self.take_opened(a),
            crate::documents::Arrived::Page(_) => Err("this holds pages, and which part of one is the figure is chosen in the window.".into()),
            _ => Err("this is a project, not a picture. plottracer export writes its data.".into()),
        }
    }

    /// Until the graph type, the axes and the names asked for have been answered.
    fn wait_for_the_readers(&mut self) {
        let ctx = egui::Context::default();
        loop {
            self.follow_suggestion(&ctx);
            self.follow_reader(&ctx);
            if !self.suggesting.busy() && !self.auto_axes.reading() {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}
