//! Heatmaps whose color key is drawn in bands: each test is a case of docs/v3.2-banded-keys-cases.md.

mod driver;

use driver::App;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use plottracer_app::export_menu::Rendered;
use plottracer_engine::export_capability::ExportTarget;
use plottracer_engine::table_formats::TableFormat;
use plottracer_models::reader::ModelDirs;
use plottracer_models::Models;
use serde_json::Value;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/banded-keys")
}

fn said(name: &str) -> Value {
    serde_json::from_str::<Value>(&std::fs::read_to_string(fixtures().join("keys.json")).unwrap()).unwrap()[name].clone()
}

fn numbers(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect()
}

/// The figure open as a heatmap, its data area marked.
fn open(name: &str) -> (App, Value) {
    let t = said(name);
    let mut a = App::over("Heatmap", "heatmap-weld-temperature");
    a.0.state_mut().open_path(&fixtures().join(t["file"].as_str().unwrap()));
    a.0.run_steps(3);
    a.0.state_mut().w.capture_figure();
    a.0.run_steps(3);
    if a.w().config_id != "heatmap" {
        a.press("XY");
        a.press("Heatmap");
    }
    (a, t)
}

/// Every step of the walk, the key's two ends given the first and last of its printed numbers.
fn calibrated(name: &str) -> (App, Value) {
    let (mut a, t) = open(name);
    let (f, k, e) = (numbers(&t["axes"]), numbers(&t["key"]), numbers(&t["edges"]));
    a.mark((f[0], f[1]), (f[2], f[3]));
    let across = k[2] - k[0] > k[3] - k[1];
    let (low, high) = if across { ((k[0], (k[1] + k[3]) / 2.0), (k[2], (k[1] + k[3]) / 2.0)) } else { (((k[0] + k[2]) / 2.0, k[3]), ((k[0] + k[2]) / 2.0, k[1])) };
    while let Some(s) = a.w().session.get_current_step() {
        let last = |v: f64| v.to_string();
        let (at, values): ((f64, f64), Vec<String>) = match s.key.as_str() {
            "x1" => ((f[0], f[3]), vec!["0".into()]),
            "x2" => ((f[2], f[3]), vec!["6".into(), "6".into()]),
            "y1" => ((f[0], f[3]), vec!["0".into()]),
            "y2" => ((f[0], f[1]), vec!["40".into(), "4".into()]),
            "k1" => {
                a.drag((k[0] + 1.0, k[1] + 1.0), (k[2] - 1.0, k[3] - 1.0));
                continue;
            }
            "kv1" => (low, vec![last(e[0])]),
            _ => (high, vec![last(e[e.len() - 1])]),
        };
        a.step(&s.key, at, &values.iter().map(String::as_str).collect::<Vec<_>>());
    }
    a.calibrate();
    (a, t)
}

/// Every cell's range is the figure's. `within` is a part of the key's reach; 0 for exactly what is printed.
fn cells_are(a: &App, t: &Value, within: f64) {
    let e = numbers(&t["edges"]);
    let reach = e[e.len() - 1] - e[0];
    assert_eq!(a.w().heatmap.cells.len(), 24);
    for c in &a.w().heatmap.cells {
        let band = t["band"][c.row][c.col].as_u64().unwrap() as usize;
        let (lo, hi) = c.range.unwrap_or_else(|| panic!("C{} R{}: {c:?}", c.col + 1, c.row + 1));
        assert!((lo - e[band]).abs() <= within * reach && (hi - e[band + 1]).abs() <= within * reach, "C{} R{}: {lo} to {hi}, drawn as {} to {}", c.col + 1, c.row + 1, e[band], e[band + 1]);
        assert_eq!(c.value, None);
    }
}

