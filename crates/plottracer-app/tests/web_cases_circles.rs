//! Today's cases for the spider and the pie.
mod driver;
mod web;
use driver::*;
use egui::accesskit::Role;
use egui::Key;
use web::{folder, P};

const C: P = (720.0, 520.0);
const R: f32 = 220.0;

fn ray(i: usize, n: usize, r: f32) -> P {
    let t = std::f32::consts::TAU * i as f32 / n as f32;
    (C.0 + r * t.sin(), C.1 - r * t.cos())
}

fn spider(names: &[&str], values: &[&str]) -> App {
    let mut a = App::web("Spider / Radar");
    for _ in 3..names.len() {
        a.press("+ Add axis");
    }
    a.mark_area((C.0 - 1.3 * R, C.1 - 1.3 * R), (C.0 + 1.3 * R, C.1 + 1.3 * R));
    a.tap(C.0, C.1);
    a.say("0");
    for (i, (n, v)) in names.iter().zip(values).enumerate() {
        let p = ray(i, names.len(), R);
        a.tap(p.0, p.1);
        a.say_all(&[v, n]);
    }
    a.calibrate();
    a.points_tool();
    a
}

fn three() -> App {
    spider(&["Strength", "Weight", "Cost"], &["100", "100", "100"])
}

fn put(a: &mut App, i: usize, n: usize, r: f32) {
    let p = ray(i, n, r);
    a.tap(p.0, p.1);
}

#[test]
fn an_axis_can_stay_unnamed_and_their_number_follows_the_figure() {
    let mut a = App::web("Spider / Radar");
    a.assert_says("3 axes");
    a.assert_says("0/4 set");
    assert!(a.greyed("\u{2212} Remove axis"));
    a.press("+ Add axis");
    a.assert_says("0/5 set");
    a.undo();
    a.assert_says("3 axes");
    a.press("Redo (Ctrl+Y or Ctrl+Shift+Z)");
    a.assert_says("4 axes");
    a.press("\u{2212} Remove axis");
    a.mark_area((C.0 - 1.3 * R, C.1 - 1.3 * R), (C.0 + 1.3 * R, C.1 + 1.3 * R));
    a.tap(C.0, C.1);
    a.key(Key::Enter); // the center's 0 is there already
    let p = ray(0, 3, R);
    a.tap(p.0, p.1);
    a.enter("120");
    a.key(Key::Enter); // no name: the figure draws none
    a.until("the axis without a name", |a| a.w().session.get_placed_points().0.len() == 2);
    a.assert_says("2/4 set");
}

#[test]
fn the_bottom_bar_names_the_axis_and_counts_the_profile() {
    let mut a = three();
    for (i, says) in ["Strength", "Weight - profile 1 (1 of 3 filled)", "Cost - profile 1 (2 of 3 filled)"].into_iter().enumerate() {
        a.assert_says(says);
        put(&mut a, i, 3, R / 2.0);
    }
    a.assert_says("Strength - new profile (0 of 3 filled)");
    a.key(Key::Escape);
    a.assert_says("along that ray");
    put(&mut a, 0, 3, R / 4.0);
    a.assert_says("Weight - profile 2 (1 of 3 filled)");
    a.press("Erase - click a point, or drag a box to remove every point inside it");
    put(&mut a, 1, 3, R / 2.0);
    a.assert_says("1 profile incomplete");
}

#[test]
fn a_reading_off_its_axis_is_said_and_one_typed_slides_along_it() {
    let mut a = three();
    put(&mut a, 1, 3, R / 2.0);
    for t in ["Strength", "Weight", "px off"] {
        a.assert_says(t);
    }
    close(a.number(0, 2), -25.0, 0.6);
    let mut a = three();
    for i in 0..3 {
        put(&mut a, i, 3, R / 2.0);
    }
    a.type_cell("Series 1", 0, "75");
    assert!(a.sheet().cell(0, 2).text.starts_with("[75"));
    a.assert_says("user edited value");
    for i in 1..3 {
        close(a.number(i, 2), 50.0, 0.6);
    }
    // one erased, the slot refilled from the table
    a.press("Erase - click a point, or drag a box to remove every point inside it");
    put(&mut a, 1, 3, R / 2.0);
    assert_eq!(a.sheet().cell(1, 2).text, "-");
    let at = a.cell_at("Series 1", 1);
    a.press_at(at, 1);
    a.points_tool();
    put(&mut a, 1, 3, R / 4.0);
    close(a.number(1, 2), 25.0, 0.6);
}

#[test]
fn an_axis_is_renamed_in_the_table_and_everywhere() {
    let mut a = three();
    put(&mut a, 0, 3, R / 2.0);
    a.type_cell("Category", 1, "Elongation at break (%)");
    a.assert_says("Elongation at break (%)");
    assert_eq!(a.sheet().cell(1, 1).text, "Elongation at break (%)");
    a.type_cell("Category", 2, "");
    assert_eq!(a.sheet().cell(2, 1).text, "-");
    close(a.number(0, 2), 50.0, 0.6);
}

