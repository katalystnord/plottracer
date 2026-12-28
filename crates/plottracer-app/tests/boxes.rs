//! Box plots and candlesticks read by the program, driven as a user drives it: cases of docs/v3.5-boxes-cases.md.

mod driver;

use driver::{close, truth, App};
use egui::Key;
use plottracer_app::extraction::RunKind;

fn figure(kind: &str, name: &str, area: ((f64, f64), (f64, f64))) -> App {
    let mut a = App::over(kind, name);
    a.mark(area.0, area.1);
    a.walk_anchors(&truth(name));
    if !a.w().session.is_calibrated() {
        a.calibrate();
    }
    a.0.key_press(Key::Num4);
    a.0.run_steps(3);
    a
}

fn wait(a: &mut App) {
    for _ in 0..3000 {
        if !a.w().extraction.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        a.0.step();
    }
    a.0.run_steps(3);
}

/// Every row of the only series, against the truth's.
fn agrees(a: &App, name: &str, keys: &[&str], off: f64) {
    let w = a.w();
    let rows = w.session.get_tuple_rows(Some(0));
    let t = truth(name);
    let want = t["series"][0]["points"].as_array().unwrap();
    assert_eq!(rows.len(), want.len(), "{:?}", w.extraction.said.auto);
    for (row, want) in rows.iter().zip(want) {
        let v: Vec<f64> = row.points.iter().map(|p| p.as_ref().and_then(|p| p.data.as_ref()?.first().copied()).expect("a mark")).collect();
        for (got, k) in v.iter().zip(keys) {
            close(*got, want[*k].as_f64().unwrap(), off);
        }
    }
}

#[test]
fn auto_extract_records_every_box_by_its_five_marks() {
    let name = "bar-box-plot-tensile-strength";
    let mut a = figure("Box Plot", name, ((78.0, 39.0), (885.0, 660.0)));
    a.press("Auto-extract all series");
    wait(&mut a);
    a.shot("boxes-auto");
    agrees(&a, name, &["min", "q1", "median", "q3", "max"], 1.0);
}

#[test]
fn auto_extract_records_every_candle_in_one_series_with_its_direction() {
    let name = "candlestick-trading-week";
    let mut a = figure("Candlestick", name, ((68.0, 39.0), (885.0, 602.0)));
    a.press("Auto-extract all series");
    wait(&mut a);
    a.shot("candles-auto");
    assert_eq!(a.w().session.get_dataset_infos().iter().filter(|d| d.point_count > 0).count(), 1);
    agrees(&a, name, &["low", "open", "close", "high"], 0.15);
}

#[test]
fn color_trace_reads_the_boxes_of_one_color() {
    let name = "bar-box-plot-tensile-strength";
    let mut a = figure("Box Plot", name, ((78.0, 39.0), (885.0, 660.0)));
    let trace = |a: &mut App, color: &str| {
        let w = &mut a.0.state_mut().w;
        w.type_color(color.into());
        w.run_now(RunKind::Trace);
        w.extraction.said.info.clone().unwrap_or_default()
    };
    let said = trace(&mut a, "#00ff00");
    assert!(said.contains("No box of this color"), "{said}");
    let said = trace(&mut a, "#d5dfeb");
    assert!(said.contains("Placed 5 boxes"), "{said}");
    agrees(&a, name, &["min", "q1", "median", "q3", "max"], 1.0);
    // the same again adds nothing
    trace(&mut a, "#d5dfeb");
    agrees(&a, name, &["min", "q1", "median", "q3", "max"], 1.0);
}
