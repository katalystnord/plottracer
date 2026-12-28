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

fn names(a: &App) -> Vec<(String, usize)> {
    a.w().session.get_dataset_infos().iter().map(|d| (d.name.clone(), d.point_count)).collect()
}

/// Case 15: they are recorded, in a series beside the boxes, and the table shows all of a category's.
#[test]
fn the_points_beyond_the_whiskers_are_a_series_of_their_own() {
    let mut a = figure("Box Plot", "bar-box-plot-lap-shear", ((68.0, 39.0), (885.0, 660.0)));
    a.press("Auto-extract all series");
    wait(&mut a);
    a.shot("boxes-outliers");
    let want = [("Series 1", 20), ("Series 1 outliers", 3), ("Series 2", 20), ("Series 2 outliers", 2)].map(|(n, c)| (n.to_string(), c));
    assert_eq!(names(&a), want, "{:?}", a.w().extraction.said.auto);
    let table = a.w().session.get_bar_category_table();
    assert!(table.crowded.is_empty());
    let urethane = &table.columns[1].outliers[2];
    assert_eq!(urethane.len(), 2);
    close(urethane[0], 25.0, 0.2);
    close(urethane[1], 26.2, 0.2);
    // read again, nothing doubles, and one name goes with the other
    a.press("Auto-extract all series");
    wait(&mut a);
    assert_eq!(names(&a), want);
    a.0.state_mut().w.session.rename_dataset(0, "Dry");
    assert_eq!(names(&a)[1].0, "Dry outliers");
}

/// Case 14: a project keeps them as what they are.
#[test]
fn a_project_keeps_the_outliers_of_each_series() {
    use plottracer_app::app::PlotTracerApp;
    let mut a = figure("Box Plot", "bar-box-plot-lap-shear", ((68.0, 39.0), (885.0, 660.0)));
    a.press("Auto-extract all series");
    wait(&mut a);
    let before = names(&a);
    let f = std::env::temp_dir().join(format!("plottracer-boxes-{}.zip", std::process::id()));
    std::fs::write(&f, a.w().project_to_save().unwrap().bytes().unwrap()).unwrap();
    let mut b = PlotTracerApp::default();
    b.open_path(&f);
    let _ = std::fs::remove_file(&f);
    let after: Vec<_> = b.w.session.get_dataset_infos().iter().map(|d| (d.name.clone(), d.point_count)).collect();
    assert_eq!(after, before);
    assert!(b.w.session.holds_outliers(1) && b.w.notice.is_none(), "{:?}", b.w.notice);
    // and one press takes the whole read back
    a.0.key_press_modifiers(egui::Modifiers::COMMAND, Key::Z);
    a.0.run_steps(3);
    assert_eq!(names(&a).iter().map(|n| n.1).sum::<usize>(), 0);
}

/// Case 16: by hand, with a button that says where to go and one that leads back.
#[test]
fn outliers_are_placed_by_hand_any_number_to_a_category() {
    let mut a = figure("Box Plot", "bar-box-plot-lap-shear", ((68.0, 39.0), (885.0, 660.0)));
    a.press("Place outliers");
    a.0.run_steps(2);
    for y in [299.0, 315.0] {
        a.click(542.0, y);
    }
    assert_eq!(names(&a), [("Series 1".to_string(), 0), ("Series 1 outliers".to_string(), 2)]);
    a.shot("boxes-outliers-by-hand");
    let said = a.w().session.capture_progress().text.unwrap();
    assert!(said.contains("an outlier - any number to a category"), "{said}");
    a.press("Place points");
    a.0.run_steps(2);
    assert_eq!(a.w().session.get_active_dataset_index(), 0);
}
