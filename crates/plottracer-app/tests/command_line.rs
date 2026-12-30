//! `plottracer export` and `plottracer read`: each test is a case of docs/v3.2-command-line-cases.md.

use plottracer_app::app::PlotTracerApp;
use plottracer_app::command_line;
use plottracer_app::export_menu::Rendered;
use plottracer_app::figures::PageOrigin;
use plottracer_app::raster::Raster;
use plottracer_engine::base64::{base64_to_bytes, bytes_to_base64};
use plottracer_engine::export_capability::ExportTarget;
use plottracer_engine::table_formats::TableFormat;
use plottracer_models::reader::ModelDirs;
use plottracer_models::Models;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const CSV: ExportTarget = ExportTarget::Table(TableFormat::Csv);

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn folder(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join("command-line").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn models() -> Models {
    static M: OnceLock<Models> = OnceLock::new();
    M.get_or_init(|| Models::new(ModelDirs::find(), None)).clone()
}

struct Said {
    code: i32,
    out: String,
    err: String,
}

fn run(args: &[&str]) -> Said {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    assert!(command_line::is_command(&args));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = command_line::run(&args, models, &mut out, &mut err);
    Said { code, out: String::from_utf8(out).unwrap(), err: String::from_utf8(err).unwrap() }
}

fn at(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// XY axes 0 to 10 over the bundled stress-strain picture, and one series of points on them.
fn project(d: &Path, name: &str, points: &[(f64, f64)]) -> PathBuf {
    let png = std::fs::read(repo().join("samples/xy-stress-strain.png")).unwrap();
    let corner = |px: f64, py: f64, dx: &str, dy: &str| json!({ "px": px, "py": py, "dx": dx, "dy": dy, "dz": null });
    let points: Vec<Value> = points.iter().map(|(x, y)| json!({ "x": 100.0 + 50.0 * x, "y": 600.0 - 50.0 * y, "value": null })).collect();
    let p = json!({
        "plotTracerProject": 1,
        "image": { "dataURL": format!("data:image/png;base64,{}", bytes_to_base64(&png)), "fileName": "cure.png" },
        "plotData": {
            "version": [4, 2],
            "axesColl": [{ "name": "XY", "type": "XYAxes", "isLogX": false, "isLogY": false, "calibrationPoints": [
                corner(100.0, 600.0, "0", "0"), corner(600.0, 600.0, "10", "0"), corner(100.0, 600.0, "0", "0"), corner(100.0, 100.0, "0", "10")] }],
            "datasetColl": [{ "name": "Cure", "axesName": "XY", "metadataKeys": [], "colorRGB": [200, 0, 0, 255], "data": points, "autoDetectionData": null }],
            "measurementColl": []
        }
    });
    let f = d.join(name);
    std::fs::write(&f, p.to_string()).unwrap();
    f
}

fn opened(f: &Path) -> PlotTracerApp {
    let mut app = PlotTracerApp::default();
    app.open_path(f);
    assert_eq!(app.w.error, None);
    app
}

fn text(app: &mut PlotTracerApp, t: ExportTarget) -> String {
    app.w.export_all = true;
    match app.w.render_export(t, false, false).unwrap() {
        Rendered::Text(t) => t,
        _ => panic!("no text"),
    }
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

#[test]
fn case_1_the_data_of_a_project_is_what_the_window_writes() {
    let d = folder("one");
    let p = project(&d, "cure.json", &[(1.0, 2.0), (3.0, 4.0)]);
    let r = run(&["export", at(&p), "--to", "csv"]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert_eq!(r.out.trim(), at(&d.join("cure.csv")));
    let written = read(&d.join("cure.csv"));
    assert_eq!(written, text(&mut opened(&p), CSV));
    assert!(written.lines().count() >= 3, "{written}");
}

#[test]
fn case_2_every_figure_of_a_project_gets_a_file() {
    let d = folder("figures");
    let mut app = opened(&project(&d, "cure.json", &[(1.0, 2.0)]));
    let page = Raster::open(&repo().join("samples/bar-tensile-strength.png")).unwrap();
    app.w.another_figure(page, PageOrigin { name: None, page: 1, page_transform: None });
    app.w.change_type("xy");
    app.w.canvas_size = (1200.0, 900.0);
    app.w.fit();
    app.w.capture_figure();
    app.w.set_mode(plottracer_engine::tool_mode::ToolMode::Calibrate);
    for (x, y, v) in [(100.0, 600.0, "0"), (600.0, 600.0, "5"), (100.0, 600.0, "0"), (100.0, 100.0, "50")] {
        if app.w.session.get_pending_pixel().is_none() {
            app.w.canvas_click(x, y);
        }
        app.w.value_inputs[0] = v.into();
        app.w.confirm_value();
    }
    app.w.run_calibration();
    assert!(app.w.session.is_calibrated(), "{:?} {:?} {:?}", app.w.session.get_current_step().map(|s| s.key), app.w.error, app.w.mode);
    let two = d.join("two.zip");
    std::fs::write(&two, app.w.project_to_save().unwrap().bytes().unwrap()).unwrap();
    let r = run(&["export", at(&two), "--to", "json"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(read(&d.join("two - Figure 1.json")).contains("Cure"));
    assert!(!read(&d.join("two - Figure 2.json")).contains("Cure"));
}

#[test]
fn case_3_another_program_s_project_becomes_ours_whole() {
    let d = folder("foreign");
    let golden: Value = serde_json::from_str(&read(&repo().join("golden/data/engine_import_registry.json"))).unwrap();
    let mut whole = 0;
    for (i, c) in golden["cases"].as_array().unwrap().iter().filter(|c| c["fn"] == "identify").enumerate() {
        let Ok(bytes) = base64_to_bytes(c["input"][0].as_str().unwrap()) else { continue };
        let f = d.join(format!("{i}.dat"));
        std::fs::write(&f, bytes).unwrap();
        let mut window = PlotTracerApp::default();
        window.open_path(&f);
        let Some(listed) = window.w.documents.picker.clone() else { continue };
        let can = listed.figures().iter().filter(|f| f.config_id.is_some()).count();
        let r = run(&["export", at(&f), "--to", "project"]);
        let made = d.join(format!("{i}.zip"));
        if can < 2 || !made.exists() {
            assert!(can == 0 || r.code == 0 || !r.err.is_empty(), "{i}: {}", r.err);
            continue;
        }
        // some of these projects hold bytes that are no picture
        let mut ours = PlotTracerApp::default();
        ours.open_path(&made);
        assert!(ours.w.session.is_calibrated(), "{:?}", ours.w.error);
        let have: usize = ours.w.documents.figures.count().max(1) + ours.w.graphs.list.len().max(1) - 1;
        assert!(have == can || !r.err.is_empty(), "{i}: {have} of {can}");
        whole += usize::from(have == can);
    }
    assert!(whole > 0);
}

#[test]
fn case_4_the_out_path_is_a_folder_or_names_the_one_file() {
    let d = folder("out");
    let p = project(&d, "cure.json", &[(1.0, 2.0)]);
    let r = run(&["export", at(&p), "--out", at(&d.join("table.xlsx"))]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(std::fs::read(d.join("table.xlsx")).unwrap().starts_with(b"PK"));
    let r = run(&["export", at(&p), "--to=tsv", "--out", at(&d.join("new/deep"))]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(read(&d.join("new/deep/cure.tsv")).contains('\t'));
    let q = project(&d, "second.json", &[(1.0, 2.0)]);
    let r = run(&["export", at(&p), at(&q), "--out", at(&d.join("both.csv"))]);
    assert_eq!(r.code, 2);
    assert!(r.err.contains("Name a folder") && !d.join("both.csv").exists(), "{}", r.err);
}

#[test]
fn case_5_a_dash_puts_the_text_on_standard_output_alone() {
    let d = folder("stdout");
    let p = project(&d, "cure.json", &[(1.0, 2.0)]);
    let r = run(&["export", at(&p), "--to", "csv", "--out", "-"]);
    assert_eq!((r.code, r.out), (0, text(&mut opened(&p), CSV)));
    assert_eq!(run(&["export", at(&p), "--to", "ods", "--out", "-"]).code, 2);
}

#[test]
fn case_6_and_7_nothing_is_written_over_unasked_nor_one_result_over_another() {
    let d = folder("over");
    let p = project(&d, "cure.json", &[(1.0, 2.0)]);
    std::fs::write(d.join("cure.csv"), "mine").unwrap();
    let r = run(&["export", at(&p), "--to", "csv"]);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(r.err.contains("cure.csv is there already") && r.err.contains("--overwrite"), "{}", r.err);
    assert_eq!(read(&d.join("cure.csv")), "mine");
    assert_eq!(run(&["export", at(&p), "--to", "csv", "--overwrite"]).code, 0);
    assert_ne!(read(&d.join("cure.csv")), "mine");

    std::fs::create_dir_all(d.join("b")).unwrap();
    let q = project(&d.join("b"), "cure.json", &[(9.0, 9.0)]);
    let r = run(&["export", at(&p), at(&q), "--to", "csv", "--out", at(&d.join("all")), "--overwrite"]);
    assert_eq!(r.code, 1);
    assert!(r.err.contains("written from another file just now") && r.err.contains("1 of 2 done"), "{}", r.err);
    assert_eq!(read(&d.join("all/cure.csv")), text(&mut opened(&p), CSV));
}

#[test]
fn case_8_rows_at_common_x_values() {
    let d = folder("common");
    let p = project(&d, "cure.json", &[(1.0, 2.0), (3.0, 4.0)]);
    let r = run(&["export", at(&p), "--to", "csv", "--x-values", "0.5", "--out", "-"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.contains("\n1.5,2.5") && r.out.contains("\n2.5,3.5"), "{}", r.out);
    let empty = project(&d, "empty.json", &[]);
    let r = run(&["export", at(&empty), "--to", "csv", "--x-values", "every", "--out", "-"]);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(r.err.contains("--x-values needs an XY graph with points on it"), "{}", r.err);
}

#[test]
fn case_9_10_and_11_pictures_are_read_into_projects_to_check() {
    let d = folder("read");
    let of = |n: &str| repo().join(format!("samples/{n}.png"));
    let (lines, pie, bars) = (of("xy-multiseries-modulus"), of("pie-tilted-market-segments"), of("bar-grouped-viability"));
    let r = run(&["read", at(&lines), at(&pie), at(&bars), "--to", "csv", "--out", at(&d)]);
    assert_eq!(r.code, 1);
    assert!(r.err.contains("pie-tilted-market-segments.png: not read, as Pie") && r.err.contains("2 of 3 done"), "{}", r.err);
    // the figure whose lines have markers is one to look at, the bars are not, and the pie was not read
    let last = r.err.split("2 of 3 done.").nth(1).unwrap();
    assert!(last.contains("Read with nothing to check: 1. Look first at this one:\n  ") && last.contains("xy-multiseries-modulus.png"), "{last}");
    assert!(!last.contains("bar-grouped") && !last.contains("pie-tilted"), "{last}");
    assert!(!d.join("pie-tilted-market-segments.zip").exists());
    assert!(!r.err.contains("capturing"), "nothing is said of a window there is not: {}", r.err);
    assert!(r.err.contains("check: Blend A has 9 markers") && !r.err.contains("Undo"), "{}", r.err);
    let mut app = opened(&d.join("xy-multiseries-modulus.zip"));
    let names: Vec<String> = app.w.session.all_series().iter().map(|s| s.name.clone()).collect();
    assert_eq!(names, ["Blend A", "Blend B", "Blend C", "Blend D"]);
    assert_eq!(read(&d.join("xy-multiseries-modulus.csv")), text(&mut app, CSV));
    assert_eq!(opened(&d.join("bar-grouped-viability.zip")).w.config_id, "bar");
}

#[test]
fn case_17_a_record_says_how_a_figure_was_read_and_changes_nothing() {
    let (with, without) = (folder("record"), folder("no-record"));
    let (lines, pie) = (repo().join("samples/xy-multiseries-modulus.png"), repo().join("samples/pie-tilted-market-segments.png"));
    run(&["read", at(&lines), "--to", "csv", "--out", at(&without)]);
    assert!(!without.join("xy-multiseries-modulus.reading.json").exists(), "only where it is asked for");
    run(&["read", at(&lines), at(&pie), "--to", "csv", "--out", at(&with), "--record"]);
    assert_eq!(read(&with.join("xy-multiseries-modulus.csv")), read(&without.join("xy-multiseries-modulus.csv")));
    let record = |n: &str| serde_json::from_str::<Value>(&read(&with.join(format!("{n}.reading.json")))).unwrap();
    let r = record("xy-multiseries-modulus");
    let step = |n: &str| r["steps"].as_array().unwrap().iter().filter(|s| s["step"] == n).map(|s| s["what"].clone()).collect::<Vec<_>>();
    assert!(step("axes")[0]["x"]["pairs"].as_array().unwrap().len() >= 2);
    let named: Vec<Value> = step("series to read")[0]["entries"].as_array().unwrap().iter().map(|e| e["name"].clone()).collect();
    assert_eq!(named, ["Blend A", "Blend B", "Blend C", "Blend D"]);
    assert!(step("pieces").len() >= 4 && step("line").iter().any(|l| l["said"] == "kept"));
    assert_eq!(step("recorded")[0].as_array().unwrap().len(), 4);
    // the figure that could not be read is the one whose record is wanted most
    assert!(record("pie-tilted-market-segments")["refused"].as_str().unwrap().contains("not read, as Pie"));
    assert_eq!(run(&["export", at(&lines), "--to", "csv", "--record"]).code, 2);
}

/// The shell of Windows hands the star on as it is.
#[test]
fn a_star_stands_for_every_such_file() {
    let d = folder("star");
    project(&d, "a.json", &[(1.0, 2.0)]);
    project(&d, "b.json", &[(1.0, 2.0)]);
    let r = run(&["export", at(&d.join("*.json")), "--to", "csv"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(d.join("a.csv").exists() && d.join("b.csv").exists());
    let r = run(&["export", at(&d.join("*.dig")), "--to", "csv"]);
    assert!(r.code == 1 && r.err.contains("*.dig"), "{}", r.err);
}

#[test]
fn case_12_the_other_command_is_named() {
    let d = folder("other");
    let p = project(&d, "cure.json", &[(1.0, 2.0)]);
    let picture = repo().join("samples/xy-stress-strain.png");
    let r = run(&["export", at(&picture), "--to", "csv", "--out", at(&d)]);
    assert!(r.code == 1 && r.err.contains("plottracer read"), "{}", r.err);
    let r = run(&["read", at(&p)]);
    assert!(r.code == 1 && r.err.contains("plottracer export"), "{}", r.err);
    let r = run(&["read", at(&repo().join("samples/multipage-figures.pdf")), "--out", at(&d)]);
    assert!(r.code == 1 && r.err.contains("in the window"), "{}", r.err);
}

#[test]
fn case_13_a_wrong_command_does_nothing() {
    let d = folder("wrong");
    let p = project(&d, "cure.json", &[(1.0, 2.0)]);
    let p = at(&p);
    for (args, says) in [
        (vec!["export", p], "--to"),
        (vec!["export", "--to", "csv"], "Name the projects"),
        (vec!["export", p, "--to", "docx"], "docx"),
        (vec!["export", p, "--to"], "needs a format"),
        (vec!["export", p, "--to", "csv", "--fast"], "--fast"),
        (vec!["export", p, "--to", "csv", "--x-values", "-1"], "a step above 0"),
        (vec!["export", p, "--to", "csv", "--overwrite=yes"], "takes no value"),
        (vec!["export", p, "--to", "csv", "--type", "bar"], "is for read"),
        (vec!["read", p, "--type", "bars"], "categorical"),
    ] {
        let r = run(&args);
        assert!(r.code == 2 && r.out.is_empty() && r.err.contains(says), "{args:?}: {} {}", r.code, r.err);
    }
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
    assert!(!command_line::is_command(&["figure.png".into()]) && !command_line::is_command(&[]));
}

/// The program itself: what it prints, its exit code, and that it ends in peace after the models have run.
#[test]
fn the_program_reads_a_picture_without_a_display() {
    let d = folder("program");
    let run = |args: &[&str]| std::process::Command::new(env!("CARGO_BIN_EXE_plottracer")).args(args).env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY").output().unwrap();
    let r = run(&["read", at(&repo().join("samples/xy-stress-strain.png")), "--to", "csv", "--out", at(&d)]);
    assert_eq!(r.status.code(), Some(0), "{:?} {}", r.status, String::from_utf8_lossy(&r.stderr));
    assert!(d.join("xy-stress-strain.zip").exists() && d.join("xy-stress-strain.csv").exists());
    let r = run(&["--version"]);
    assert_eq!(String::from_utf8_lossy(&r.stdout).trim(), format!("PlotTracer {}", plottracer_app::help::VERSION));
}

/// Following the advice to add --overwrite must not cost the project itself.
#[test]
fn an_input_is_never_written_over_even_with_overwrite() {
    let d = folder("input");
    let p = project(&d, "cure.json", &[(1.0, 2.0)]);
    let was = read(&p);
    for args in [vec!["export", at(&p), "--to", "json", "--overwrite"], vec!["export", at(&p), "--out", at(&p), "--overwrite"]] {
        let r = run(&args);
        assert_eq!(r.code, 1, "{}", r.err);
        assert!(r.err.contains("is the file it is read from"), "{}", r.err);
        assert_eq!(read(&p), was);
    }
}

/// Some disks take "Run a" and "Run A" for one name.
#[test]
fn figures_whose_file_names_would_meet_each_get_their_own() {
    let d = folder("case");
    let mut app = opened(&project(&d, "cure.json", &[(1.0, 2.0)]));
    let other = opened(&project(&d, "other.json", &[(3.0, 4.0)]));
    app.w.another_figure(Raster::open(&repo().join("samples/xy-stress-strain.png")).unwrap(), PageOrigin { name: None, page: 1, page_transform: None });
    app.w.figure_captured = true;
    app.w.session.replace(plottracer_app::documents::new_session("xy"));
    app.w.session.restore_state(&other.w.session.capture_state());
    app.w.commit();
    app.w.documents.figures.list[0].name = "Run a".into();
    app.w.documents.figures.list[1].name = "Run A".into();
    let two = d.join("two.zip");
    std::fs::write(&two, app.w.project_to_save().unwrap().bytes().unwrap()).unwrap();
    let r = run(&["export", at(&two), "--to", "csv"]);
    assert_eq!(r.code, 0, "{}", r.err);
    let names: Vec<String> = r.out.lines().map(|l| l.to_lowercase()).collect();
    assert!(names.len() == 2 && names[0] != names[1], "{names:?}");
}

/// The series of a second Y axis are read on the first one's numbers: that is said where the reader checks.
#[test]
fn a_second_y_axis_is_something_to_check() {
    let d = folder("second");
    let pic = d.join("lines.png");
    std::fs::copy(repo().join("fixtures/two-axes/lines.png"), &pic).unwrap();
    let r = run(&["read", at(&pic), "--to", "csv", "--out", at(&d.join("data.txt"))]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.err.contains("check: there is a second Y axis at the right"), "{}", r.err);
    assert!(!r.err.contains("press + Add a graph"), "{}", r.err);
    // a name with an ending is a file, also where the ending says no format
    assert!(read(&d.join("data.txt")).lines().count() > 3);
}

/// The window offers the names it read along the axis; here nobody is there to take them, so they are taken.
#[test]
fn categories_have_the_names_printed_under_them() {
    let d = folder("names");
    for (figure, want) in [("bar-box-plot-lap-shear", ["Epoxy", "Acrylic", "Urethane", "Hybrid"]), ("bar-grouped-viability", ["Day 3", "Day 7", "Day 14", "Day 21"])] {
        let out = d.join(format!("{figure}.csv"));
        let said = run(&["read", at(&repo().join(format!("samples/{figure}.png"))), "--to", "csv", "--out", at(&out)]);
        assert_eq!(said.code, 0, "{}", said.err);
        let csv = read(&out);
        for name in want {
            assert!(csv.matches(&format!(",{name},")).count() >= 2, "{name} in {csv}");
        }
    }
}

/// docs/v3.5-boxes-cases.md, 9: white boxes and gray ones with one outline are two series, by their legend.
#[test]
fn a_grouped_box_plot_is_read_whole_with_nobody_helping() {
    let d = folder("boxes");
    let out = d.join("boxes.json");
    let said = run(&["read", at(&repo().join("samples/bar-box-plot-lap-shear.png")), "--to", "json", "--out", at(&out)]);
    assert_eq!(said.code, 0, "{}", said.err);
    let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap();
    let truth: serde_json::Value = serde_json::from_str(&read(&repo().join("samples/bar-box-plot-lap-shear.truth.json"))).unwrap();
    // the points beyond the whiskers: a series beside each, every one with its category
    let mut far = Vec::new();
    for series in ["Dry", "Wet"] {
        let own = got["series"].as_array().unwrap().iter().find(|s| s["name"] == format!("{series} outliers")).expect("a series of outliers");
        far.extend(own["tuples"].as_array().unwrap().iter().map(|r| (series, r["category"].as_str().unwrap().to_string(), r["Outlier"].as_f64().unwrap())));
    }
    far.sort_by(|a, b| a.2.total_cmp(&b.2));
    let mut want: Vec<_> = truth["outliers"].as_array().unwrap().iter().map(|o| (o["series"].as_str().unwrap(), o["category"].as_str().unwrap().to_string(), o["value"].as_f64().unwrap())).collect();
    want.sort_by(|a, b| a.2.total_cmp(&b.2));
    assert_eq!(far.iter().map(|o| (o.0, &o.1)).collect::<Vec<_>>(), want.iter().map(|o| (o.0, &o.1)).collect::<Vec<_>>());
    assert!(far.iter().zip(&want).all(|(a, b)| (a.2 - b.2).abs() < 0.25), "{far:?} for {want:?}");
    let boxes: Vec<_> = got["series"].as_array().unwrap().iter().filter(|s| !s["name"].as_str().unwrap().ends_with("outliers")).collect();
    assert_eq!(boxes.len(), 2);
    for (got, want) in boxes.into_iter().zip(truth["series"].as_array().unwrap()) {
        assert_eq!(got["name"], want["name"]);
        let (rows, boxes) = (got["tuples"].as_array().unwrap(), want["points"].as_array().unwrap());
        assert_eq!(rows.len(), boxes.len());
        for (row, b) in rows.iter().zip(boxes) {
            for (k, t) in [("Whisker Lo", "min"), ("Q1", "q1"), ("Median", "median"), ("Q3", "q3"), ("Whisker Hi", "max")] {
                let (g, w) = (row[k].as_f64().unwrap(), b[t].as_f64().unwrap());
                assert!((g - w).abs() < 0.25, "{k}: {g} for {w}");
            }
        }
    }
}

/// docs/v3.5-recognized-cases.md: the types the classifiers do not know are told by their marks.
#[test]
fn a_figure_s_marks_say_what_type_it_is() {
    let d = folder("types");
    for (figure, want) in [
        ("bubble-catalyst-screening", "Bubble"),
        ("mosaic-packaging-market", "Mosaic"),
        ("bar-stacked-cost", "Stacked bar"),
        ("scatter-crosslink-modulus", "XY"),
        ("xy-multiseries-modulus", "XY"),
        ("bar-grouped-viability", "Bar"),
        ("bar-hatched-extraction-yield", "Bar"),
        ("bar-box-plot-lap-shear", "Box Plot"),
        ("forest-curing-additive", "Forest plot"),
        ("categorical-fiber-modulus", "Line"),
    ] {
        let said = run(&["read", at(&repo().join(format!("samples/{figure}.png"))), "--to", "json", "--out", at(&d.join(format!("{figure}.json")))]);
        assert!(said.err.contains(&format!("read as {want}\n")), "{figure}: {}", said.err);
    }
    // each segment has its own height, and is not measured from the bottom of the pile
    let got: serde_json::Value = serde_json::from_str(&read(&d.join("bar-stacked-cost.json"))).unwrap();
    let labor = got["series"].as_array().unwrap().iter().find(|s| s["name"] == "Labor").unwrap();
    let first = labor["tuples"][0]["Value"].as_f64().unwrap();
    assert!((first - 90.0).abs() < 2.0, "{labor}");
    // told to be a stack only after its axes were read, it still has the names printed along them
    let names: Vec<_> = labor["tuples"].as_array().unwrap().iter().map(|r| r["category"].as_str().unwrap()).collect();
    assert_eq!(names, ["Q1", "Q2", "Q3", "Q4"]);
    // and a type that is named is taken
    let said = run(&["read", at(&repo().join("samples/bubble-catalyst-screening.png")), "--type", "xy", "--to", "json", "--out", at(&d.join("named.json"))]);
    assert!(said.err.contains("read as XY\n"), "{}", said.err);
}

/// 3.8: names along the bottom, printed at a slant so that they lie over each other. A line over them is recorded at each
/// name, and each bar in its own category.
#[test]
fn lines_and_bars_over_slanted_names_are_read_whole_with_nobody_helping() {
    let truth: serde_json::Value = serde_json::from_str(&read(&repo().join("fixtures/names/names.json"))).unwrap();
    for (figure, kind, points, category) in [("lines-crossing", "Line", "points", "Category"), ("bars-slanted-names", "Bar", "tuples", "category")] {
        let out = folder("names").join(format!("{figure}.json"));
        let said = run(&["read", at(&repo().join(format!("fixtures/names/{figure}.png"))), "--to", "json", "--out", at(&out)]);
        assert!(said.err.contains(&format!("read as {kind}\n")), "{figure}: {}", said.err);
        let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap();
        let (names, want) = (truth[figure]["names"].as_array().unwrap(), truth[figure]["series"].as_object().unwrap());
        assert_eq!(got["series"].as_array().unwrap().len(), want.len(), "{figure}");
        for s in got["series"].as_array().unwrap() {
            let (values, rows) = (want[s["name"].as_str().unwrap()].as_array().unwrap(), s[points].as_array().unwrap());
            assert_eq!(rows.len(), names.len(), "{s}");
            for (i, r) in rows.iter().enumerate() {
                assert_eq!(r[category], names[i], "{r}");
                assert!((r["Value"].as_f64().unwrap() - values[i].as_f64().unwrap()).abs() < 0.8, "{figure} {}: {r}, not {}", s["name"], values[i]);
            }
        }
    }
}

/// 3.8: a scatter plot with no legend: the names beside its points, their underlines and the outline round some of them
/// are no series, and are said to be left out. A line across the plot is one.
#[test]
fn names_and_outlines_on_a_scatter_plot_are_no_series() {
    let truth: serde_json::Value = serde_json::from_str(&read(&repo().join("fixtures/names/names.json"))).unwrap();
    for (figure, series, left_out) in [("scatter-names", 1, "2 more colors are drawn in the plot"), ("scatter-names-trend", 2, "2 more colors are drawn in the plot")] {
        let out = folder("scatter-names").join(format!("{figure}.json"));
        let said = run(&["read", at(&repo().join(format!("fixtures/names/{figure}.png"))), "--to", "json", "--out", at(&out)]);
        assert!(said.err.contains(left_out), "{figure}: {}", said.err);
        let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap();
        let got = got["series"].as_array().unwrap();
        assert_eq!(got.len(), series, "{figure}: {}", said.err);
        let want = truth[figure]["points"].as_array().unwrap();
        let points = got.iter().map(|s| s["points"].as_array().unwrap()).find(|p| p.len() == want.len()).unwrap_or_else(|| panic!("{figure}: {}", said.err));
        for w in want {
            let near = |p: &serde_json::Value| (p["X"].as_f64().unwrap() - w[0].as_f64().unwrap()).abs() < 0.1 && (p["Y"].as_f64().unwrap() - w[1].as_f64().unwrap()).abs() < 0.8;
            assert!(points.iter().any(near), "{figure}: {w} in {points:?}");
        }
    }
}

/// 3.8: the gridlines of a figure are no series of it, and a hairline in a compressed picture is a line.
#[test]
fn gridlines_are_no_series_and_a_hairline_is_one() {
    let truth: serde_json::Value = serde_json::from_str(&read(&repo().join("fixtures/lines/lines.json"))).unwrap();
    for (figure, ext) in [("grid", "png"), ("grid-dotted", "png"), ("hairline", "jpg"), ("faint", "jpg")] {
        let out = folder("lines").join(format!("{figure}.json"));
        let said = run(&["read", at(&repo().join(format!("fixtures/lines/{figure}.{ext}"))), "--to", "json", "--out", at(&out)]);
        let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap();
        for (name, want) in truth[figure].as_object().unwrap() {
            let mine = got["series"].as_array().unwrap().iter().filter(|s| s["name"].as_str().unwrap().starts_with(name.as_str()));
            let points: Vec<(f64, f64)> = mine.flat_map(|s| s["points"].as_array().unwrap()).map(|p| (p["X"].as_f64().unwrap(), p["Y"].as_f64().unwrap())).collect();
            assert!((100..400).contains(&points.len()), "{figure}, {name}: {} points. {}", points.len(), said.err);
            for w in want.as_array().unwrap() {
                let (x, y) = (w[0].as_f64().unwrap(), w[1].as_f64().unwrap());
                assert!(points.iter().any(|p| (p.0 - x).abs() < 0.15 && (p.1 - y).abs() < 1.5), "{figure}, {name}: nothing at {x}, {y}");
            }
        }
    }
}

/// 3.8: error bars are recorded without being asked for, under a neutral name or the one the caption gives.
#[test]
fn error_bars_are_recorded_with_nobody_asking() {
    for (figure, name) in [("errorbar-failure-time-asymmetric", None), ("errorbar-tensile-cure", Some("SD"))] {
        let truth: serde_json::Value = serde_json::from_str(&read(&repo().join(format!("samples/{figure}.truth.json")))).unwrap();
        let out = folder("error-bars").join(format!("{figure}.csv"));
        let picture = repo().join(format!("samples/{figure}.png"));
        let mut args = vec!["read", at(&picture), "--to", "csv", "--out", at(&out)];
        args.extend(name.iter().flat_map(|n| ["--errors", n]));
        let said = run(&args);
        let csv = read(&out);
        let rows: Vec<Vec<&str>> = csv.lines().map(|l| l.split(',').collect()).collect();
        let called = name.unwrap_or("Error");
        let column = |side: &str| rows[0].iter().position(|h| h.contains(called) && h.contains(side)).unwrap_or_else(|| panic!("{figure}: no {side} {called} in {}. {}", rows[0].join(","), said.err));
        let (upper, lower) = (column("upper"), column("lower"));
        let want = truth["series"][0]["points"].as_array().unwrap();
        assert_eq!(rows.len() - 1, want.len(), "{csv}");
        let range = want.iter().map(|p| p["yUpper"].as_f64().unwrap()).fold(0.0, f64::max);
        for (row, p) in rows[1..].iter().zip(want) {
            let n = |k: usize| row[k].parse::<f64>().unwrap_or_else(|_| panic!("{csv}"));
            for (got, want) in [(n(upper), p["yUpper"].as_f64().unwrap()), (n(lower), p["yLower"].as_f64().unwrap())] {
                assert!((got - want).abs() < 0.012 * range, "{figure}: {got}, not {want}. {csv}");
            }
        }
        assert!(!said.err.contains("not read as data"), "{}", said.err);
        assert_eq!(said.err.contains("--errors"), name.is_none(), "{}", said.err);
    }
}

/// 3.8: on bar charts too, and none where the figure has none: outlined bars beside each other draw lines like stems.
#[test]
fn error_bars_on_bars_are_recorded_and_outlines_are_none() {
    let truth: serde_json::Value = serde_json::from_str(&read(&repo().join("fixtures/error-bars/error-bars.json"))).unwrap();
    for figure in ["bars", "bars-grouped", "bars-outlined"] {
        let out = folder("error-bars-on-bars").join(format!("{figure}.csv"));
        let said = run(&["read", at(&repo().join(format!("fixtures/error-bars/{figure}.png"))), "--to", "csv", "--out", at(&out)]);
        let csv = read(&out);
        let tables: Vec<Vec<Vec<&str>>> = csv.split("\n\n").map(|t| t.lines().map(|l| l.split(',').collect::<Vec<_>>()).filter(|l| l.len() > 1).collect()).collect();
        for (table, (name, want)) in tables.iter().zip(truth[figure].as_object().unwrap()) {
            let column = |h: &str| table[0].iter().position(|c| *c == h);
            assert_eq!(table.len(), 5, "{figure} {name}: {csv} {}", said.err);
            for side in ["upper", "lower"] {
                let Some(ends) = want[side].as_array() else {
                    assert_eq!(column(&format!("Error {side}")), None, "{figure}: {csv}");
                    continue;
                };
                let c = column(&format!("Error {side}")).unwrap_or_else(|| panic!("{figure} {name}: no {side}. {csv} {}", said.err));
                for (row, end) in table[1..].iter().zip(ends) {
                    let got: f64 = row[c].parse().unwrap_or_else(|_| panic!("{figure} {name}: {csv}"));
                    assert!((got - end.as_f64().unwrap()).abs() < 0.8, "{figure} {name}: {got}, not {end}. {csv}");
                }
            }
        }
        assert_eq!(tables.len(), truth[figure].as_object().unwrap().len(), "{csv}");
    }
}

/// 3.8: a spider chart with nobody helping: center, axes, their names and numbers, and every series.
#[test]
fn a_spider_chart_is_read_from_start_to_finish() {
    let truth: serde_json::Value = serde_json::from_str(&read(&repo().join("fixtures/spiders/spiders.json"))).unwrap();
    for (figure, t) in truth.as_object().unwrap() {
        let out = folder("spiders").join(format!("{figure}.json"));
        let said = run(&["read", at(&repo().join("fixtures/spiders").join(figure)), "--to", "json", "--out", at(&out)]);
        let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap();
        let (names, want) = (t["names"].as_array().unwrap(), t["series"].as_object().unwrap());
        let range = t["hi"].as_f64().unwrap() - t["lo"].as_f64().unwrap();
        let series = got["series"].as_array().unwrap();
        assert_eq!(series.len(), want.len(), "{figure}: the web is no series. {}", said.err);
        let (mut right, mut named) = (0, 0);
        for (name, values) in want {
            let s = if want.len() == 1 { &series[0] } else { series.iter().find(|s| s["name"] == name.as_str()).unwrap_or_else(|| panic!("{figure}: no {name}. {}", said.err)) };
            for (axis, v) in names.iter().zip(values.as_array().unwrap()) {
                let point = s["points"].as_array().unwrap().iter().find(|p| p["Name"].as_str().is_some_and(|n| n.starts_with(&axis.as_str().unwrap()[..4])));
                named += usize::from(point.is_some_and(|p| p["Name"] == *axis));
                right += usize::from(point.and_then(|p| p["Value"].as_f64()).is_some_and(|got| (got - v.as_f64().unwrap()).abs() < 0.03 * range));
            }
        }
        let all = names.len() * want.len();
        assert!(right * 10 >= all * 9, "{figure}: {right} of {all}. {}", said.err);
        // a ring that touches a name can cost it a letter
        assert!(named * 10 >= all * 8, "{figure}: {named} of {all} by their whole name. {}", said.err);
    }
}

/// 3.8: with three axes the classifiers are unsure of a spider chart, and its web and its names settle it.
#[test]
fn a_spider_with_three_axes_is_recognized() {
    let out = folder("three").join("three.json");
    let said = run(&["read", at(&repo().join("fixtures/spiders/three.png")), "--to", "json", "--out", at(&out)]);
    assert!(said.err.contains("read as Spider") && !said.err.contains("not recognized"), "{}", said.err);
}

/// 3.8: numbers in a slanted row (slanted.png), numbers that lost their point and read 15, 2, 25 (halves.png), and rings
/// closer than the numbers are high (close.jpg). What is read is right; no scale is a ring or ten times off.
#[test]
fn the_numbers_of_a_spider_are_looked_for_ring_by_ring() {
    let truth: serde_json::Value = serde_json::from_str(&read(&repo().join("fixtures/spiders/numbers.json"))).unwrap();
    for (figure, t) in truth.as_object().unwrap() {
        let out = folder("numbers").join(format!("{figure}.json"));
        let said = run(&["read", at(&repo().join("fixtures/spiders").join(figure)), "--to", "json", "--out", at(&out)]);
        assert!(out.exists(), "{figure}: {}", said.err);
        let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap();
        let range = t["hi"].as_f64().unwrap() - t["lo"].as_f64().unwrap();
        // the values of each axis, whatever the series are called
        let (mut values, mut all) = (0, 0);
        for (i, _) in t["names"].as_array().unwrap().iter().enumerate() {
            let want: Vec<f64> = t["series"].as_object().unwrap().values().map(|v| v[i].as_f64().unwrap()).collect();
            all += want.len();
            for p in got["series"].as_array().unwrap().iter().flat_map(|s| s["points"].as_array().unwrap()).filter(|p| p["Axis"] == i as u64 + 1) {
                let Some(v) = p["Value"].as_f64() else { continue };
                values += 1;
                assert!(want.iter().any(|w| (w - v).abs() < 0.05 * range), "{figure}, axis {i}: {v} is none of {want:?}");
            }
        }
        assert!(values * 10 >= all * 8, "{figure}: {values} of {all}. {}", said.err);
    }
}

/// 3.8: the rim of a filled marker is no piece of a line, and pieces that were joined are not said to be apart.
#[test]
fn a_thick_line_through_round_markers_is_one_line() {
    let out = folder("rims").join("rims.json");
    let said = run(&["read", at(&repo().join("samples/xy-two-y-axes-fermentation.png")), "--to", "json", "--out", at(&out)]);
    let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap();
    let names: Vec<&str> = got["graphs"].as_array().unwrap().iter().flat_map(|g| g["data"]["series"].as_array().unwrap()).map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Biomass", "Dissolved oxygen"], "{}", said.err);
    assert!(!said.err.contains("left apart") && !said.out.contains("left apart"), "{}{}", said.out, said.err);
}

/// 3.8: the colors of the axes say which series is on which, and each is read on its own.
#[test]
fn a_series_in_the_color_of_the_right_axis_is_read_on_it() {
    let truth: serde_json::Value = serde_json::from_str(&read(&repo().join("samples/xy-two-y-axes-fermentation.truth.json"))).unwrap();
    let out = folder("right").join("right.json");
    let said = run(&["read", at(&repo().join("samples/xy-two-y-axes-fermentation.png")), "--to", "json", "--out", at(&out)]);
    let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap();
    let graphs = got["graphs"].as_array().unwrap_or_else(|| panic!("one graph only. {}", said.err));
    assert_eq!(graphs.len(), 2);
    for ((g, t), near) in graphs.iter().zip(truth["series"].as_array().unwrap()).zip([0.25, 2.0]) {
        let series = g["data"]["series"].as_array().unwrap();
        assert_eq!((series.len(), &series[0]["name"]), (1, &t["name"]), "{}", said.err);
        for w in t["points"].as_array().unwrap() {
            let (x, y) = (w["x"].as_f64().unwrap(), w["y"].as_f64().unwrap());
            let p = series[0]["points"].as_array().unwrap().iter().min_by(|a, b| (a["X"].as_f64().unwrap() - x).abs().total_cmp(&(b["X"].as_f64().unwrap() - x).abs())).unwrap();
            assert!((p["Y"].as_f64().unwrap() - y).abs() < near, "{} at {x}: {p}", t["name"]);
        }
    }
    assert!(!said.err.contains("were read on the numbers of the left one"), "{}", said.err);
}

/// Both axes carry the same numbers: every series is read on the left one, and none is lost.
#[test]
fn an_axis_drawn_again_at_the_right_loses_no_series() {
    let out = folder("twice").join("twice.json");
    let said = run(&["read", at(&repo().join("fixtures/two-axes/same-numbers.png")), "--to", "json", "--out", at(&out)]);
    let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap();
    let names: Vec<&str> = got["series"].as_array().unwrap_or_else(|| panic!("{}", said.err)).iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Yield", "Purity"], "{}", said.err);
    assert!(!said.err.contains("second Y axis"), "{}", said.err);
}

/// A purple line across a black one, with no legend: their mix where they cross is no ink the purple is the edge of.
#[test]
fn a_line_across_a_darker_one_is_a_series() {
    let out = folder("across").join("across.json");
    let said = run(&["read", at(&repo().join("fixtures/two-axes/across.png")), "--to", "json", "--out", at(&out)]);
    let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap();
    assert_eq!(got["graphs"].as_array().map(Vec::len), Some(2), "{}", said.err);
}

/// Of a legend in one row the detector saw one entry only: the other is read all the same.
#[test]
fn a_legend_entry_the_detector_missed_is_read() {
    let out = folder("missed").join("missed.json");
    let said = run(&["read", at(&repo().join("fixtures/two-axes/one-row.png")), "--to", "json", "--out", at(&out)]);
    assert!(said.err.contains("eld: 1 line") && said.err.contains("Purity: "), "{}", said.err);
}

/// Every axis of the sample has a scale of its own, and one of its numbers lies under a line.
#[test]
fn a_spider_with_its_own_scale_on_every_axis_is_read() {
    let truth: serde_json::Value = serde_json::from_str(&read(&repo().join("samples/spider-material-profile.truth.json"))).unwrap();
    let out = folder("spider-own").join("own.json");
    let said = run(&["read", at(&repo().join("samples/spider-material-profile.png")), "--to", "json", "--out", at(&out)]);
    let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap();
    let ends = [120.0, 60.0, 25.0, 100.0, 80.0, 5.0];
    for (s, t) in got["series"].as_array().unwrap().iter().zip(truth["series"].as_array().unwrap()) {
        assert_eq!(s["name"], t["name"]);
        for ((p, w), end) in s["points"].as_array().unwrap().iter().zip(t["points"].as_array().unwrap()).zip(ends) {
            assert_eq!(p["Name"], w["name"]);
            assert!((p["Value"].as_f64().unwrap() - w["value"].as_f64().unwrap()).abs() < 0.02 * end, "{p} {w} {}", said.err);
        }
        assert_eq!(s["points"].as_array().unwrap().len(), 6);
    }
}

/// 3.8: with no legend, the shades of bands and of where they overlap are no series, nor is a grid seen through them.
#[test]
fn bands_over_each_other_are_no_series() {
    let truth: serde_json::Value = serde_json::from_str(&read(&repo().join("fixtures/bands/bands.json"))).unwrap();
    for (figure, ext) in [("one", "png"), ("two", "png"), ("three", "png"), ("soft", "png")] {
        let out = folder("bands").join(format!("{figure}.json"));
        let said = run(&["read", at(&repo().join(format!("fixtures/bands/{figure}.{ext}"))), "--to", "json", "--out", at(&out)]);
        let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap();
        let anchors = &truth[figure]["calibration"]["anchors"];
        let on = |axis: [&str; 2], pixel: &str, v: f64| {
            let of = |k: &str, w: &str| anchors[k][w].as_f64().unwrap();
            of(axis[0], "value") + (v - of(axis[0], pixel)) * (of(axis[1], "value") - of(axis[0], "value")) / (of(axis[1], pixel) - of(axis[0], pixel))
        };
        let lines: Vec<Vec<(f64, f64)>> = got["series"].as_array().unwrap().iter().filter_map(|s| s["points"].as_array()).map(|p| p.iter().filter_map(|p| Some((p["X"].as_f64()?, p["Y"].as_f64()?))).collect()).collect();
        let want = truth[figure]["series"].as_object().unwrap();
        // "Series 1 2" is a second piece in the ink of "Series 1"
        let inks: std::collections::BTreeSet<String> = got["series"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap().split(' ').take(2).collect::<Vec<_>>().join(" ")).filter(|n| n.starts_with("Series")).collect();
        assert_eq!(inks.len(), want.len(), "{figure}: {}", said.err);
        let mut every: Vec<(f64, f64)> = Vec::new();
        for (name, s) in want {
            let line: Vec<(f64, f64)> = s["line"].as_array().unwrap().iter().map(|p| (on(["x1", "x2"], "px", p[0].as_f64().unwrap()), on(["y1", "y2"], "py", p[1].as_f64().unwrap()))).collect();
            let missed = |l: &Vec<(f64, f64)>| line.iter().filter(|w| !l.iter().any(|p| (p.0 - w.0).abs() < 0.15 && (p.1 - w.1).abs() < 0.8)).count();
            let fewest = lines.iter().map(missed).min().unwrap();
            assert!(fewest * 20 <= line.len(), "{figure} {name}: {fewest} of {} are missing. {}", line.len(), said.err);
            every.extend(line);
        }
        // a few bits of gridline may stay where a band ends
        let all: Vec<&(f64, f64)> = lines.iter().flatten().collect();
        let stray = all.iter().filter(|p| !every.iter().any(|w| (p.0 - w.0).abs() < 0.2 && (p.1 - w.1).abs() < 1.5)).count();
        assert!(stray * 8 <= all.len(), "{figure}: {stray} of {} points are on no line. {}", all.len(), said.err);
    }
}

/// 3.8: every slice of a pie or a donut with its share and its name, from beside it or from the legend.
#[test]
fn pies_are_read_with_the_names_of_their_slices() {
    let truth: serde_json::Value = serde_json::from_str(&read(&repo().join("fixtures/pies/pies.json"))).unwrap();
    for figure in ["plain", "legend", "donut", "pulled-out", "one-half", "all-pulled-out"] {
        let out = folder("pies").join(format!("{figure}.csv"));
        let said = run(&["read", at(&repo().join(format!("fixtures/pies/{figure}.png"))), "--to", "csv", "--out", at(&out)]);
        let csv = read(&out);
        let got: Vec<(String, f64)> = csv.lines().skip(1).map(|l| (l.split(',').next().unwrap().to_string(), l.rsplit(',').next().unwrap().parse().unwrap())).collect();
        let want = truth[figure]["slices"].as_array().unwrap();
        assert_eq!(got.len(), want.len(), "{figure}: {csv} {}", said.err);
        for (g, w) in got.iter().zip(want) {
            assert_eq!(g.0, w[0].as_str().unwrap(), "{figure}");
            assert!((g.1 - w[1].as_f64().unwrap()).abs() < 0.3, "{figure}: {g:?}, not {w}");
        }
    }
}

/// 3.8: the number printed on a slice is its value where it is what is drawn, in every way a figure prints it.
#[test]
fn the_numbers_printed_on_a_pie_are_its_values() {
    let truth: serde_json::Value = serde_json::from_str(&read(&repo().join("fixtures/pies/pies.json"))).unwrap();
    let whole = |v: &[f64]| v.iter().map(|v| v.to_string()).collect::<Vec<_>>();
    for (figure, values, said_of_it) in [
        ("other-way", vec![41.0, 7.0, 2.0, 20.0, 30.0], None),
        ("many", vec![], None),
        ("numbers-in-legend", vec![25.0, 34.0, 25.0, 8.0, 8.0], None),
        ("bar-of-pie", vec![12.0, 26.0, 41.0, 21.0], None),
        ("counts", vec![48.0, 30.0, 24.0, 18.0], None),
        ("one-wrong", vec![12.0, 33.0, 40.0, 15.0], Some("45% is printed on it. The other slices leave 40%, which is its value.")),
        ("sum-is-104", vec![13.0, 34.0, 41.0, 16.0], Some("add up to 104, not 100")),
        ("one-color", vec![25.0, 22.0, 20.0, 17.0, 16.0, 25.0, 22.0, 20.0, 17.0, 16.0], None),
    ] {
        let out = folder("pies-printed").join(format!("{figure}.csv"));
        let said = run(&["read", at(&repo().join(format!("fixtures/pies/{figure}.png"))), "--type", "pie", "--to", "csv", "--out", at(&out)]);
        let csv = read(&out);
        let rows: Vec<&str> = csv.lines().filter(|l| l.contains(',') && !l.starts_with("category")).collect();
        let got: Vec<String> = rows.iter().map(|l| l.rsplit(',').next().unwrap().to_string()).collect();
        if !values.is_empty() {
            assert_eq!(got, whole(&values), "{figure}: {}", said.err);
        }
        if figure != "other-way" {
            let names: Vec<String> = rows.iter().map(|l| l.split(',').next().unwrap().replace(' ', "")).collect();
            let want = truth[figure]["pies"].as_array().cloned().unwrap_or_else(|| vec![truth[figure]["slices"].clone()]);
            let want: Vec<String> = want.iter().flat_map(|p| p.as_array().unwrap().iter().map(|s| s[0].as_str().unwrap().replace(' ', "")).collect::<Vec<_>>()).map(|n| n.split('(').next().unwrap().to_string()).collect();
            assert_eq!(names, want, "{figure}: {}", said.err);
        }
        match said_of_it {
            Some(s) => assert!(said.err.contains(s), "{figure}: {}", said.err),
            None => assert!(!said.err.contains("check:"), "{figure}: {}", said.err),
        }
    }
}

/// 3.8: the numbers printed on bars are their values to the last digit, and their scale where the axis has none. White bars
/// are read as any other.
#[test]
fn the_numbers_printed_on_bars_are_read() {
    let truth: serde_json::Value = serde_json::from_str(&read(&repo().join("fixtures/bars/bars.json"))).unwrap();
    for (figure, exact, said_of_it) in [("numbers-above", true, None), ("numbers-only", true, Some("its scale is that of the numbers printed on the bars")), ("white-bars", false, None)] {
        let out = folder("bars-printed").join(format!("{figure}.json"));
        let said = run(&["read", at(&repo().join(format!("fixtures/bars/{figure}.png"))), "--to", "json", "--out", at(&out)]);
        let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap_or_else(|_| panic!("{figure}: {}", said.err));
        let bars = got["series"][0]["tuples"].as_array().unwrap();
        let of = |k: &str| truth[figure][k].as_array().unwrap().clone();
        assert_eq!(bars.iter().map(|b| b["category"].clone()).collect::<Vec<_>>(), of("names"), "{figure}: {}", said.err);
        let (values, want): (Vec<f64>, Vec<f64>) = (bars.iter().map(|b| b["Value"].as_f64().unwrap()).collect(), of("values").iter().map(|v| v.as_f64().unwrap()).collect());
        let top = want.iter().copied().fold(0.0, f64::max);
        assert!(values.iter().zip(&want).all(|(v, w)| if exact { v == w } else { (v - w).abs() < 0.01 * top }), "{figure}: {values:?}, {want:?}: {}", said.err);
        assert!(!said.err.contains("check:"), "{figure}: {}", said.err);
        if let Some(s) = said_of_it {
            assert!(said.err.contains(s), "{figure}: {}", said.err);
        }
    }
}

/// 3.8: tilted pies, half ones and gauges, by their shares, through the axes that are saved with the project.
#[test]
fn tilted_and_half_pies_are_read() {
    let truth: serde_json::Value = serde_json::from_str(&read(&repo().join("fixtures/pies/pies.json"))).unwrap();
    for figure in ["tilted", "perspective", "half", "gauge"] {
        let out = folder("pies-tilted");
        let project = out.join(format!("{figure}.plottracer"));
        let csv = out.join(format!("{figure}.csv"));
        let said = run(&["read", at(&repo().join(format!("fixtures/pies/{figure}.png"))), "--type", "pie", "--to", "project", "--out", at(&project)]);
        assert!(project.exists(), "{figure}: {}", said.err);
        let said = run(&["export", at(&project), "--to", "csv", "--out", at(&csv)]);
        let got: Vec<f64> = read(&csv).lines().skip(1).map(|l| l.rsplit(',').next().unwrap().parse().unwrap()).collect();
        let want = truth[figure]["slices"].as_array().unwrap();
        assert_eq!(got.len(), want.len(), "{figure}: {got:?} {}", said.err);
        for (g, w) in got.iter().zip(want) {
            assert!((g - w[1].as_f64().unwrap()).abs() < 0.5, "{figure}: {got:?}, not {want:?}");
        }
    }
}

/// 3.8, docs/v3.8-broken-line-cases.md: compression gave the edge of one line the color of the other. The name in the legend
/// is that of the line, and not of two specks.
#[test]
fn a_speck_on_another_line_does_not_take_a_name() {
    let out = folder("speck").join("speck.json");
    let said = run(&["read", at(&repo().join("fixtures/broken-lines/speck-of-another.jpg")), "--to", "json", "--out", at(&out)]);
    let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap();
    let got: Vec<(&str, usize)> = got["series"].as_array().unwrap().iter().map(|s| (s["name"].as_str().unwrap(), s["points"].as_array().unwrap().len())).collect();
    assert_eq!(got.iter().map(|s| s.0).collect::<Vec<_>>(), ["Industrial", "Sample"], "{}", said.err);
    assert!(got[1].1 > 100, "{got:?}");
}

/// 3.8: each pie of a figure in a graph of its own.
#[test]
fn several_pies_are_each_a_graph() {
    let out = folder("pies-several").join("several.csv");
    let said = run(&["read", at(&repo().join("fixtures/pies/several.png")), "--type", "pie", "--to", "csv", "--out", at(&out)]);
    let csv = read(&out);
    let of = |graph: &str| csv.split("Graph ").find(|g| g.starts_with(graph)).map_or(0, |g| g.lines().filter(|l| l.starts_with(',')).count());
    assert_eq!((of("1"), of("2")), (4, 5), "{csv} {}", said.err);
}

/// 3.8: a point is recorded once and only once: where each has a color of its own, and where one has two shades.
#[test]
fn every_point_of_a_scatter_plot_is_recorded_once() {
    let truth: serde_json::Value = serde_json::from_str(&read(&repo().join("fixtures/names/names.json"))).unwrap();
    for (figure, series) in [("scatter-own-colors", 8), ("scatter-two-shades", 1)] {
        let out = folder("scatter-once").join(format!("{figure}.json"));
        let said = run(&["read", at(&repo().join(format!("fixtures/names/{figure}.png"))), "--to", "json", "--out", at(&out)]);
        let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap();
        let got = got["series"].as_array().unwrap();
        assert_eq!(got.len(), series, "{figure}: {}", said.err);
        let points: Vec<&serde_json::Value> = got.iter().flat_map(|s| s["points"].as_array().unwrap()).collect();
        let want = truth[figure]["points"].as_array().unwrap();
        assert_eq!(points.len(), want.len(), "{figure}: {}", said.err);
        for w in want {
            let near = |p: &&serde_json::Value| (p["X"].as_f64().unwrap() - w[0].as_f64().unwrap()).abs() < 0.1 && (p["Y"].as_f64().unwrap() - w[1].as_f64().unwrap()).abs() < 0.8;
            assert!(points.iter().any(near), "{figure}: {w} in {points:?}");
        }
    }
}

/// 3.6: a forest plot, whose rows end in a year that is no number of an axis.
#[test]
fn a_forest_plot_is_read_whole_with_nobody_helping() {
    let out = folder("forest").join("read.json");
    let said = run(&["read", at(&repo().join("samples/forest-curing-additive.png")), "--to", "json", "--out", at(&out)]);
    assert!(said.err.contains("read as Forest plot\n"), "{}", said.err);
    let truth: serde_json::Value = serde_json::from_str(&read(&repo().join("samples/forest-curing-additive.truth.json"))).unwrap();
    let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap();
    let (got, want) = (got["series"][0]["points"].as_array().unwrap(), truth["series"][0]["points"].as_array().unwrap());
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        assert_eq!((&g["Category"], g["Position"].as_f64()), (&w["category"], Some(i as f64 + 1.0)), "{g}");
        for (mine, theirs) in [("Value", "value"), ("Interval lower", "lower"), ("Interval upper", "upper")] {
            let (a, b) = (g[mine].as_f64().unwrap_or_else(|| panic!("{mine} of {g}")), w[theirs].as_f64().unwrap());
            assert!((a / b - 1.0).abs() < 0.015, "{mine}: {a} is not {b}, {g}");
        }
    }
}

/// 3.6: an axis that leaves out a stretch, read on both sides of its break, and the bars through it whole.
#[test]
fn bars_through_a_broken_axis_are_read_whole_with_nobody_helping() {
    let out = folder("broken").join("read.json");
    let said = run(&["read", at(&repo().join("samples/bar-broken-leaching.png")), "--to", "json", "--out", at(&out)]);
    let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap();
    let truth: serde_json::Value = serde_json::from_str(&read(&repo().join("samples/bar-broken-leaching.truth.json"))).unwrap();
    let (rows, want) = (got["series"][0]["tuples"].as_array().unwrap(), truth["series"][0]["points"].as_array().unwrap());
    assert_eq!(rows.len(), want.len(), "{} {rows:?}", said.err);
    for (r, w) in rows.iter().zip(want) {
        assert_eq!(r["category"], w["category"]);
        let (g, w) = (r["Value"].as_f64().unwrap(), w["value"].as_f64().unwrap());
        assert!((g / w - 1.0).abs() < 0.015, "{g} is not {w}");
    }
}

/// Case 10 of `docs/v3.6-forest-cases.md`: two series to a row, told apart by the legend.
#[test]
fn a_forest_plot_with_two_series_to_a_row_gives_both_with_nobody_helping() {
    let dry = [(0.8, 0.55, 1.1), (0.6, 0.4, 0.9), (1.1, 0.8, 1.5), (0.9, 0.7, 1.2), (0.7, 0.5, 1.0), (0.85, 0.6, 1.2)];
    let wet = [(1.3, 1.0, 1.7), (1.0, 0.7, 1.4), (1.6, 1.2, 2.1), (1.2, 0.9, 1.6), (1.1, 0.8, 1.5), (1.4, 1.1, 1.8)];
    let out = folder("forest-two").join("read.json");
    let said = run(&["read", at(&repo().join("fixtures/forest/two-series.png")), "--to", "json", "--out", at(&out)]);
    let got: serde_json::Value = serde_json::from_str(&read(&out)).unwrap();
    for (i, (name, want)) in [("Dry", dry), ("Wet", wet)].into_iter().enumerate() {
        let s = &got["series"][i];
        assert_eq!(s["name"], name, "{}", said.err);
        let rows = s["points"].as_array().unwrap();
        assert_eq!(rows.len(), want.len(), "{name}: {rows:?}");
        for (r, w) in rows.iter().zip(want) {
            for (k, w) in [("Value", w.0), ("Interval lower", w.1), ("Interval upper", w.2)] {
                let g = r[k].as_f64().unwrap();
                assert!((g - w).abs() < 0.02, "{name} {} {k}: {g} is not {w}", r["Category"]);
            }
        }
    }
}