#[test]
fn a_color_nowhere_on_the_figure_leaves_no_profile() {
    let mut a = three();
    a.tool("Color trace");
    assert!(a.greyed("Fill a region") && a.greyed("Follow guide points"));
    assert_eq!(a.count(Role::ComboBox, "Shape"), 0);
    a.assert_says("one value per axis");
    a.trace("#02fe01", "2");
    a.assert_says("No pixels matched");
    assert!(a.points().is_empty());
}

#[test]
fn every_series_is_exported_against_its_own_axes() {
    let d = folder("spider");
    let mut a = three();
    for i in 0..3 {
        put(&mut a, i, 3, R / 2.0);
    }
    a.press("+ Add");
    for i in 0..3 {
        put(&mut a, i, 3, R / 4.0);
    }
    let at = d.join("one.csv");
    a.export("CSV (.csv)", &at);
    let csv = std::fs::read_to_string(&at).unwrap();
    for t in ["Axis,Name,Value", "Strength", "Weight", "Cost"] {
        assert!(csv.contains(t), "{t}: {csv}");
    }
    a.press("All series");
    let at = d.join("all.csv");
    a.export("CSV (.csv)", &at);
    let csv = std::fs::read_to_string(&at).unwrap();
    assert!(csv.contains("Series 1") && csv.contains("Series 2"), "{csv}");
}

#[test]
fn five_axes_each_keep_their_own_scale() {
    let mut a = spider(&["A", "B", "C", "D", "E"], &["10", "20", "30", "40", "50"]);
    for i in 0..5 {
        put(&mut a, i, 5, R / 2.0);
    }
    for i in 0..5 {
        close(a.number(i, 2), 5.0 * (i + 1) as f64, 0.2);
    }
}

fn pie() -> App {
    let mut a = App::web("Pie / Donut");
    a.assert_says("3 outline points");
    a.mark_area((560.0, 360.0), (840.0, 640.0));
    for (x, y) in [(700.0, 380.0), (820.0, 500.0), (700.0, 620.0)] {
        a.tap(x, y);
    }
    a.calibrate();
    a.points_tool();
    a
}

/// 3.8: a tilted pie in perspective, by the two buttons. What was measured of it stands in the card, to be seen and changed.
#[test]
fn a_tilted_pie_is_read_by_two_buttons() {
    let mut a = App::opened("Pie / Donut", &repo().join("fixtures/pies/perspective.png"));
    let asked = "Slices meet above the middle (%)";
    assert!(!a.has(asked), "asked of a tilted pie only");
    a.press("Automatic outline detection");
    a.0.run_steps(4);
    assert!(a.has(asked));
    a.shot("pie-perspective-card");
    let meets: f64 = a.w().session.get_global_field_values()["meets"].parse().unwrap();
    close(meets, 20.0, 2.0);
    a.calibrate();
    a.press("Data extraction");
    a.press("Auto-extract all slices");
    a.until("the slices are read", |a| !a.w().extraction.busy());
    a.shot("pie-perspective");
    let v: Vec<f64> = a.w().session.get_tuple_rows(None).iter().map(|r| r.derived.expect("a whole slice")).collect();
    assert_eq!(v.len(), 4);
    for (got, want) in v.iter().zip([12.0, 33.0, 40.0, 15.0]) {
        close(*got, want, 0.5);
    }
}

#[test]
fn a_press_on_the_first_edge_closes_the_ring() {
    let mut a = pie();
    a.tap(760.0, 400.0);
    a.tap(840.0, 520.0);
    assert_eq!(a.w().session.ring_closing_index(), None);
    a.tap(760.0, 640.0);
    assert_eq!(a.w().session.ring_closing_index(), Some(0));
    a.tap(680.0, 520.0);
    assert_eq!(a.rows(), 4);
    a.tap(760.0, 400.0);
    assert_eq!(a.rows(), 4);
    let v: Vec<f64> = a.w().session.get_tuple_rows(None).iter().map(|r| r.derived.expect("a whole slice")).collect();
    close(v.iter().sum(), 100.0, 0.05);
}

#[test]
fn half_an_exploded_slice_is_let_go_and_brought_back_by_undo() {
    let mut a = App::web("Pie / Donut");
    assert!(!a.has("Exploded slice"));
    drop(a);
    a = pie();
    a.press("Exploded slice");
    a.tap(760.0, 500.0);
    a.tap(800.0, 440.0);
    assert_eq!(a.w().session.get_dataset().tuples_snapshot().len(), 1);
    a.press("Exploded slice - cancel");
    assert_eq!(a.w().session.get_dataset().tuples_snapshot().len(), 0);
    assert!(a.has("Exploded slice"));
    a.ctrl(Key::Z);
    assert_eq!(a.w().session.get_dataset().tuples_snapshot().len(), 1);
}

