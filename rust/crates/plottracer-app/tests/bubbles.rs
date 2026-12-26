//! The Bubble type, driven as a user drives it: each test is a case of docs/v3.3-bubble-cases.md.

mod driver;

use driver::{close, truth, App};
use egui::Key;
use plottracer_app::export_menu::Rendered;
use plottracer_core::model::plot_data_format::KeyBubble;
use plottracer_engine::export_capability::ExportTarget;
use plottracer_engine::table_formats::TableFormat;

const NAME: &str = "bubble-catalyst-screening";

fn figure() -> App {
    let mut a = App::over("Bubble", NAME);
    a.mark((77.53, 39.33), (732.97, 536.72));
    a.walk_anchors(&truth(NAME));
    if !a.w().session.is_calibrated() {
        a.calibrate();
    }
    a.0.key_press(Key::Num4);
    a.0.run_steps(3);
    a
}

fn settle(a: &mut App) {
    for _ in 0..3000 {
        a.0.step();
        if !a.w().extraction.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    a.0.run_steps(3);
}

fn exported(a: &mut App, t: ExportTarget) -> String {
    let w = &mut a.0.state_mut().w;
    w.export_all = false;
    match w.render_export(t, true, false) {
        Ok(Rendered::Text(t)) => t,
        _ => panic!("no text"),
    }
}

/// The key as it is drawn: 2 points squared for each unit, on 100 dots an inch, and half its line.
fn wide(size: f64) -> f64 {
    (2.0 * size).sqrt() * 100.0 / 72.0 + 1.1
}

fn with_key(a: &mut App) {
    let key: Vec<KeyBubble> = [100.0, 400.0, 800.0].map(|v| KeyBubble { x: 791.0, y: 300.0, diameter: wide(v), value: Some(v) }).to_vec();
    a.0.state_mut().w.session.set_size_key(&key);
    a.0.state_mut().w.commit();
    a.0.run_steps(2);
}

#[test]
fn auto_extract_reads_every_bubble_and_its_size_into_a_series_for_each_color() {
    let mut a = figure();
    with_key(&mut a);
    a.press("Auto-extract all series");
    settle(&mut a);
    a.shot("bubble-auto");
    let t = truth(NAME);
    let s = &a.w().session;
    let infos = s.get_dataset_infos();
    assert_eq!(infos.iter().map(|d| d.point_count).collect::<Vec<_>>(), [5, 5, 5], "{:?}", a.w().extraction.said.auto);
    for want in t["series"].as_array().unwrap() {
        let all: Vec<[f64; 3]> = want["points"].as_array().unwrap().iter().map(|p| ["x", "y", "size"].map(|k| p[k].as_f64().unwrap())).collect();
        let of = infos.iter().find(|d| {
            let p = &s.all_series()[d.index].all_points()[0];
            let v = s.get_axes().unwrap().pixel_to_data(p.x, p.y);
            all.iter().any(|w| (w[0] - v[0]).abs() < 1.0 && (w[1] - v[1]).abs() < 1.0)
        });
        let of = of.expect("a series for it").index;
        for (i, p) in s.all_series()[of].all_points().iter().enumerate() {
            let v = s.get_axes().unwrap().pixel_to_data(p.x, p.y);
            let w = all.iter().find(|w| (w[0] - v[0]).abs() < 0.5 && (w[1] - v[1]).abs() < 0.4).unwrap_or_else(|| panic!("{v:?} in none of {all:?}"));
            let size = s.size_scale().unwrap().size(s.bubble_diameter(of as i64, i as i64).unwrap());
            assert!((size - w[2]).abs() < 8.0 + 0.04 * w[2], "size {size}, {} wanted", w[2]);
        }
    }
}

#[test]
fn a_click_anywhere_on_a_bubble_records_its_middle_and_width_once() {
    let mut a = figure();
    a.press("Place points");
    // well off the middle of the largest, at 128, 47
    a.click(178.0, 312.0);
    a.0.run_steps(2);
    a.click(150.0, 290.0);
    let s = &a.w().session;
    assert_eq!(s.get_data_points().len(), 1);
    let p = &s.get_data_points()[0];
    let v = s.get_axes().unwrap().pixel_to_data(p.px, p.py);
    close(v[0], 128.0, 0.4);
    close(v[1], 47.0, 0.4);
    close(s.bubble_diameter(0, 0).unwrap(), wide(900.0), 1.2);
    // no bubble there, and one drawn by hand
    a.click(600.0, 480.0);
    a.drag((400.0, 460.0), (440.0, 462.0));
    let s = &a.w().session;
    assert_eq!((0..3).map(|i| s.bubble_diameter(0, i).map(f64::round)).collect::<Vec<_>>()[1..], [None, Some(40.0)]);
    a.shot("bubble-by-hand");
}

#[test]
fn a_size_typed_makes_the_bubble_as_wide_as_it_is_drawn() {
    let mut a = figure();
    a.press("Place points");
    a.click(161.0, 303.0);
    let csv = exported(&mut a, ExportTarget::Table(TableFormat::Csv));
    assert_eq!(csv.lines().next(), Some("x_px,y_px,X,Y,Diameter (px)"), "{csv}");
    with_key(&mut a);
    let w = &mut a.0.state_mut().w;
    w.commit_value(plottracer_app::table_actions::ValueOf::Bubble { pixel: 0 }, "400");
    close(w.session.bubble_diameter(0, 0).unwrap(), wide(400.0), 0.01);
    let csv = exported(&mut a, ExportTarget::Table(TableFormat::Csv));
    assert_eq!(csv.lines().next(), Some("x_px,y_px,X,Y,Diameter (px),Size"), "{csv}");
    let size: f64 = csv.lines().nth(1).unwrap().rsplit(',').next().unwrap().parse().unwrap();
    close(size, 400.0, 10.0);
    // undo takes the size back, and then the key
    a.0.state_mut().w.undo();
    close(a.w().session.bubble_diameter(0, 0).unwrap(), wide(900.0), 1.2);
    a.0.state_mut().w.undo();
    assert!(a.w().session.get_size_key().is_empty());
}

#[test]
fn the_key_on_the_legend_card_is_marked_typed_and_masked() {
    let mut a = figure();
    a.0.key_press(Key::Num3);
    a.0.run_steps(3);
    a.press("Mark size key");
    a.drag((750.0, 210.0), (882.0, 382.0));
    settle(&mut a);
    a.shot("bubble-key");
    // no reader of numbers here: the circles are found, their values are typed
    let key = a.w().session.get_size_key().to_vec();
    assert_eq!(key.len(), 3, "{key:?} {:?}", a.w().calib.refusal);
    for (k, v) in key.iter().zip([100.0, 400.0, 800.0]) {
        close(k.diameter, wide(v), 1.2);
        assert_eq!(k.value, None);
    }
    assert_eq!(a.w().session.get_not_data_regions().len(), 1);
    a.tick(egui::accesskit::Role::TextInput, "Size of key circle 1");
    a.enter("100");
    a.tick(egui::accesskit::Role::TextInput, "Size of key circle 3");
    a.enter("800");
    a.shot("bubble-key");
    let s = a.w().session.size_scale().expect("a scale");
    // the middle one, by what the other two say
    close(s.size(key[1].diameter), 400.0, 15.0);
}
