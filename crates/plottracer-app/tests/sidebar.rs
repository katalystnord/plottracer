//! The right sidebar driven as a user drives it, over the bundled figures with their published calibrations.

mod driver;

use egui::accesskit::Role;
use egui::{pos2, vec2, Key, Modifiers, Rect};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use plottracer_app::app::PlotTracerApp;
use plottracer_app::workspace::Workspace;
use plottracer_engine::tool_mode::ToolMode;
use serde_json::Value;
use std::path::PathBuf;

type App = Harness<'static, PlotTracerApp>;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn shot(h: &mut App, name: &str) {
    let out = repo().join("target/screenshots");
    std::fs::create_dir_all(&out).unwrap();
    // to look at: a graphics card in software can take too long over it
    if let Ok(picture) = h.render() {
        picture.save(out.join(format!("sidebar-{name}.png"))).unwrap();
    }
}

fn truth(sample: &str) -> Value {
    serde_json::from_slice(&std::fs::read(repo().join(format!("samples/{sample}.truth.json"))).unwrap()).unwrap()
}

fn px(v: &Value) -> (f64, f64) {
    (v["px"].as_f64().unwrap(), v["py"].as_f64().unwrap())
}

static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// One window at a time: the software renderer does not stand several.
fn alone() -> std::sync::MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The window with a bundled figure of this type, calibrated from its own published anchors.
fn figure(sample: &str, kind: &str) -> (App, Value) {
    let mut h: App = driver::on_gpu(Harness::builder().with_size(vec2(1440.0, 940.0)).with_step_dt(1.0 / 60.0)).build_eframe(|cc| PlotTracerApp::new(cc));
    let t = truth(sample);
    h.state_mut().open_path(&repo().join(format!("samples/{sample}.png")));
    h.run_steps(4);
    let w = &mut h.state_mut().w;
    w.change_type(kind);
    w.figure_captured = true;
    calibrate(w, &t["calibration"]["anchors"]);
    h.run_steps(4);
    (h, t)
}

fn calibrate(w: &mut Workspace, anchors: &Value) {
    w.common_origin = false;
    for (i, _) in (0..40).enumerate() {
        let Some(step) = w.session.get_current_step() else { break };
        let key = step.key.clone();
        let a = if !anchors[&key].is_null() { anchors[&key].clone() } else { anchors["outline"][i].clone() };
        if a.is_null() {
            break;
        }
        let (x, y) = px(&a);
        w.canvas_click(x, y);
        if !step.value_fields.is_empty() {
            let v = |k: &str| match &a[k] {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => String::new(),
            };
            w.value_inputs = step.value_fields.iter().map(|f| if f.key.to_lowercase().contains("name") || f.key.contains("label") { v("name") } else { v("value") }).collect();
            w.confirm_value();
        }
    }
    w.run_calibration();
    assert!(w.session.is_calibrated(), "{:?} at {:?}", w.session.get_calibration_error(), w.session.get_current_step().map(|s| s.key));
}

/// Pixel of a value between two anchors.
fn along(t: &Value, a: &str, b: &str, v: f64) -> (f64, f64) {
    let (a, b) = (&t["calibration"]["anchors"][a], &t["calibration"]["anchors"][b]);
    let k = (v - a["value"].as_f64().unwrap_or(0.0)) / (b["value"].as_f64().unwrap() - a["value"].as_f64().unwrap_or(0.0));
    let ((ax, ay), (bx, by)) = (px(a), px(b));
    (ax + k * (bx - ax), ay + k * (by - ay))
}

/// The middle of one category, in pixels along the axis.
fn category_x(t: &Value, i: usize) -> f64 {
    let c = &t["calibration"]["anchors"];
    let n = c["c2"]["value"].as_f64().unwrap();
    px(&c["c1"]).0 + (px(&c["c2"]).0 - px(&c["c1"]).0) * i as f64 / (n - 1.0)
}

fn click_points(h: &mut App, points: &[(f64, f64)]) {
    let w = &mut h.state_mut().w;
    w.mode = ToolMode::PlacePoint;
    for &(x, y) in points {
        w.canvas_click(x, y);
    }
    h.run_steps(3);
}

fn cell(h: &App, label: &str) -> Rect {
    h.get_by_role_and_label(Role::Cell, label).rect()
}

fn text(h: &App, label: &str) -> String {
    h.get_by_role_and_label(Role::Cell, label).accesskit_node().value().unwrap_or_default()
}