fn type_edge(a: &mut App, i: usize, text: &str) {
    let at = a.0.get_by_label(&format!("Edge {i} of the key")).rect().center();
    a.press_at(at, 2);
    a.0.key_press_modifiers(Modifiers::COMMAND, Key::A);
    a.0.event(egui::Event::Text(text.into()));
    a.0.run_steps(2);
    a.0.key_press(Key::Enter);
    a.0.run_steps(3);
}

fn undo(a: &mut App) {
    a.0.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    a.0.run_steps(3);
}

#[test]
fn a_cell_is_the_range_of_its_band() {
    for name in ["even", "soft", "across", "lines"] {
        let (mut a, t) = calibrated(name);
        let n = numbers(&t["edges"]).len();
        assert_eq!(a.w().key_edges().len(), n, "{name}");
        a.shot(&format!("bands-{name}-card"));
        assert!(a.has("Key bands") && a.has(&format!("{}, with edges at", n - 1)));
        a.press("Read cells");
        cells_are(&a, &t, 0.01);
        a.shot(&format!("bands-{name}-cells"));
    }
}

#[test]
fn an_edge_typed_as_it_is_printed_changes_the_cells_beside_it() {
    let (mut a, t) = calibrated("unequal");
    a.press("Read cells");
    a.0.state_mut().w.calib_expanded = true;
    a.0.run_steps(2);
    let e = numbers(&t["edges"]);
    for (i, v) in e.iter().enumerate().skip(1).take(3) {
        type_edge(&mut a, i + 1, &v.to_string());
        assert_eq!(a.w().heatmap.edge_error, None);
    }
    a.shot("bands-unequal-typed");
    cells_are(&a, &t, 0.004);
    // out of order: said, and nothing changes
    type_edge(&mut a, 3, "30");
    assert!(a.has("this one is between 1 and 20"), "{:?}", a.w().heatmap.edge_error);
    cells_are(&a, &t, 0.004);
    undo(&mut a);
    assert_eq!(a.w().typed_key_edges().len(), 2);
}

#[test]
fn a_value_typed_for_a_cell_takes_the_band_that_holds_it() {
    let (mut a, _) = calibrated("even");
    a.press("Read cells");
    let type_cell = |a: &mut App, text: &str| {
        let w = &mut a.0.state_mut().w;
        w.begin_cell_edit(2, 1, plottracer_app::heatmap::Place::Matrix);
        w.heatmap.editing.as_mut().unwrap().text = text.into();
        w.commit_cell_edit();
        a.0.run_steps(3);
    };
    type_cell(&mut a, "33");
    let range = a.w().cell(2, 1).unwrap().range.unwrap();
    assert!((range.0 - 30.0).abs() < 0.5 && (range.1 - 40.0).abs() < 0.5, "{range:?}");
    a.shot("bands-cell-typed");
    let shown = format!("[{} to {}]", a.w().edge_text(range.0), a.w().edge_text(range.1));
    assert_eq!(a.w().cell(2, 1).unwrap().source.as_str(), "user");
    assert!(a.has(&shown), "{shown}");
    type_cell(&mut a, "70");
    assert!(a.w().heatmap.value_error.as_ref().unwrap().contains("no band that holds that value"));
}

#[test]
fn the_export_holds_both_ends_of_every_cell_and_the_edges_of_the_key() {
    let (mut a, t) = calibrated("even");
    for (i, v) in numbers(&t["edges"]).iter().enumerate() {
        type_edge(&mut a, i + 1, &v.to_string());
    }
    a.press("Read cells");
    let mut text = |target| match a.0.state_mut().w.render_export(target, false, false).unwrap() {
        Rendered::Text(t) => t,
        _ => panic!("no text"),
    };
    let csv = text(ExportTarget::Table(TableFormat::Csv));
    for s in ["value from,value to,value source", "Matrix (value from", "Matrix (value to", "Color key (edges of its bands)", "0,10,20,30,40,50"] {
        assert!(csv.contains(s), "{s} in\n{csv}");
    }
    let json: Value = serde_json::from_str(&text(ExportTarget::Json)).unwrap();
    assert_eq!(numbers(&json["colourKey"]["bandEdges"]), numbers(&t["edges"]));
    let c = &json["cells"][0];
    let band = t["band"][0][0].as_u64().unwrap() as f64;
    assert_eq!((c["value"].is_null(), c["valueFrom"].as_f64(), c["valueTo"].as_f64()), (true, Some(band * 10.0), Some(band * 10.0 + 10.0)));
    assert_eq!(json["matrix"]["valuesTo"][0][0].as_f64(), Some(band * 10.0 + 10.0));
}

