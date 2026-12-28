//! The Area type, driven as a user drives it: each test is a case of docs/v3.3-area-cases.md.

mod driver;

use driver::{close, App};
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use plottracer_app::export_menu::Rendered;
use plottracer_engine::export_capability::ExportTarget;
use plottracer_engine::shapes::ShapeKind;
use plottracer_engine::table_formats::TableFormat;

const MAP: &str = "map-collection-sites";

/// The sample map, calibrated by its scale bar, with Place points in hand.
fn figure() -> App {
    let mut a = App::over("Area", MAP);
    a.0.state_mut().w.session.set_option("units", "km");
    a.mark((40.0, 100.0), (960.0, 660.0));
    a.step("p1", (90.0, 730.0), &[]);
    a.step("p2", (290.0, 730.0), &["200"]);
    a.calibrate();
    assert!(a.w().session.is_calibrated());
    a.0.key_press(Key::Num4);
    a.0.run_steps(3);
    a.press("Place points");
    a
}

fn says(a: &App, start: &str) -> bool {
    a.0.query_all_by(|n| n.label().or(n.value()).is_some_and(|l| l.starts_with(start))).next().is_some()
}

fn active(a: &App) -> i64 {
    a.w().session.get_active_dataset_index() as i64
}

fn exported(a: &mut App, t: ExportTarget) -> String {
    let w = &mut a.0.state_mut().w;
    w.export_all = true;
    match w.render_export(t, true, false) {
        Ok(Rendered::Text(t)) => t,
        _ => panic!("no text"),
    }
}

/// A square of `side` pixels, clicked corner by corner on the canvas clear of the cards.
fn go_round(a: &mut App, x: f64, y: f64, side: f64) {
    for p in [(x, y), (x + side, y), (x + side, y + side), (x, y + side)] {
        a.click(p.0, p.1);
    }
}

fn per_pixel(a: &App) -> f64 {
    let (p, q) = (a.reads(400.0, 300.0), a.reads(500.0, 300.0));
    (q[0] - p[0]).abs() / 100.0
}

#[test]
fn an_area_is_joined_closed_measured_and_shown_with_its_unit() {
    let mut a = figure();
    a.press("Area");
    a.click(500.0, 200.0);
    a.click(600.0, 200.0);
    assert!(says(&a, "An area needs at least three points."));
    a.click(600.0, 300.0);
    a.click(500.0, 300.0);
    let m = a.w().session.measure_shape(active(&a)).unwrap();
    let k = per_pixel(&a);
    close(m.area.unwrap(), 1e4 * k * k, 1.0);
    close(m.length, 400.0 * k, 1.0);
    assert!(says(&a, "Area ") && a.w().shape_reading(0).unwrap().unwrap().contains("km\u{b2}"), "{:?}", a.w().shape_reading(0));
    a.shot("area-one");
}

#[test]
fn a_line_has_a_length_and_the_kinds_change_what_it_is_and_not_its_points() {
    let mut a = figure();
    a.click(500.0, 200.0);
    a.click(600.0, 200.0);
    a.click(600.0, 300.0);
    let points = a.w().session.get_data_points();
    a.press("Line");
    assert!(says(&a, "Length "));
    close(a.w().session.measure_shape(0).unwrap().length, 200.0 * per_pixel(&a), 1.0);
    a.press("Area");
    assert_eq!(a.w().session.get_shape(0), ShapeKind::Area);
    a.press("Points");
    assert_eq!((a.w().session.get_shape(0), a.w().session.get_data_points().len()), (ShapeKind::Points, points.len()));
    a.0.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    a.0.run_steps(3);
    assert_eq!(a.w().session.get_shape(0), ShapeKind::Area, "undone");
}

#[test]
fn next_area_and_enter_begin_another_of_the_same_kind() {
    let mut a = figure();
    a.press("Area");
    go_round(&mut a, 500.0, 200.0, 50.0);
    a.press("Next area");
    go_round(&mut a, 600.0, 200.0, 50.0);
    a.0.key_press(Key::Enter);
    a.0.run_steps(3);
    go_round(&mut a, 700.0, 200.0, 50.0);
    let s = &a.w().session;
    assert_eq!((0..s.series_count()).map(|i| (s.get_shape(i as i64), s.all_series()[i].get_count())).collect::<Vec<_>>(), [(ShapeKind::Area, 4); 3]);
}

#[test]
fn another_ring_inside_is_taken_off_and_one_beside_is_added() {
    let mut a = figure();
    a.press("Area");
    go_round(&mut a, 450.0, 200.0, 200.0);
    a.press("Another ring");
    go_round(&mut a, 500.0, 250.0, 50.0);
    let k2 = per_pixel(&a).powi(2);
    close(a.w().session.measure_shape(0).unwrap().area.unwrap(), (40000.0 - 2500.0) * k2, 1.0);
    a.press("Another ring");
    go_round(&mut a, 700.0, 250.0, 50.0);
    close(a.w().session.measure_shape(0).unwrap().area.unwrap(), 40000.0 * k2, 1.0);
    a.shot("area-rings");
    // a vertex put on an edge of the first ring goes into that edge, not into the last ring
    a.click(550.0, 200.0);
    let s = &a.w().session;
    assert_eq!(plottracer_engine::shapes::ring_indices(&s.all_series()[0]).iter().map(|r| r.1.len()).collect::<Vec<_>>(), [5, 4, 4]);
    close(s.measure_shape(0).unwrap().area.unwrap(), 40000.0 * k2, 120.0);
    let csv = exported(&mut a, ExportTarget::Table(TableFormat::Csv));
    assert!(csv.contains("Shape,Kind,Ring,X,Y") && csv.contains("Shape,Kind,Length,Area,Unit"), "{csv}");
    assert_eq!(csv.lines().filter(|l| l.starts_with("Series 1,area,3,")).count(), 4, "{csv}");
    let j: serde_json::Value = serde_json::from_str(&exported(&mut a, ExportTarget::GeoJson)).unwrap();
    assert_eq!(j["features"][0]["geometry"]["type"], "MultiPolygon");
    let j: serde_json::Value = serde_json::from_str(&exported(&mut a, ExportTarget::Json)).unwrap();
    assert_eq!((j["type"].as_str(), j["vertices"].as_array().unwrap().len()), (Some("shapes"), 13));
}

