//! Today's cases for the box plot, polar, ternary, map and circular chart recorder axes.
mod driver;
mod web;
use driver::*;
use egui::accesskit::Role;
use egui::Key;

const BOX: [f32; 5] = [385.0, 355.0, 325.0, 295.0, 265.0];

fn glyphs(a: &App) -> usize {
    a.w().session.get_box_plot_glyphs().iter().filter(|g| !g.is_empty()).count()
}

#[test]
fn five_clicks_file_one_box_and_the_next_click_starts_another() {
    let mut a = App::web("Box Plot");
    a.calibrate_bars(4);
    a.assert_says("Whisker Lo");
    a.assert_says("new box");
    for (i, next) in ["Q1", "Median", "Q3", "Whisker Hi", "Whisker Lo"].into_iter().enumerate() {
        a.tap(300.0, BOX[i]);
        a.assert_says(next);
        a.assert_says(if i < 4 { "box 1" } else { "new box" });
        assert_eq!(glyphs(&a), usize::from(i == 4));
    }
    let heads = a.heads();
    for h in ["Whisker Lo", "Q1", "Median", "Q3", "Whisker Hi"] {
        assert!(heads.iter().any(|t| t == h), "{h}: {heads:?}");
    }
    assert_eq!(a.rows(), 4);
    assert_eq!(a.cells(2)[1..], ["0.5", "1.5", "2.5", "3.5", "4.5"]);
    a.key(Key::Delete);
    assert_eq!(glyphs(&a), 0, "a box with a mark missing is not drawn");
}

#[test]
fn del_walks_the_box_back_a_mark() {
    let mut a = App::web("Box Plot");
    a.calibrate_bars(4);
    a.tap(300.0, 385.0);
    a.tap(300.0, 355.0);
    a.assert_says("Median");
    a.key(Key::Delete);
    a.assert_says("Q1");
    a.assert_says("box 1");
    let t = a.text();
    assert!(t.contains("0.5") && !t.contains("1.5"), "{t}");
}

#[test]
fn a_box_is_named_in_its_row_and_keeps_the_name() {
    let mut a = App::web("Box Plot");
    a.calibrate_bars(4);
    a.tap(300.0, 385.0);
    assert_eq!(a.sheet().cell(2, 1).text, "-");
    a.type_cell("Category", 2, "Sample A");
    for y in &BOX[1..] {
        a.tap(300.0, *y);
    }
    assert_eq!((0..4).map(|r| a.sheet().cell(r, 1).text.clone()).collect::<Vec<_>>(), ["-", "-", "Sample A", "-"]);
}

#[test]
fn a_whole_box_is_deleted_by_its_cross_and_undo_brings_it_back() {
    let mut a = App::web("Box Plot");
    a.calibrate_bars(4);
    for x in [300.0, 500.0] {
        for y in BOX {
            a.tap(x, y);
        }
    }
    assert_eq!(glyphs(&a), 2);
    a.wheel_sideways("Median");
    a.press("Delete box 1");
    assert_eq!((glyphs(&a), a.rows()), (1, 4));
    a.undo();
    assert_eq!(glyphs(&a), 2);
}

#[test]
fn polar_reads_r_and_theta_and_follows_a_moved_handle() {
    let mut a = App::web("Polar");
    a.mark_area((90.0, 120.0), (720.0, 480.0));
    a.assert_says("1/3 - Origin");
    a.tap(100.0, 300.0);
    a.assert_says("2/3 - P1");
    a.tap(400.0, 300.0);
    a.say_all(&["10", "0"]);
    a.assert_says("3/3 - P2");
    a.tap(700.0, 300.0);
    a.say("20");
    a.calibrate();
    a.points_tool();
    a.tap(600.0, 300.0);
    a.assert_row(0, &[16.667, 0.0]);
    a.press("Calibrate");
    a.pull((700.0, 300.0), (1300.0, 300.0));
    a.assert_says("Not calibrated");
    a.calibrate();
    a.assert_row(0, &[12.222, 0.0]);
}

#[test]
fn a_tilted_polar_figure_is_read_from_its_own_shape() {
    let mut a = App::web("Polar");
    assert_eq!(a.count(Role::RadioButton, "Clockwise"), 1);
    a.tick(Role::RadioButton, "Tilted or squashed");
    assert_eq!(a.count(Role::RadioButton, "Clockwise"), 0, "the frame measures the direction");
    a.mark_area((90.0, 120.0), (720.0, 480.0));
    a.tap(300.0, 300.0);
    a.say("0");
    a.tap(400.0, 300.0);
    a.say_all(&["6", "0"]);
    a.tap(300.0, 150.0);
    a.say_all(&["12", "90"]);
    a.calibrate();
    a.points_tool();
    a.tap(350.0, 300.0);
    a.assert_row(0, &[3.0, 0.0]);
}

