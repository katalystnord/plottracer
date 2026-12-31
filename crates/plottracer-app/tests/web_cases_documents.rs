//! Today's cases for projects saved and opened, documents of pages, and where a figure came from.
mod driver;
mod web;
use driver::*;
use egui::Key;
use egui_kittest::kittest::Queryable;
use web::folder;

fn dig(system: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE engauge>\n<Document VersionNumber=\"11.0\"><CoordSystem>{system}</CoordSystem></Document>")
}

const SYSTEM: &str = "<Coords Type=\"0\" TypeString=\"Cartesian\" ScaleXThetaString=\"Linear\" ScaleYRadiusString=\"Linear\" UnitsThetaString=\"Degrees (DDD.DDDDD)\"/>\
<Curve CurveName=\"Axes\"><CurvePoints>\
<Point IsAxisPoint=\"True\" IsXOnly=\"False\"><PositionScreen X=\"100\" Y=\"500\"/><PositionGraph X=\"0\" Y=\"0\"/></Point>\
<Point IsAxisPoint=\"True\" IsXOnly=\"False\"><PositionScreen X=\"600\" Y=\"500\"/><PositionGraph X=\"10\" Y=\"0\"/></Point>\
<Point IsAxisPoint=\"True\" IsXOnly=\"False\"><PositionScreen X=\"100\" Y=\"100\"/><PositionGraph X=\"0\" Y=\"1\"/></Point>\
</CurvePoints></Curve><CurvesGraphs><Curve CurveName=\"Curve1\"><CurvePoints>\
<Point><PositionScreen X=\"350\" Y=\"300\"/></Point></CurvePoints></Curve></CurvesGraphs>";

#[test]
fn what_an_import_could_not_bring_is_said_and_goes_with_its_figure() {
    let at = folder("notice").join("one.dig");
    std::fs::write(&at, dig(SYSTEM)).unwrap();
    let mut a = App::web_empty();
    a.open_by("Open Project", &at);
    a.assert_says("image could not be read");
    a.assert_says("opens without it");
    a.assert_row(0, &[5.0, 0.5]);
    a.open_by("Open Image", &repo().join("samples/xy-stress-strain.png"));
    a.assert_silent("image could not be read");
    assert!(a.w().image.is_some());
}

#[test]
fn a_saved_bar_chart_of_floating_bars_reopens_as_a_span_chart() {
    let at = folder("floating").join("bars.zip");
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.pull((150.0, 250.0), (150.0, 350.0));
    a.pull((350.0, 230.0), (350.0, 330.0));
    a.save_to(&at);
    a.reopen(&at);
    a.assert_says("opened as a Span chart");
    assert_eq!(a.w().config_id, "span");
    a.assert_number_in(0, 2, 1.667);
    a.assert_number_in(0, 3, 5.0);
}

#[test]
fn a_saved_project_holds_the_figure_the_points_and_what_wrote_it() {
    let at = folder("shape").join("p.zip");
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    a.save_to(&at);
    let p = App::saved(&at);
    assert_eq!(p["plotTracerProject"], 1);
    assert_eq!(p["plotData"]["axesColl"][0]["type"], "XYAxes");
    assert_eq!(p["plotData"]["datasetColl"][0]["data"].as_array().unwrap().len(), 1);
    assert!(p["image"]["dataURL"].is_null());
    assert_eq!((p["image"]["path"].as_str(), p["image"]["mime"].as_str(), p["image"]["fileName"].as_str()), (Some("image.png"), Some("image/png"), Some("xy-stress-strain.png")));
    assert_eq!(p["appVersion"].as_str(), Some(plottracer_app::help::VERSION));
    assert!(p["savedAt"].as_str().is_some_and(|t| t.starts_with("20") && t.ends_with('Z')));
    assert_eq!(std::fs::read(&at).unwrap()[..4], [0x50, 0x4b, 3, 4]);
    let mut a = App::web_empty();
    a.reopen(&at);
    assert!(a.calibrated());
    a.assert_row(0, &[5.0, 5.0]);
}

#[test]
fn a_curve_of_guide_points_comes_back_whole() {
    let at = folder("guide").join("p.zip");
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tool("Follow guide points");
    a.tap(420.0, 450.0);
    a.tap(620.0, 130.0);
    let (rows, text) = (a.rows(), a.text());
    assert!(rows > 3, "{rows}");
    a.save_to(&at);
    let mut a = App::web_empty();
    a.reopen(&at);
    assert_eq!((a.rows(), a.text()), (rows, text));
    // the guide points still drive the curve
    let ends = a.points();
    let (x, y) = ends[0];
    a.points_tool();
    a.drag((x, y), (x, y - 40.0));
    assert_ne!(a.points()[rows / 2], ends[rows / 2]);
}

