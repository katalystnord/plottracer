//! Figures that are drawn (a PDF's own lines): the readers take the drawing in place of the pixels, and say so. The
//! figures, the presses and the sentences are those of `ui/__tests__/workspace.e2e.test.ts` (V12 to V28, E1, E2 and
//! Auto-extract on a line chart).

use plottracer_app::extraction::{FigureDrawing, RunKind};
use plottracer_app::raster::Raster;
use plottracer_app::workspace::Workspace;
use plottracer_engine::canvas_click_route::EyedropperTarget;
use plottracer_engine::data_area::DataArea;
use plottracer_engine::drawing_placement::{place_drawing, place_text_items, Placement};
use plottracer_engine::tool_mode::ToolMode;
use plottracer_pdf::PdfFile;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;

fn file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../engine/__tests__/fixtures/vector").join(name)
}

fn truth(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(file(&format!("{name}.truth.json"))).unwrap()).unwrap()
}

/// The page is drawn at six pixels a point, y down.
fn img(p: &Value) -> (f64, f64) {
    (p[0].as_f64().unwrap() * 6.0, (216.0 - p[1].as_f64().unwrap()) * 6.0)
}

fn line(t: &Value, i: usize) -> &Vec<Value> {
    t["lines"][i]["points"].as_array().unwrap()
}

/// Opened, captured and calibrated 0 to 10 on both axes of the plot box.
fn drawn(name: &str) -> (Workspace, Value) {
    let t = truth(name);
    let pdf = PdfFile::open(std::fs::read(file(&format!("{name}.pdf"))).unwrap()).unwrap();
    let (pic, page) = (pdf.picture(1).unwrap(), pdf.read(1, &|| false).unwrap());
    let place = Placement { page_transform: Some(pic.page_transform), edits: Vec::new() };
    let boxes: Vec<_> = page.text.iter().map(|t| t.r#box).collect();
    let mut w = Workspace::default();
    w.change_type("xy");
    w.open_image(Arc::new(Raster { rgba: pic.rgba, width: pic.width, height: pic.height }), format!("{name}.pdf"));
    w.canvas_size = (1600.0, 1200.0);
    w.fit();
    w.capture_figure();
    w.extraction.inputs.drawing = Some(Arc::new(FigureDrawing { placed: place_drawing(&place, &page.drawing, &boxes).unwrap(), text: place_text_items(&place, &page.text) }));
    let b = &t["box"];
    let at = |i: usize, j: usize| img(&Value::from(vec![b[i].clone(), b[j].clone()]));
    let (o, xr, yt) = (at(0, 1), at(2, 1), at(0, 3));
    w.session.set_data_area(DataArea { x: yt.0, y: yt.1, width: xr.0 - yt.0, height: xr.1 - yt.1 });
    for (p, values) in [(o, &["0"][..]), (xr, &["10", "0"]), (yt, &["10"])] {
        w.canvas_click(p.0, p.1);
        for v in values {
            w.value_inputs[0] = v.to_string();
            w.confirm_value();
        }
    }
    w.run_calibration();
    assert!(w.session.is_calibrated(), "{:?}", w.session.get_calibration_error());
    w.mode = ToolMode::FindLines;
    (w, t)
}

fn pick(w: &mut Workspace, p: (f64, f64)) {
    w.pick_trace_color(EyedropperTarget::Trace, p.0, p.1);
}

fn find(w: &mut Workspace) -> String {
    w.run_now(RunKind::FindLines);
    w.extraction.said.summary.clone().unwrap()
}

fn trace(w: &mut Workspace) -> String {
    w.mode = ToolMode::ColorTrace;
    w.run_now(RunKind::Trace);
    w.extraction.said.info.clone().unwrap()
}

fn places(w: &Workspace) -> String {
    w.extraction.places.iter().map(|p| w.place_text(p)).collect::<Vec<_>>().join("\n")
}

fn list(w: &Workspace) -> Vec<String> {
    w.session.get_dataset_infos().iter().map(|d| format!("{} ({})", d.name, d.point_count)).collect()
}

fn auto_extract(w: &mut Workspace, t: &Value) -> Vec<String> {
    let l: Vec<f64> = (0..4).map(|i| t["legend_box"][i].as_f64().unwrap()).collect();
    let (a, b) = (((l[0] - 3.0) * 6.0, (216.0 - l[3] - 3.0) * 6.0), ((l[2] + 3.0) * 6.0, (216.0 - l[1] + 3.0) * 6.0));
    w.mark_legend(DataArea { x: a.0, y: a.1, width: b.0 - a.0, height: b.1 - a.1 });
    w.run_now(RunKind::AutoExtract);
    w.extraction.said.auto.clone().unwrap_or_else(|| panic!("{:?}", w.calib.refusal))
}

#[test]
fn find_lines_reads_the_drawing_and_says_so() {
    let (mut w, t) = drawn("lines-cross");
    let on = img(&line(&t, 0)[line(&t, 0).len() * 3 / 10]);
    pick(&mut w, on);
    let said = find(&mut w);
    assert!(said.starts_with("Read from the figure\u{2019}s drawing: 3 lines found, 0 gaps bridged"), "{said}");
    assert_eq!(w.session.series_count(), 3);
    w.undo();
    w.pick_trace_color(EyedropperTarget::FindOne, on.0, on.1);
    w.run_now(RunKind::FindOne([on.0, on.1]));
    let said = w.extraction.said.summary.clone().unwrap();
    assert!(said.starts_with("Read from the figure\u{2019}s drawing: Found the line you clicked"), "{said}");
    assert_eq!(list(&w).len(), 1);
    assert!(list(&w)[0].ends_with("(80)"), "{:?}", list(&w));
}

#[test]
fn a_drawn_line_with_markers_on_it_is_listed_and_can_be_kept_as_them() {
    let (mut w, t) = drawn("lines-smoothed");
    pick(&mut w, img(&line(&t, 0)[25]));
    let said = find(&mut w);
    assert!(said.starts_with("Read from the figure\u{2019}s drawing: 1 line found") && said.contains("1 place to check"), "{said}");
    assert_eq!(places(&w), "Series 1 has 6 markers drawn on it, which often are the measured data.");
    // as the drawing says them, to the pixel fraction
    let (id, at) = (w.extraction.places[0].id, w.extraction.places[0].markers.clone());
    w.keep_only_markers(id);
    let kept: Vec<[f64; 2]> = w.session.get_line_points(0).unwrap().iter().map(|p| [p.x, p.y]).collect();
    assert_eq!(kept, at);
    w.undo();
    assert_eq!(w.session.get_line_points(0).unwrap().len(), 101);
}

#[test]
fn colour_trace_places_one_point_for_each_drawn_marker() {
    let (mut w, t) = drawn("markers-scatter");
    pick(&mut w, img(&line(&t, 0)[12]));
    assert_eq!(trace(&mut w), "Read from the figure\u{2019}s drawing: placed 26 points (one per marker).");
}

#[test]
fn drawn_error_bars_are_never_read_as_data_and_are_said_to_be_there() {
    let (mut w, t) = drawn("lines-errorbars");
    let (a, b) = (img(&line(&t, 0)[0]), img(&line(&t, 0)[1]));
    pick(&mut w, ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0));
    let said = find(&mut w);
    assert!(said.starts_with("Read from the figure\u{2019}s drawing: 2 lines found"), "{said}");
    let bars = "6 error bars in this colour are not read: they are not data. To capture them, use Error bars (add to a traced series).";
    assert!(places(&w).contains(bars), "{}", places(&w));
    w.undo();
    pick(&mut w, a);
    assert_eq!(trace(&mut w), format!("Read from the figure\u{2019}s drawing: placed 6 points (one per marker). {bars}"));
}