#[test]
fn a_figure_of_two_pies_is_cropped_to_one() {
    let mut a = App::opened("Pie / Donut", &repo().join("fixtures/pies/several.png"));
    a.press("Edit image (crop, rotate, flip, straighten)");
    a.press("Crop\u{2026}");
    a.drag((390.0, 90.0), (755.0, 460.0));
    a.assert_says("Crop to");
    a.press("Apply crop");
    a.press("Calibrate");
    a.press("Automatic outline detection");
    a.0.run_steps(4);
    a.calibrate();
    a.press("Data extraction");
    a.press("Auto-extract all slices");
    a.until("the slices are read", |a| !a.w().extraction.busy());
    let v: Vec<f64> = a.w().session.get_tuple_rows(None).iter().map(|r| r.derived.expect("a whole slice")).collect();
    assert_eq!(v.len(), 5, "{v:?}");
    for (got, want) in v.iter().zip([41.0, 30.0, 20.0, 2.0, 7.0]) {
        close(*got, want, 0.5);
    }
}

#[test]
fn a_figure_is_cropped_before_it_is_captured() {
    let mut a = App::uncaptured("Pie / Donut", &repo().join("fixtures/pies/several.png"), 1.0);
    a.press("Edit image (crop, rotate, flip, straighten)");
    a.press("Crop\u{2026}");
    a.drag((390.0, 90.0), (755.0, 460.0));
    assert!(!a.has("Crop\u{2026}"), "a second button that starts over takes the rectangle away");
    a.shot("precrop-drawn");
    a.press("Apply crop");
    let i = a.w().image.clone().unwrap();
    assert_eq!((i.width, i.height), (365, 370));
    a.press("Capture figure");
    a.say_yes();
    assert!(a.w().figure_captured);
}

fn read_by_buttons(figure: &str) -> App {
    static M: std::sync::OnceLock<plottracer_models::Models> = std::sync::OnceLock::new();
    let models = M.get_or_init(|| plottracer_models::Models::new(plottracer_models::reader::ModelDirs::find(), None)).clone();
    let mut a = App::opened("Pie / Donut", &repo().join(format!("fixtures/pies/{figure}.png")));
    a.press("Automatic outline detection");
    a.0.run_steps(4);
    a.calibrate();
    a.press("Data extraction");
    a.0.state_mut().w.extraction.inputs.readers = Some(std::sync::Arc::new(plottracer_app::model_reader::ModelReader(models)));
    a.press("Auto-extract all slices");
    a.until("the slices are read", |a| !a.w().extraction.busy());
    a
}

fn slices(a: &App) -> Vec<(String, f64)> {
    a.w().session.get_tuple_rows(None).iter().map(|r| (r.label.clone(), r.derived.expect("a whole slice"))).collect()
}

/// David, 2026-12-30: the number printed is the intended one. The legend is found by the same press.
#[test]
fn the_printed_numbers_are_the_values_and_the_legend_is_found_by_itself() {
    let mut a = read_by_buttons("legend-in-rows");
    a.shot("pie-legend-in-rows");
    let want = [("school", 25.0), ("sleeping", 34.0), ("music", 25.0), ("playing", 8.0), ("tv", 8.0)];
    assert_eq!(slices(&a), want.map(|(n, v)| (n.to_string(), v)));
    assert!(a.w().session.get_legend_region().is_some());
}

#[test]
fn a_number_that_is_not_what_is_drawn_is_said_and_not_taken() {
    let mut a = read_by_buttons("drawn-wrong");
    a.shot("pie-drawn-wrong");
    a.assert_says("Painting is drawn as 37.7% of the pie, and 30% is printed on it.");
    let got = slices(&a);
    for ((_, v), want) in got.iter().zip([17.1, 37.7, 6.2, 13.9, 25.1]) {
        close(*v, want, 0.3);
    }
    assert!(a.w().session.get_legend_region().is_none(), "a legend that is not there masks nothing");
}

#[test]
fn a_slice_has_one_number_in_the_slice() {
    let a = read_by_buttons("plain");
    let s = &a.w().session;
    let numbers: Vec<usize> = s.slice_numbers().iter().map(|n| n.0).collect();
    assert_eq!(numbers, [1, 2, 3, 4, 5]);
    // of "Hydro", 41 of a hundred from the top, halfway round it: right of the middle and a little below
    let (_, rim, c) = s.slice_numbers()[0];
    close((rim.1 - c.1).atan2(rim.0 - c.0).to_degrees(), 0.205 * 360.0 - 90.0, 1.0);
}

#[test]
fn a_typed_value_stands_until_an_edge_is_moved() {
    let mut a = read_by_buttons("legend");
    let before = slices(&a)[0].1;
    a.type_cell("Value", 0, "12.4");
    assert_eq!(slices(&a)[0].1, 12.4);
    a.ctrl(Key::Z);
    assert_eq!(slices(&a)[0].1, before);
    a.0.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::Z);
    a.0.run_steps(3);
    assert_eq!(slices(&a)[0].1, 12.4);
    let file = folder("typed-slice").join("typed.ptj");
    a.save_to(&file);
    a.reopen(&file);
    assert_eq!(slices(&a)[0].1, 12.4, "a saved project keeps it");
    let edge = a.w().session.get_data_points()[0].clone();
    a.0.state_mut().w.session.update_data_point_pixel(0, edge.px + 30.0, edge.py + 3.0);
    assert!((slices(&a)[0].1 - 12.4).abs() > 1.0, "{:?}", slices(&a));
}