#[test]
fn a_figure_of_points_alone_exports_as_it_did_and_geojson_is_on_the_menu() {
    let mut a = figure();
    a.click(500.0, 200.0);
    let csv = exported(&mut a, ExportTarget::Table(TableFormat::Csv));
    assert!(!csv.contains("Ring"), "{csv}");
    a.press("Export");
    assert!(a.has("GeoJSON (.geojson)"));
}

#[test]
fn fill_a_region_gives_the_outline_and_the_next_region_is_the_next_area() {
    let mut a = figure();
    a.press("Area");
    a.press("Fill a region");
    a.click(600.0, 400.0);
    a.shot("area-filled");
    let s = &a.w().session;
    assert!((11..40).contains(&s.all_series()[0].get_count()), "{} {:?}", s.all_series()[0].get_count(), a.w().extraction.fill_error);
    // the drawn corners, one km to the pixel
    let land = [(70.0, 550.0), (170.0, 330.0), (280.0, 370.0), (430.0, 240.0), (560.0, 200.0), (700.0, 280.0), (840.0, 170.0), (910.0, 370.0), (760.0, 500.0), (520.0, 550.0), (180.0, 640.0)];
    let want: f64 = (0..land.len()).map(|i| { let (a, b): ((f64, f64), (f64, f64)) = (land[i], land[(i + 1) % land.len()]); a.0 * b.1 - b.0 * a.1 }).sum::<f64>().abs() / 2.0;
    let got = s.measure_shape(0).unwrap().area.unwrap();
    // the names and dots printed on it are not taken off; the line round it is not of it
    assert!((got / want - 1.0).abs() < 0.015, "{got} of {want}");
    a.click(300.0, 150.0);
    let s = &a.w().session;
    assert_eq!((s.series_count(), s.get_shape(1), s.get_active_dataset_index()), (2, ShapeKind::Area, 1), "the sea is the next area");
}

/// A lake begun four pixels from the shore: its corners are its own.
#[test]
fn a_vertex_of_a_new_ring_never_enters_another_ring() {
    let mut a = figure();
    let s = &mut a.0.state_mut().w.session;
    s.set_shape(0, plottracer_engine::shapes::ShapeKind::Area);
    for (i, (x, y)) in [(100.0, 100.0), (300.0, 100.0), (300.0, 300.0), (100.0, 300.0), (120.0, 104.0), (180.0, 104.0), (150.0, 160.0)].into_iter().enumerate() {
        s.add_shape_vertex(x, y, i == 4, 5.0);
    }
    let rings = plottracer_engine::shapes::ring_indices(&s.all_series()[0]);
    assert_eq!(rings.iter().map(|r| r.1.len()).collect::<Vec<_>>(), [4, 3]);
    // the lake is there: a click on the shore is a corner of the shore
    s.add_shape_vertex(200.0, 302.0, false, 5.0);
    assert_eq!(plottracer_engine::shapes::ring_indices(&s.all_series()[0])[0].1.len(), 5);
}

/// The shapes, their kinds and their rings, and what they measure, as saved.
#[test]
fn a_project_keeps_the_shapes_and_their_rings() {
    let mut a = figure();
    go_round(&mut a, 200.0, 200.0, 60.0);
    let one = active(&a);
    a.0.state_mut().w.session.set_shape(one, plottracer_engine::shapes::ShapeKind::Area);
    a.0.state_mut().w.session.add_shape_vertex(210.0, 210.0, true, 0.0);
    a.0.state_mut().w.session.add_shape_vertex(230.0, 210.0, false, 0.0);
    a.0.state_mut().w.session.add_shape_vertex(230.0, 230.0, false, 0.0);
    a.0.state_mut().w.commit();
    let before = exported(&mut a, ExportTarget::GeoJson);
    let path = std::env::temp_dir().join(format!("plottracer-shapes-{}.zip", std::process::id()));
    std::fs::write(&path, a.w().project_to_save().unwrap().bytes().unwrap()).unwrap();
    let mut again = figure();
    // nothing to lose: it opens without a question
    again.0.state_mut().w.mark_clean();
    again.0.state_mut().open_path(&path);
    again.0.run_steps(3);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(again.w().config_id, "map");
    assert_eq!(exported(&mut again, ExportTarget::GeoJson), before);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&before).unwrap()["features"][0]["geometry"]["coordinates"].as_array().unwrap().len(), 2, "{before}");
}