#[test]
fn a_crop_is_named_beside_the_figure_and_saved_with_it() {
    let at = folder("crop").join("p.zip");
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.press("Edit image (crop, rotate, flip, straighten)");
    a.press("Crop\u{2026}");
    a.pull((470.0, 60.0), (640.0, 300.0));
    a.press("Apply crop");
    a.assert_says("cropped from 900\u{d7}700");
    a.save_to(&at);
    let kinds: Vec<String> = App::saved(&at)["provenance"]["edits"].as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap().into()).collect();
    assert_eq!(kinds, ["crop"]);
    a.open_by("Open Image", &repo().join("samples/xy-stress-strain.png"));
    a.assert_silent("cropped from");
    a.reopen(&at);
    a.assert_says("cropped from 900\u{d7}700");
}

#[test]
fn a_page_s_edits_are_recorded_in_order_and_undo_takes_the_last_away() {
    let d = folder("edits");
    let mut a = App::web_empty();
    a.open_by("Open Image", &repo().join("samples/multipage-figures.pdf"));
    a.press("Next PDF page");
    a.settle();
    a.assert_says("p.2");
    a.capture();
    a.calibrate_only();
    a.press("Edit image (crop, rotate, flip, straighten)");
    a.press("Rotate \u{21bb}");
    a.press("Flip H");
    let at = a.0.get_by_role_and_label(egui::accesskit::Role::Slider, "Straighten").rect().center();
    a.press_at(at, 1);
    for _ in 0..20 {
        a.key(Key::ArrowRight);
    }
    assert!((a.w().image_editing.angle - 2.0).abs() < 1e-6, "{}", a.w().image_editing.angle);
    a.press("Apply angle");
    let kinds = |a: &mut App, name: &str| {
        let at = d.join(name);
        a.save_to(&at);
        let p = App::saved(&at)["provenance"].clone();
        let kinds: Vec<String> = p["edits"].as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap().to_string()).filter(|k| k != "crop").collect();
        (p, kinds)
    };
    let (p, k) = kinds(&mut a, "all.zip");
    assert_eq!((p["source"]["page"].as_f64(), p["source"]["pageTransform"].as_array().map(Vec::len)), (Some(2.0), Some(6)));
    assert_eq!(k, ["rotate-cw", "flip-h", "rotate"]);
    assert!((p["edits"].as_array().unwrap().last().unwrap()["deg"].as_f64().unwrap() - 2.0).abs() < 1e-5);
    a.undo();
    assert_eq!(kinds(&mut a, "undone.zip").1, ["rotate-cw", "flip-h"]);
}

#[test]
fn an_example_or_another_picture_lets_a_page_s_document_go() {
    let pdf = repo().join("samples/multipage-figures.pdf");
    let mut a = App::web_empty();
    a.open_by("Open Image", &pdf);
    a.assert_says("source PDF included");
    a.press("Help (F1)");
    a.press("Diffusion rate");
    a.settle();
    a.assert_silent("source PDF included");
    a.assert_silent("Page 1 / 3");
    a.open_by("Open Image", &pdf);
    a.assert_says("Page 1 / 3");
    a.open_by("Open Image", &repo().join("samples/xy-stress-strain.png"));
    a.assert_silent("Page 1 / 3");
    a.assert_silent("p.1");
    a.open_by("Open Image", &pdf);
    a.assert_says("Page 1 / 3");
}

#[test]
fn an_uncalibrated_figure_is_not_saved_and_says_why() {
    let mut a = App::web("XY");
    a.press("Save Project");
    a.settle();
    a.assert_says("Calibrate the axes");
}

#[test]
fn a_measurement_is_saved_and_its_ends_move_by_the_arrows() {
    let at = folder("measure").join("p.zip");
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.press("Measure");
    a.tap(460.0, 300.0);
    a.tap(660.0, 180.0);
    assert_eq!(a.w().measures.list.len(), 1);
    a.save_to(&at);
    assert_eq!(App::saved(&at)["measurements"][0]["tool"], "slope");
    a.reopen(&at);
    a.press("Measure");
    a.assert_says("1.2");
    a.tap(460.0, 300.0);
    a.assert_says("Measurement point selected");
    for _ in 0..12 {
        a.key(Key::ArrowUp);
    }
    a.assert_says("slope 1.14");
}

fn exported(a: &mut App, dir: &std::path::Path, format: &str, ext: &str) -> String {
    let at = dir.join(format!("{}.{ext}", format.len()));
    a.export(format, &at);
    std::fs::read_to_string(&at).unwrap()
}