fn press(h: &mut App, at: egui::Pos2) {
    h.hover_at(at);
    h.step();
    h.drag_at(at);
    h.step();
    h.drop_at(at);
    h.run_steps(2);
}

fn click(h: &mut App, label: &str) {
    let at = cell(h, label).center();
    press(h, at);
    // far enough apart not to be one half of a double click
    h.run_steps(30);
}

fn edit(h: &mut App, label: &str, typed: &str, end: Key) {
    // a third press in quick succession would be a triple click
    h.run_steps(30);
    let at = cell(h, label).center();
    press(h, at);
    press(h, at);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(egui::Event::Text(typed.into()));
    h.run_steps(2);
    h.key_press(end);
    h.run_steps(3);
}

fn scatter() -> App {
    let (mut h, t) = figure("xy-stress-strain", "xy");
    let p: Vec<(f64, f64)> = [(0.2, 0.3), (0.4, 0.5), (0.6, 0.7)]
        .iter()
        .map(|(fx, fy)| {
            let a = &t["calibration"]["anchors"];
            let ((x1, y1), (x2, _), (_, y2)) = (px(&a["x1"]), px(&a["x2"]), px(&a["y2"]));
            (x1 + fx * (x2 - x1), y1 + fy * (y2 - y1))
        })
        .collect();
    click_points(&mut h, &p);
    h
}

#[test]
fn the_points_table_selects_edits_and_takes_an_edit_back() {
    let _one = alone();
    let mut h = scatter();
    shot(&mut h, "xy");
    let edge = h.get_by_role_and_label(Role::ComboBox, "Active series").rect().right();
    for r in [h.get_by_label("Series name").rect(), h.get_by_role_and_label(Role::Button, "All series").rect()] {
        assert!((r.right() - edge).abs() <= 2.0, "{r:?} ends at the panel's edge, {edge}");
    }
    click(&mut h, "Series 1 Y 2");
    assert_eq!(h.state().w.active_point, Some(1));

    let before = h.state().w.session.get_data_points()[1].clone();
    edit(&mut h, "Series 1 Y 2", "12.5", Key::Enter);
    let after = h.state().w.session.get_data_points()[1].clone();
    assert!((after.data.as_ref().unwrap()[1] - 12.5).abs() < 1e-9, "{after:?}");
    assert!(after.py != before.py && after.px == before.px, "the point moved, along its own axis");
    assert_eq!(text(&h, "Series 1 Y 2"), "[12.5]");
    h.get_by_label(" = user edited value");
    shot(&mut h, "xy-edited");

    // Escape leaves the reading, and so does something that is no number
    edit(&mut h, "Series 1 Y 1", "77", Key::Escape);
    edit(&mut h, "Series 1 Y 1", "abc", Key::Enter);
    assert!(!text(&h, "Series 1 Y 1").starts_with('['));
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    assert_eq!(h.state().w.session.get_data_points()[1].py, before.py, "one undo step for one edit");
    assert_eq!(h.state().w.session.get_data_points().len(), 3, "and no more than that one edit");
}

#[test]
fn opening_a_cell_moves_nothing_and_changes_nothing() {
    let _one = alone();
    let mut h = scatter();
    let undo = h.state().w.session.get_data_points();
    let other = cell(&h, "Series 1 Y 3");
    let at = cell(&h, "Series 1 X 2").center();
    press(&mut h, at);
    press(&mut h, at);
    shot(&mut h, "xy-editing");
    assert_eq!(cell(&h, "Series 1 Y 3"), other);
    h.key_press(Key::Enter);
    h.run_steps(3);
    let now = h.state().w.session.get_data_points();
    assert!(undo.iter().zip(&now).all(|(a, b)| a.data == b.data && a.px == b.px));
}