#[test]
fn ternary_names_its_corners_and_follows_a_moved_one() {
    let mut a = App::web("Ternary");
    a.mark_area((90.0, 90.0), (320.0, 320.0));
    for (i, (x, y, name)) in [(100.0, 300.0, "Sand"), (100.0, 100.0, "Silt"), (300.0, 300.0, "Clay")].into_iter().enumerate() {
        a.assert_says(&format!("{}/3 - {}", i + 1, i + 1));
        a.tap(x, y);
        a.say(name);
    }
    a.calibrate();
    a.points_tool();
    a.tap(100.0, 200.0);
    a.assert_row(0, &[50.0, 50.0, 0.0]);
    a.press("Calibrate");
    a.pull((100.0, 100.0), (100.0, 0.0));
    a.assert_says("Not calibrated");
    a.calibrate();
    a.assert_row(0, &[66.7, 33.3, 0.0]);
}

#[test]
fn a_map_needs_one_length_and_follows_a_moved_end() {
    let mut a = App::web("Area");
    a.tick(Role::RadioButton, "Top left");
    a.mark_area((90.0, 150.0), (420.0, 450.0));
    a.assert_says("1/2 - P1");
    a.tap(100.0, 300.0);
    a.assert_says("2/2 - P2");
    a.tap(400.0, 300.0);
    a.say("30");
    a.calibrate();
    a.points_tool();
    a.tap(200.0, 150.0);
    let (scale, x, y) = { let v = a.w().view; (v.scale, (200.0 - v.offset_x) / v.scale, (150.0 - v.offset_y) / v.scale) };
    let want = |length: f64| [x * 30.0 / (length / scale), y * 30.0 / (length / scale)];
    for (got, want) in a.row(0).into_iter().zip(want(300.0)) {
        close(got, want, 0.01);
    }
    a.press("Calibrate");
    a.pull((400.0, 300.0), (700.0, 300.0));
    a.assert_says("Not calibrated");
    a.calibrate();
    for (got, want) in a.row(0).into_iter().zip(want(600.0)) {
        close(got, want, 0.01);
    }
}

#[test]
fn a_chart_recorder_needs_its_start_time_and_a_moved_handle_changes_only_the_time() {
    let mut a = App::web("Circular Chart Recorder");
    let was = a.w().view.offset_y;
    a.pan((300.0, 450.0), (300.0, 650.0));
    let dy = (a.w().view.offset_y - was) as f32;
    assert!((dy - 200.0).abs() < 0.01);
    a.mark_area((150.0, 80.0 + dy), (450.0, 450.0 + dy));
    a.assert_says("1/5 - (T0,R0)");
    a.tap(200.0, 200.0 + dy);
    a.say_all(&["2024/01/01 00:00", "1"]);
    a.assert_says("2/5 - (T0,R1)");
    a.tap(400.0, 200.0 + dy);
    a.assert_says("3/5 - (T0,R2)");
    a.tap(300.0, 100.0 + dy);
    a.say("10");
    a.assert_says("4/5 - (T1,R2)");
    a.tap(200.0, 400.0 + dy);
    a.assert_says("5/5 - (T2,R2)");
    a.tap(400.0, 400.0 + dy);
    a.press("Calibrate");
    assert!(!a.calibrated());
    a.assert_says("Chart Start Time");
    a.type_in("Chart Start Time", "2024/01/01 00:00");
    a.calibrate();
    a.points_tool();
    a.tap(300.0, 320.0 + dy);
    let before = a.cells(0);
    assert_eq!(before.len(), 2);
    assert!(before[0].starts_with("20") && before[1].parse::<f64>().is_ok(), "{before:?}");
    a.press("Calibrate");
    a.pan((300.0, 450.0), (300.0, 700.0));
    let y = 200.0 + dy + 250.0;
    a.pull((400.0, y), (420.0, y + 20.0));
    a.assert_says("Not calibrated");
    a.calibrate();
    let after = a.cells(0);
    assert_eq!(after[1], before[1], "the radius never depends on it");
    assert_ne!(after[0], before[0]);
}