fn numbers(line: &str) -> Vec<f64> {
    line.split(',').map(|v| v.parse().unwrap_or(f64::NAN)).collect()
}

#[test]
fn a_flat_series_is_exported_with_its_pixels_and_its_measurements() {
    let d = folder("flat");
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    a.tap(400.0, 100.0);
    let csv = exported(&mut a, &d, "CSV (.csv)", "csv");
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], "x_px,y_px,X,Y");
    for (line, v) in lines[1..].iter().zip([5.0, 10.0]) {
        assert!(numbers(line)[2..].iter().all(|n| (n - v).abs() < 1e-6), "{line}");
    }
    let tsv = exported(&mut a, &d, "TSV (.tsv)", "tsv");
    assert_eq!(tsv.lines().next().unwrap().split('\t').collect::<Vec<_>>(), ["x_px", "y_px", "X", "Y"]);
    assert!(!tsv.contains(','));
    let r = exported(&mut a, &d, "R (.R)", "R");
    for t in ["data <- data.frame(", "X = c(", "Y = c(", "stringsAsFactors = FALSE"] {
        assert!(r.contains(t), "{t}");
    }
    assert!(!r.contains("check.names"));
    a.press("Measure");
    a.tap(350.0, 250.0);
    a.tap(450.0, 200.0);
    let csv = exported(&mut a, &d, "CSV (.csv)", "csv");
    assert!(csv.contains("Measurements") && csv.contains("slope"), "{csv}");
}

#[test]
fn a_small_value_is_exported_at_its_own_resolution() {
    let d = folder("small");
    let mut a = App::web("XY");
    a.mark_area((100.0, 100.0), (400.0, 250.0));
    a.tap(100.0, 250.0);
    a.say("0");
    a.tap(400.0, 250.0);
    a.say("10");
    a.say("0");
    a.tap(100.0, 100.0);
    a.say("0.01");
    a.calibrate();
    a.points_tool();
    a.tap(250.0, 200.0);
    let csv = exported(&mut a, &d, "CSV (.csv)", "csv");
    assert!(csv.contains("0.0033"), "{csv}");
    a.press("Export");
    a.tick(egui::accesskit::Role::CheckBox, "Full precision");
    a.key(Key::Escape);
    let csv = exported(&mut a, &d, "CSV (.csv)", "csv");
    assert!(csv.contains("0.00333"), "{csv}");
}

#[test]
fn all_series_stand_side_by_side_under_their_names() {
    let d = folder("series");
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.type_in("Series name", "Control");
    a.tap(250.0, 175.0);
    a.press("+ Add");
    a.type_in("Series name", "Treated");
    a.tap(400.0, 100.0);
    a.press("All series");
    let csv = exported(&mut a, &d, "CSV (.csv)", "csv");
    assert_eq!(csv.lines().next(), Some("#,Control X,Control Y,Treated X,Treated Y"));
    let doc: serde_json::Value = serde_json::from_str(&exported(&mut a, &d, "JSON (.json)", "json")).unwrap();
    assert_eq!(doc["series"][0]["name"], "Control");
    for (axis, v) in [("X", 5.0), ("Y", 5.0)] {
        close(doc["series"][0]["points"][0][axis].as_f64().unwrap(), v, 1e-5);
    }
}

#[test]
fn a_box_plot_and_a_bar_chart_are_exported_by_their_categories() {
    let d = folder("tuples");
    let mut a = App::web("Box Plot");
    a.calibrate_bars(4);
    for y in [385.0, 355.0, 325.0, 295.0, 265.0] {
        a.tap(300.0, y);
    }
    let csv = exported(&mut a, &d, "CSV (.csv)", "csv");
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], "Position,category,Whisker Lo,Q1,Median,Q3,Whisker Hi");
    assert_eq!(lines[1].split(',').nth(1), Some(""));
    for (got, want) in numbers(lines[1])[2..].iter().zip([0.5, 1.5, 2.5, 3.5, 4.5]) {
        close(*got, want, 0.005);
    }
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.pull((300.0, 400.0), (300.0, 250.0));
    let csv = exported(&mut a, &d, "CSV (.csv)", "csv");
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], "Position,category,Position min,Position max,Value");
    close(numbers(lines[1])[4], 5.0, 0.05);
}

#[test]
fn the_export_menu_says_what_an_export_leaves_out() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    a.press("Export");
    for t in ["figure image", "axis calibration", "ave a project"] {
        a.assert_says(t);
    }
    a.assert_silent("role");
}