#[test]
fn the_typed_edges_are_in_the_project() {
    let (mut a, t) = calibrated("unequal");
    for (i, v) in numbers(&t["edges"]).iter().enumerate() {
        type_edge(&mut a, i + 1, &v.to_string());
    }
    a.press("Read cells");
    let at = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("banded.plottracer");
    let bytes = a.w().project_to_save().unwrap().bytes().unwrap();
    std::fs::write(&at, bytes).unwrap();
    let mut b = App::over("XY", "xy-stress-strain");
    b.0.state_mut().open_path(&at);
    b.0.run_steps(4);
    cells_are(&b, &t, 0.0);
}

/// One press on each figure, and the cells are what is printed at the key, to the digit where it was found: equal bands or not.
#[test]
fn automatic_axis_detection_reads_the_key_s_bands_and_their_numbers() {
    for name in ["even", "soft", "unequal", "steps", "across", "lines"] {
        let (mut a, t) = open(name);
        a.0.state_mut().use_models(Models::new(ModelDirs::find(), None));
        a.press("Automatic axis detection");
        let start = Instant::now();
        while a.0.state().auto_axes.busy() {
            assert!(start.elapsed() < Duration::from_secs(120));
            std::thread::sleep(Duration::from_millis(20));
            a.0.step();
        }
        a.0.run_steps(3);
        a.shot(&format!("bands-{name}-auto"));
        assert_eq!(a.w().calib.refusal, None, "{name}");
        a.calibrate();
        a.press("Read cells");
        // the detector misses three of the numbers under this one, so the key's two ticks give those edges
        cells_are(&a, &t, if name == "across" { 0.006 } else { 0.0 });
    }
}

/// The edges typed for a key are places along it, counted from its left or its top: a turn or a flip of the picture moves them.
#[test]
fn the_typed_edges_of_a_key_turn_with_the_picture() {
    use plottracer_engine::image_edit::ImageEditOp::{FlipH, FlipV, RotateCcw, RotateCw};
    for op in [RotateCw, RotateCcw, FlipV, FlipH] {
        let (mut a, t) = calibrated("unequal");
        for (i, v) in numbers(&t["edges"]).iter().enumerate() {
            type_edge(&mut a, i + 1, &v.to_string());
        }
        a.press("Read cells");
        let w = &mut a.0.state_mut().w;
        w.begin_cell_edit(2, 1, plottracer_app::heatmap::Place::Matrix);
        w.heatmap.editing.as_mut().unwrap().text = "50".into();
        w.commit_cell_edit();
        a.0.run_steps(3);
        assert_eq!(a.w().cell(2, 1).unwrap().range, Some((20.0, 100.0)));
        a.0.state_mut().w.edit_image(op);
        a.0.run_steps(3);
        assert_eq!(a.w().cell(2, 1).unwrap().range, Some((20.0, 100.0)), "{op:?}");
        for c in a.w().heatmap.cells.iter().filter(|c| (c.col, c.row) != (2, 1)) {
            let band = t["band"][c.row][c.col].as_u64().unwrap() as usize;
            let e = numbers(&t["edges"]);
            assert_eq!(c.range, Some((e[band], e[band + 1])), "{op:?} C{} R{}", c.col + 1, c.row + 1);
        }
    }
}