#[test]
fn a_series_is_named_colored_and_deleted_after_a_question() {
    let _one = alone();
    let mut h = scatter();
    let w = &mut h.state_mut().w;
    w.session.add_dataset(None);
    w.commit();
    h.run_steps(3);
    let rename = |h: &mut App, to: &str| {
        h.get_by_label("Series name").focus();
        h.run_steps(2);
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.event(egui::Event::Text(to.into()));
        h.run_steps(2);
    };
    rename(&mut h, "Series 1");
    shot(&mut h, "name-refused");
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().w.session.all_series()[1].name, "Series 2");
    assert!(h.query_by_label_contains("Kept the previous name.").is_some());
    rename(&mut h, "Fast cure");
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().w.session.all_series()[1].name, "Fast cure");
    assert!(h.query_by_label_contains("Kept the previous name.").is_none());

    h.get_by_role_and_label(Role::Button, "Series color").click();
    h.run_steps(3);
    shot(&mut h, "palette");
    h.get_by_role_and_label(Role::Button, "#d62728").click();
    h.run_steps(3);
    assert_eq!(h.state().w.session.get_dataset_infos()[1].color, [214.0, 39.0, 40.0]);
    h.key_press(Key::Escape);
    h.run_steps(3);

    // an empty series goes at once; one with points is asked about
    h.get_by_role_and_label(Role::Button, "Delete").click();
    h.run_steps(3);
    assert_eq!(h.state().w.session.get_dataset_infos().len(), 1);
    h.state_mut().w.session.add_dataset(None);
    h.state_mut().w.select_series(0);
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Delete").click();
    h.run_steps(3);
    assert_eq!(h.state().w.session.get_dataset_infos().len(), 2);
    h.get_by_label_contains("and its 3 points?");
    driver::say_yes(&mut h);
    h.run_steps(3);
    assert_eq!(h.state().w.session.get_dataset_infos().len(), 1);
}

#[test]
fn a_change_of_calibration_greys_the_table_until_it_is_read_again() {
    let _one = alone();
    let mut h = scatter();
    let w = &mut h.state_mut().w;
    let at = w.session.get_placed_points().get("x2").map(|p| (p.px, p.py)).unwrap();
    w.marker_dragged("x2", at.0 - 20.0, at.1);
    h.run_steps(3);
    assert!(h.state().w.session.shows_last_calibration());
    shot(&mut h, "greyed");
    let before = text(&h, "Series 1 Y 1");
    h.run_steps(30);
    let at = cell(&h, "Series 1 Y 1").center();
    press(&mut h, at);
    press(&mut h, at);
    assert!(h.state().sidebar_state.editing.is_none(), "no editor opens on a number that is being read again");
    edit(&mut h, "Series 1 Y 1", "5", Key::Enter);
    assert_eq!(text(&h, "Series 1 Y 1"), before);
}