#[test]
fn a_series_drawn_twice_is_listed_as_lines_lying_on_each_other() {
    let (mut w, t) = drawn("lines-doubled");
    pick(&mut w, img(&line(&t, 2)[line(&t, 2).len() * 4 / 10]));
    let said = find(&mut w);
    assert!(said.starts_with("Read from the figure\u{2019}s drawing: 3 lines found") && said.contains("1 place to check"), "{said}");
    assert!(places(&w).starts_with("These lines lie on top of each other (Series ") && places(&w).contains("): the figure draws both"), "{}", places(&w));
}

#[test]
fn auto_extract_on_two_colors_names_each_and_goes_back_in_one_undo() {
    let (mut w, t) = drawn("lines-legend-colour");
    let said = auto_extract(&mut w, &t);
    assert_eq!(said[..2], ["Control: 1 line, 80 points", "Treated: 1 line, 80 points"]);
    assert_eq!(said.len(), 3);
    assert!(said[2].ends_with("Undo takes the whole read back."), "{said:?}");
    assert_eq!(list(&w), ["Control (80)", "Treated (80)"]);
    w.undo();
    assert_eq!(list(&w), ["Series 1 (0)"]);
    w.redo();
    w.run_now(RunKind::AutoExtract);
    assert_eq!(list(&w), ["Control (80)", "Treated (80)"]);
}

#[test]
fn auto_extract_on_two_solid_series_in_one_ink_reads_the_color_once() {
    let (mut w, t) = drawn("lines-legend");
    let said = auto_extract(&mut w, &t);
    assert_eq!(said[..2], ["series 1: 2 lines, 160 points", "series 2: not read, see Places to check"]);
    assert!(places(&w).contains("series 2: the same colour and the same line style as series 1, so neither can tell them apart"), "{}", places(&w));
    let read = |w: &Workspace| list(w).into_iter().filter(|n| n.ends_with("(80)")).collect::<Vec<_>>();
    assert_eq!(read(&w), ["series 1 (80)", "series 1 2 (80)"]);
    let once = list(&w);
    w.run_now(RunKind::AutoExtract);
    assert_eq!(list(&w), once, "the same two series, never a third");
}

#[test]
fn auto_extract_replaces_the_lines_found_before_it() {
    let (mut w, t) = drawn("lines-legend");
    pick(&mut w, img(&line(&t, 0)[line(&t, 0).len() / 2]));
    let said = find(&mut w);
    assert!(said.contains("4 lines found"), "{said}");
    auto_extract(&mut w, &t);
    assert_eq!(list(&w).into_iter().filter(|n| n.ends_with("(80)")).collect::<Vec<_>>(), ["series 1 (80)", "series 1 2 (80)"]);
}