#[test]
fn bars_stand_by_category_with_the_series_beside_each_other() {
    let _one = alone();
    let (mut h, t) = figure("bar-grouped-viability", "bar");
    shot(&mut h, "bar-empty");
    for s in 0..2 {
        if s == 1 {
            h.state_mut().w.session.add_dataset(None);
        }
        let points: Vec<(f64, f64)> = t["series"][s]["points"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .flat_map(|(i, p)| {
                let x = category_x(&t, i) + if s == 0 { -30.0 } else { 30.0 };
                let (top, base) = (along(&t, "p1", "p2", p["value"].as_f64().unwrap()).1, along(&t, "p1", "p2", 0.0).1);
                [(x - 20.0, base), (x + 20.0, top)]
            })
            .collect();
        click_points(&mut h, &points);
    }
    shot(&mut h, "bar");
    assert_eq!(text(&h, "Series 2 Value 4"), "58");
    assert_eq!(text(&h, "Series 1 Value 2"), "18");
    // the first press takes the other series, and picks its bar
    click(&mut h, "Series 1 Value 2");
    let w = &h.state().w;
    assert_eq!((w.session.get_active_dataset_index(), w.active_tuple()), (0, Some(1)));
    edit(&mut h, "Category 1", "Day 3", Key::Enter);
    assert_eq!(text(&h, "Category 1"), "Day 3");
    edit(&mut h, "Category 2", "Day 7", Key::Escape);
    assert_eq!(text(&h, "Category 2"), "-");
    h.run_steps(30);
    let at = cell(&h, "Series 1 Value 1").center();
    press(&mut h, at);
    press(&mut h, at);
    shot(&mut h, "bar-editing");
    h.key_press(Key::Escape);
    h.run_steps(30);
    edit(&mut h, "Series 1 Value 1", "10", Key::Enter);
    assert_eq!(text(&h, "Series 1 Value 1"), "[10]");
    h.get_by_role_and_label(Role::Button, "Delete bar 2").click();
    h.run_steps(3);
    assert_eq!(text(&h, "Series 1 Value 2"), "-");
    shot(&mut h, "bar-edited");
}

#[test]
fn a_bar_that_shares_a_category_is_shown_with_the_one_it_competes_with() {
    let _one = alone();
    let (mut h, t) = figure("bar-tensile-strength", "bar");
    let base = along(&t, "p1", "p2", 0.0).1;
    let n = t["calibration"]["anchors"]["c2"]["value"].as_f64().unwrap() as usize;
    let mut points = Vec::new();
    for i in (0..n).chain([1]) {
        let x = category_x(&t, i) + if points.len() >= 2 * n { 12.0 } else { 0.0 };
        points.extend([(x - 5.0, base), (x + 5.0, base - 100.0 - 10.0 * i as f64)]);
    }
    // one that starts well above the baseline
    points[0].1 = base - 40.0;
    click_points(&mut h, &points);
    shot(&mut h, "bar-conflict");
    h.get_by_label_contains("1 more bar falls in a category that already has one");
    h.get_by_label_contains("does not reach the baseline");
    h.get_by_role_and_label(Role::Button, &format!("Delete bar {}", n + 1)).click();
    h.run_steps(3);
    assert!(h.query_by_label_contains("already has one").is_none());
}

#[test]
fn a_box_plot_and_candles_have_their_own_columns() {
    let _one = alone();
    let (mut h, t) = figure("bar-box-plot-tensile-strength", "boxplot");
    let mut points = Vec::new();
    for i in 0..3 {
        for k in ["min", "q1", "median", "q3", "max"] {
            points.push((category_x(&t, i), along(&t, "p1", "p2", t["series"][0]["points"][i][k].as_f64().unwrap()).1));
        }
    }
    click_points(&mut h, &points);
    shot(&mut h, "boxplot");
    let (mut h, t) = figure("candlestick-trading-week", "candlestick");
    let mut points = Vec::new();
    for i in 0..3 {
        for k in ["open", "high", "low", "close"] {
            points.push((category_x(&t, i), along(&t, "p1", "p2", t["series"][0]["points"][i][k].as_f64().unwrap()).1));
        }
    }
    click_points(&mut h, &points);
    shot(&mut h, "candles");
    h.get_by_label_contains("read as");
    h.get_by_label("Swap which color rises").click();
    h.run_steps(3);
    assert!(h.state().w.session.candles_flipped());
}

#[test]
fn bins_and_slices_are_rows_that_can_be_picked_and_deleted() {
    let _one = alone();
    let (mut h, t) = figure("histogram-pore-size", "histogram");
    let a = |x: f64, y: f64| (along(&t, "x1", "x2", x).0, along(&t, "y1", "y2", y).1);
    let points: Vec<_> = t["series"][0]["points"].as_array().unwrap().iter().take(4).flat_map(|b| ["binStart", "binEnd"].map(|e| a(b[e].as_f64().unwrap(), b["value"].as_f64().unwrap()))).collect();
    click_points(&mut h, &points);
    shot(&mut h, "bins");
    assert_eq!(["Bin start 3", "Bin end 3", "Value 3"].map(|c| text(&h, c)), ["20", "30", "23"]);
    click(&mut h, "Value 3");
    assert_eq!(h.state().w.active_tuple(), Some(2));
    h.get_by_role_and_label(Role::Button, "Delete bin 3").click();
    h.run_steps(3);
    assert_eq!(h.state().w.session.get_dataset().tuples_snapshot().len(), 3);

    let (mut h, t) = figure("pie-exploded-market-share", "pie");
    click_points(&mut h, &[px(&t["calibration"]["slices"][0]["startEdge"]), px(&t["calibration"]["slices"][0]["endEdge"])]);
    h.get_by_role_and_label(Role::Button, "Exploded slice").click();
    h.run_steps(8);
    shot(&mut h, "pie-armed");
    let button = h.get_by_role_and_label(Role::Button, "Exploded slice - cancel").rect();
    let last = h.get_by_label_contains("goes back to").rect();
    assert!(last.bottom() + 12.0 < button.top(), "the steps stand clear of the button: {last:?} {button:?}");
    let s = &t["calibration"]["slices"][1];
    click_points(&mut h, &[px(&s["apex"]), px(&s["startEdge"]), px(&s["endEdge"])]);
    shot(&mut h, "pie");
    assert!(h.query_by_label("Exploded slice - cancel").is_none(), "it is over with the third click");
    let v: f64 = text(&h, "Value 2").parse().unwrap();
    assert!((v - 27.0).abs() < 0.2, "{v}");
    edit(&mut h, "Category 1", "PLA", Key::Enter);
    assert_eq!(text(&h, "Category 1"), "PLA");
}

#[test]
fn a_spider_fills_the_slot_that_is_pressed() {
    let _one = alone();
    let (mut h, t) = figure("spider-material-profile", "spider");
    let origin = px(&t["calibration"]["anchors"]["origin"]);
    let on = |i: usize, v: f64| {
        let s = &t["calibration"]["anchors"][&format!("spoke{i}")];
        let k = v / s["value"].as_f64().unwrap();
        (origin.0 + k * (px(s).0 - origin.0), origin.1 + k * (px(s).1 - origin.1))
    };
    click_points(&mut h, &[on(1, 92.0)]);
    click(&mut h, "Series 1 3");
    shot(&mut h, "spider");
    click_points(&mut h, &[on(3, 21.0)]);
    let v: f64 = text(&h, "Series 1 3").parse().unwrap();
    assert!((v - 21.0).abs() < 0.2, "{v}");
    // a press nearest another axis is recorded, and said
    click(&mut h, "Series 1 2");
    click_points(&mut h, &[on(3, 12.0)]);
    h.get_by_label_contains("px off the");
    shot(&mut h, "spider-off-axis");
}

#[test]
fn a_contour_line_has_a_level_and_can_be_joined() {
    let _one = alone();
    let (mut h, t) = figure("contour-potential-energy", "contour");
    let a = |p: &Value| (along(&t, "x1", "x2", p["x"].as_f64().unwrap()).0, along(&t, "y1", "y2", p["y"].as_f64().unwrap()).1);
    for s in 0..2 {
        if s == 1 {
            h.state_mut().w.session.add_dataset(None);
        }
        let p: Vec<_> = t["series"][s]["points"].as_array().unwrap().iter().step_by(8).take(6).map(a).collect();
        click_points(&mut h, &p);
    }
    let level = |h: &mut App, v: &str| {
        h.get_by_role_and_label(Role::TextInput, "Level").focus();
        h.run_steps(2);
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.event(egui::Event::Text(v.into()));
        h.run_steps(2);
        h.key_press(Key::Enter);
        h.run_steps(3);
    };
    level(&mut h, "high");
    shot(&mut h, "level-refused");
    assert!(h.state().w.session.get_contour_level(1).is_none());
    level(&mut h, "6");
    assert_eq!(h.state().w.session.get_contour_level(1).map(|l| l.value), Some(6.0));
    shot(&mut h, "contour");
    // the name in the heading picks the whole line
    h.get_by_role_and_label(Role::ColumnHeader, "Series 1").click();
    h.run_steps(3);
    let w = &h.state().w;
    assert_eq!((w.mode, w.session.get_active_dataset_index(), w.selected.len()), (ToolMode::Select, 0, 6));
    shot(&mut h, "contour-picked");
    h.get_by_role_and_label(Role::ComboBox, "Join with").click();
    h.run_steps(3);
    shot(&mut h, "join");
    h.get_by_role_and_label(Role::Button, "Series 2").click();
    h.run_steps(3);
    assert_eq!(h.state().w.session.get_dataset_infos().len(), 1);
}

#[test]
fn the_panel_is_resized_by_its_grip_and_remembers_it() {
    let _one = alone();
    let dir = repo().join("target/test-sidebar-config");
    let _ = std::fs::remove_dir_all(&dir);
    let mut h = scatter();
    h.state_mut().sidebar_state.use_config_dir(dir.clone());
    h.run_steps(2);
    let grip = h.get_by_label("Drag to resize the panel").rect();
    assert!((1440.0 - grip.center().x - 420.0).abs() <= 1.0);
    h.hover_at(grip.center());
    h.step();
    h.drag_at(grip.center());
    h.step();
    let to = pos2(1440.0 - 600.0, grip.center().y);
    h.hover_at(to);
    h.run_steps(2);
    h.drop_at(to);
    h.run_steps(3);
    assert!((1440.0 - h.get_by_label("Drag to resize the panel").rect().center().x - 600.0).abs() <= 1.0);
    shot(&mut h, "wide");
    let mut again = scatter();
    again.state_mut().sidebar_state.use_config_dir(dir);
    again.run_steps(2);
    assert!((1440.0 - again.get_by_label("Drag to resize the panel").rect().center().x - 600.0).abs() <= 1.0);
}

/// How long frames take, said as median and worst.
fn timed(what: &str, h: &mut App, frames: usize, mut before: impl FnMut(&mut App, usize)) {
    let mut each: Vec<f64> = (0..frames)
        .map(|i| {
            before(h, i);
            let started = std::time::Instant::now();
            h.step();
            started.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    each.sort_by(f64::total_cmp);
    println!("TIMED {what}: median {:.2} ms, worst {:.2} ms", each[frames / 2], each[frames - 1]);
}

#[test]
fn ten_thousand_rows_are_built_once_and_drawn_only_where_seen() {
    let _one = alone();
    let (mut h, _) = figure("xy-stress-strain", "xy");
    timed("no rows", &mut h, 60, |_, _| {});
    for i in 0..12_000 {
        h.state_mut().w.session.add_data_point(80.0 + (i % 780) as f64, 100.0 + (i / 780) as f64 * 20.0).unwrap();
    }
    h.run_steps(5);
    let built = h.state().sidebar_state.builds;
    timed("12000 rows, nothing changed", &mut h, 60, |_, _| {});
    assert_eq!(h.state().sidebar_state.builds, built, "nothing changed, so nothing was built");
    let w = &mut h.state_mut().w;
    let t = std::time::Instant::now();
    drop(plottracer_app::tables::build(w));
    let a = t.elapsed();
    drop(plottracer_app::tables::notes(w));
    println!("TIMED build {a:?}, build and notes {:?}", t.elapsed());
    timed("12000 rows, a point moved in every frame", &mut h, 30, |h, i| h.state_mut().w.session.update_data_point_pixel(5, 300.0 + i as f64, 300.0));
    let drawn = h.query_all_by_role(Role::Cell).count();
    assert!(drawn < 100, "{drawn} cells for the rows in view");
    // scrolled to its end, the last row is there
    let at = cell(&h, "Series 1 X 3").center();
    h.hover_at(at);
    timed("12000 rows, scrolling", &mut h, 60, |h, _| {
        h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -400.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
    });
    h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -1.0e7), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
    h.run_steps(60);
    assert!(!text(&h, "Series 1 X 12000").is_empty());
    shot(&mut h, "long");
}

#[test]
fn what_the_spline_made_is_italic_and_cannot_be_picked_or_typed_over() {
    let _one = alone();
    let mut h = scatter();
    h.state_mut().w.clear_points();
    for (x, y) in [(200.0, 500.0), (400.0, 300.0), (700.0, 250.0)] {
        h.state_mut().w.add_anchor(x, y);
    }
    h.run_steps(3);
    h.get_by_label_contains("derived by the spline between your guide points");
    let points = h.state().w.session.get_data_points();
    assert!(points.len() > 20);
    edit(&mut h, "Series 1 Y 3", "5", Key::Enter);
    assert_eq!(h.state().w.active_point, None);
    assert_eq!(h.state().w.session.get_data_points()[2].py, points[2].py);
    shot(&mut h, "derived");
}

#[test]
fn error_bars_stand_beside_the_reading_they_belong_to() {
    let _one = alone();
    let mut h = scatter();
    let p = h.state().w.session.get_data_points();
    let w = &mut h.state_mut().w;
    let refused = w.session.capture_error_cap(0, (p[1].px, p[1].py), (p[1].px, p[1].py - 40.0), "Series 1");
    assert_eq!(refused, None);
    w.commit();
    h.run_steps(3);
    shot(&mut h, "errors");
    let labels: Vec<String> = h.state().w.session.get_error_columns(0).iter().map(|c| c.label.clone()).collect();
    assert!(!labels.is_empty());
    let value: f64 = text(&h, &format!("Series 1 {} 2", labels[0])).parse().unwrap();
    assert!(value > 0.0);
    assert_eq!(text(&h, &format!("Series 1 {} 1", labels[0])), "", "a side that was not captured is blank, not 0");
}

#[test]
fn dates_read_as_dates_and_are_not_typed_over() {
    let _one = alone();
    let mut h: App = driver::on_gpu(Harness::builder().with_size(vec2(1440.0, 940.0)).with_step_dt(1.0 / 60.0)).build_eframe(|cc| PlotTracerApp::new(cc));
    h.state_mut().open_path(&repo().join("samples/xy-stress-strain.png"));
    h.run_steps(4);
    let w = &mut h.state_mut().w;
    w.figure_captured = true;
    calibrate(w, &serde_json::json!({
        "x1": { "px": 100, "py": 600, "value": "2020/01/01" }, "x2": { "px": 800, "py": 600, "value": "2020/12/31" },
        "y1": { "px": 100, "py": 600, "value": 0 }, "y2": { "px": 100, "py": 100, "value": 10 }
    }));
    click_points(&mut h, &[(100.0, 350.0)]);
    let shown = text(&h, "Series 1 X 1");
    assert!(shown.starts_with("2020") && text(&h, "Series 1 Y 1") == "5", "{shown}");
    edit(&mut h, "Series 1 X 1", "3", Key::Enter);
    assert_eq!(text(&h, "Series 1 X 1"), shown);
    shot(&mut h, "dates");
}

#[test]
fn a_stacked_segment_is_typed_as_its_height_and_the_ones_above_ride_up() {
    let _one = alone();
    let (mut h, t) = figure("bar-stacked-cost", "stacked");
    let mut base = 0.0;
    for s in 0..2 {
        if s == 1 {
            h.state_mut().w.session.add_dataset(None);
        }
        let v = t["series"][s]["points"][0]["value"].as_f64().unwrap();
        let x = category_x(&t, 0);
        click_points(&mut h, &[(x - 10.0, along(&t, "p1", "p2", base).1), (x + 10.0, along(&t, "p1", "p2", base + v).1)]);
        base += v;
    }
    shot(&mut h, "stacked");
    // 3.8: a number printed on a bar shows with every digit, until its height is typed
    assert!(h.state_mut().w.session.set_bar_value(0, 0, 77.125));
    h.run_steps(3);
    assert_eq!(text(&h, "Series 1 Value 1"), "77.125");
    let above = text(&h, "Series 2 Value 1");
    click(&mut h, "Series 1 Value 1");
    edit(&mut h, "Series 1 Value 1", "100", Key::Enter);
    assert_eq!(text(&h, "Series 1 Value 1"), "[100]");
    assert_eq!(text(&h, "Series 2 Value 1"), above, "it moved with its own height");
    click(&mut h, "Series 2 Value 1");
    edit(&mut h, "Series 2 Value 1", "50", Key::Enter);
    assert_eq!(text(&h, "Series 2 Value 1"), "[50]", "its height, not where its top stands");
}

#[test]
fn picked_points_move_to_another_line_and_scattered_ones_are_put_in_order() {
    let _one = alone();
    let mut h = scatter();
    let w = &mut h.state_mut().w;
    w.session.add_dataset(None);
    w.select_series(1);
    for x in [300.0, 320.0, 450.0, 600.0] {
        w.session.add_data_point(x, 200.0).unwrap();
    }
    // a new point slots in where it sits on the line, a moved one keeps its place in the row
    w.session.update_data_point_pixel(1, 700.0, 200.0);
    w.mode = ToolMode::PlacePoint;
    w.commit();
    h.run_steps(3);
    let order = |h: &App| h.state().w.session.get_data_points().iter().map(|p| p.px as i64).collect::<Vec<i64>>();
    assert_eq!(order(&h), [300, 700, 450, 600]);
    h.get_by_role_and_label(Role::Button, "Sort \u{219d} nearest").click();
    h.run_steps(3);
    assert_eq!(order(&h), [300, 450, 600, 700]);
    h.state_mut().w.mode = ToolMode::Select;
    h.run_steps(30);
    click(&mut h, "Series 2 X 2");
    assert_eq!(h.state().w.selected, vec![1]);
    h.get_by_role_and_label(Role::ComboBox, "Move selected points to").click();
    h.run_steps(3);
    shot(&mut h, "move");
    h.get_by_role_and_label(Role::Button, "Series 1").click();
    h.run_steps(3);
    let counts: Vec<usize> = h.state().w.session.get_dataset_infos().iter().map(|i| i.point_count).collect();
    assert_eq!(counts, [4, 3]);
}

#[test]
fn before_anything_is_read_the_table_says_how_to_start() {
    let _one = alone();
    for (sample, kind) in [("xy-stress-strain", "xy"), ("bar-grouped-viability", "bar"), ("histogram-pore-size", "histogram"), ("spider-material-profile", "spider"), ("heatmap-timecourse", "heatmap")] {
        let (h, _) = figure(sample, kind);
        assert!(h.query_all_by_label_contains("yet").next().is_some(), "{kind}");
    }
}
