//! Bubble charts with names on an axis and color as a value: cases 11 to 20 of docs/v3.3-bubble-cases.md, driven as a
//! user drives them.

mod driver;

use driver::{close, App};

use egui::Key;
use plottracer_app::export_menu::Rendered;
use plottracer_models::Models;
use plottracer_app::table_actions::{NameOf, ValueOf};
use plottracer_engine::bubbles::OnKey;
use plottracer_engine::export_capability::ExportTarget;
use plottracer_engine::table_formats::TableFormat;
use plottracer_models::reader::ModelDirs;
use serde_json::Value;
use std::path::PathBuf;

const DETECT: &str = "Automatic axis detection";

fn at(name: &str, end: &str) -> PathBuf {
    driver::repo().join(format!("fixtures/bubbles/{name}.{end}"))
}

fn known(name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(at(name, "truth.json")).unwrap()).unwrap()
}

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap()
}

fn two(v: &Value) -> (f64, f64) {
    (n(&v[0]), n(&v[1]))
}

fn settle(a: &mut App) {
    for _ in 0..6000 {
        a.0.step();
        if !a.w().extraction.busy() && !a.0.state().auto_axes.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    a.0.run_steps(3);
}

fn exported(a: &mut App, t: ExportTarget) -> String {
    match a.0.state_mut().w.render_export(t, false, false) {
        Ok(Rendered::Text(t)) => t,
        _ => panic!("no text"),
    }
}

fn csv(a: &mut App) -> Vec<Vec<String>> {
    exported(a, ExportTarget::Table(TableFormat::Csv)).lines().map(|l| l.split(',').map(str::to_string).collect()).collect()
}

/// The figure with a number along X, eight names up Y and, where it has one, a color key, calibrated by hand.
fn by_hand(name: &str, count: &str) -> App {
    let t = known(name);
    let mut a = App::opened("Bubble", &at(name, "png"));
    a.mark((n(&t["area"][0]), n(&t["area"][1])), (n(&t["area"][2]), n(&t["area"][3])));
    let w = &mut a.0.state_mut().w;
    w.set_axes_option("yIsCategory", "true");
    w.set_axes_option("hasColourKey", "true");
    a.0.run_steps(3);
    a.shot("bubble-names-card");
    a.step("x1", two(&t["x"][0]), &[&t["x"][0][2].to_string()]);
    a.step("x2", two(&t["x"][1]), &[&t["x"][1][2].to_string()]);
    a.step("y1", two(&t["y"][0]), &[]);
    a.step("y2", two(&t["y"][1]), &[count]);
    let k = &t["key"];
    a.step("k1", (n(&k[0]) + 1.0, n(&k[1]) + 1.0), &[]);
    a.step("k2", (n(&k[2]) - 1.0, n(&k[3]) - 1.0), &[]);
    for (i, step) in ["kv1", "kv2"].into_iter().enumerate() {
        a.step(step, two(&t["ticks"][i]), &[&t["ticks"][i][2].to_string()]);
    }
    a
}

fn has_checkbox(a: &App, name: &str) -> bool {
    use egui_kittest::kittest::Queryable;
    a.0.query_by_role_and_label(egui::accesskit::Role::CheckBox, name).is_some()
}

fn read_all(a: &mut App) {
    if !a.w().session.is_calibrated() {
        a.calibrate();
    }
    a.0.key_press(Key::Num4);
    a.0.run_steps(3);
    a.press("Auto-extract all series");
    settle(a);
}

/// Which point of the first series stands where the truth has this one.
fn point_at(a: &App, px: &Value) -> usize {
    let (x, y) = two(px);
    a.w().session.all_series()[0].all_points().iter().position(|p| (p.x - x).hypot(p.y - y) < 2.0).unwrap_or_else(|| panic!("nothing at {px}"))
}

#[test]
fn an_axis_of_names_asks_for_its_ends_and_their_count_and_for_no_value() {
    let t = known("pathways");
    let mut a = App::opened("Bubble", &at("pathways", "png"));
    a.mark((n(&t["area"][0]), n(&t["area"][1])), (n(&t["area"][2]), n(&t["area"][3])));
    assert!(has_checkbox(&a, "Common origin - X1 & Y1 are the same point"));
    a.0.state_mut().w.set_axes_option("yIsCategory", "true");
    a.0.run_steps(3);
    assert!(!has_checkbox(&a, "Common origin - X1 & Y1 are the same point"), "the first name does not stand in the corner");
    let prompt = |a: &App| a.w().session.get_current_step().unwrap().prompt;
    assert!(!prompt(&a).contains("Common origin"));
    a.step("x1", two(&t["x"][0]), &["0"]);
    a.step("x2", two(&t["x"][1]), &["0.6"]);
    assert!(prompt(&a).contains("FIRST name"), "{}", prompt(&a));
    a.step("y1", two(&t["y"][0]), &[]);
    assert!(prompt(&a).contains("LAST name"), "{}", prompt(&a));
    let last = two(&t["y"][1]);
    a.click(last.0, last.1);
    for wrong in ["1", "2.5", "9000"] {
        a.enter(wrong);
        assert!(!a.w().session.get_placed_points().has("y2"), "{wrong}");
        let said = a.w().session.get_calibration_error().unwrap_or_default().to_string();
        assert!(said.contains(if wrong == "9000" { "pixels between" } else { "whole number, 2 or more" }), "{wrong}: {said}");
    }
    a.enter("8");
    a.calibrate();
    assert_eq!((a.w().session.names_along(0), a.w().session.names_along(1)), (None, Some(8)));
}

#[test]
fn every_bubble_is_one_series_with_its_name_its_number_and_its_value() {
    let mut a = by_hand("pathways", "8");
    read_all(&mut a);
    a.shot("bubble-names-read");
    let t = known("pathways");
    let want = t["points"].as_array().unwrap();
    assert_eq!(a.w().session.get_dataset_infos().iter().map(|d| d.point_count).collect::<Vec<_>>(), [8], "{:?}", a.w().extraction.said.auto);
    for (k, p) in want.iter().enumerate() {
        let i = point_at(&a, &p["px"]) as i64;
        let Some(OnKey::Value(v, half)) = a.w().session.bubble_value(0, i) else { panic!("no value for {p}: {:?}", a.w().session.bubble_color(0, i)) };
        assert!((v - n(&p["value"])).abs() < 0.06 && half < 0.02, "{v} for {p}");
        assert_eq!(a.w().session.name_place(1, k as f64 + 1.0), Some(k));
        // unnamed until they are read or typed: the place is its number
        a.0.state_mut().w.write_name(NameOf::Axis { axis: 1, index: k }, p["y"].as_str().unwrap());
    }
    a.0.state_mut().w.commit();
    a.0.run_steps(2);
    a.shot("bubble-names-named");
    let rows = csv(&mut a);
    assert_eq!(rows[0], ["x_px", "y_px", "X", "Y", "Diameter (px)", "Value"]);
    for r in &rows[1..] {
        let p = want.iter().find(|p| p["y"] == r[3].as_str()).unwrap_or_else(|| panic!("{r:?}"));
        close(r[2].parse().unwrap(), n(&p["x"]), 0.002);
        close(r[5].parse().unwrap(), n(&p["value"]), 0.06);
    }
}

#[test]
fn a_value_typed_is_the_color_the_key_has_there() {
    let mut a = by_hand("pathways", "8");
    read_all(&mut a);
    let i = point_at(&a, &known("pathways")["points"][0]["px"]);
    let value = |a: &App| match a.w().session.bubble_value(0, i as i64) {
        Some(OnKey::Value(v, _)) => v,
        x => panic!("{x:?}"),
    };
    a.0.state_mut().w.commit_value(ValueOf::BubbleColor { pixel: i }, "5");
    a.0.run_steps(2);
    close(value(&a), 5.0, 0.03);
    // the key has nothing at 90, and the bubble stays as it was
    a.0.state_mut().w.commit_value(ValueOf::BubbleColor { pixel: i }, "90");
    close(value(&a), 5.0, 0.03);
    // the same color on a key of other numbers is worth another value: 2 to 6 becomes 20 to 60
    for (key, v) in [("kv1", "20"), ("kv2", "60")] {
        a.0.state_mut().w.session.set_calibration_values(key, &[v.to_string()]);
    }
    a.0.state_mut().w.run_calibration();
    a.0.run_steps(3);
    close(value(&a), 50.0, 0.3);
}

#[test]
fn a_key_in_bands_gives_a_bubble_the_two_ends_of_its_band() {
    let mut a = by_hand("pathways-bands", "8");
    read_all(&mut a);
    let t = known("pathways-bands");
    let rows = csv(&mut a);
    assert_eq!(rows[0][5..], ["Value from", "Value to"]);
    assert_eq!(rows.len(), 9);
    for p in t["points"].as_array().unwrap() {
        let v = n(&p["value"]);
        let y = n(&p["px"][1]);
        let r = rows[1..].iter().find(|r| (r[1].parse::<f64>().unwrap() - y).abs() < 2.0).unwrap();
        let (low, high): (f64, f64) = (r[5].parse().unwrap(), r[6].parse().unwrap());
        assert!((low - 2.0 * (v / 2.0).floor()).abs() < 0.05 && (high - low - 2.0).abs() < 0.05, "{v}: {r:?}");
    }
}

#[test]
fn names_the_key_and_the_colors_are_kept_by_a_project_and_by_undo() {
    let mut a = by_hand("pathways", "8");
    read_all(&mut a);
    a.0.state_mut().w.write_name(NameOf::Axis { axis: 1, index: 7 }, "Glycolysis");
    a.0.state_mut().w.commit();
    let key = [plottracer_core::model::plot_data_format::KeyBubble { x: 5.0, y: 5.0, diameter: 20.0, value: Some(30.0) }];
    a.0.state_mut().w.session.set_size_key(&key);
    a.0.state_mut().w.commit();
    let before = csv(&mut a);
    let saved = a.0.state_mut().w.project_to_save().unwrap().bytes().unwrap();
    let file = std::env::temp_dir().join(format!("pt-bubble-names-{}.json", std::process::id()));
    std::fs::write(&file, saved).unwrap();
    let mut b = App::opened("Bubble", &at("organs", "png"));
    b.0.state_mut().open_path(&file);
    for _ in 0..300 {
        b.0.step();
        if b.w().session.is_calibrated() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    std::fs::remove_file(&file).unwrap();
    b.0.run_steps(3);
    assert_eq!(b.w().session.get_size_key(), key, "the size key comes back too");
    assert_eq!(csv(&mut b), before);
    a.0.state_mut().w.undo();
    a.0.state_mut().w.undo();
    assert_eq!(a.w().session.axis_name(1, 7), "");
}

/// One press for the axes, one for the bubbles: names, numbers, colors and all.
#[test]
fn the_axes_the_key_and_the_names_are_read_off_the_figure() {
    for name in ["pathways", "organs"] {
        let t = known(name);
        let mut a = App::opened("Bubble", &at(name, "png"));
        a.0.state_mut().use_models(Models::new(ModelDirs::find(), None));
        a.press(DETECT);
        settle(&mut a);
        a.shot(&format!("bubble-auto-{name}"));
        assert_eq!(a.w().calib.refusal, None, "{name}");
        let o = a.w().session.get_options().clone();
        assert_eq!((o["xIsCategory"].as_str(), o["yIsCategory"].as_str()), (if name == "organs" { "true" } else { "false" }, "true"));
        assert_eq!(o["hasColourKey"], if name == "organs" { "false" } else { "true" });
        read_all(&mut a);
        a.shot(&format!("bubble-auto-{name}-read"));
        let rows = csv(&mut a);
        let want = t["points"].as_array().unwrap();
        assert_eq!(rows.len(), want.len() + 1, "{:?}", a.w().extraction.said.auto);
        for p in want {
            let (x, y) = two(&p["px"]);
            let near = |r: &&Vec<String>| (r[0].parse::<f64>().unwrap() - x).hypot(r[1].parse::<f64>().unwrap() - y) < 2.0;
            let r = rows[1..].iter().find(near).unwrap_or_else(|| panic!("no {p}"));
            // I and l are one shape in this type
            let alike = |s: &str| s.replace('l', "I");
            assert_eq!(alike(&r[3]), alike(p["y"].as_str().unwrap()));
            match p["x"].as_str() {
                Some(x) => assert_eq!(r[2], x),
                None => close(r[2].parse().unwrap(), n(&p["x"]), 0.004),
            }
            if let Some(v) = p["value"].as_f64() {
                close(r[5].parse().unwrap(), v, 0.1);
            }
        }
        // the names can be read again from a box, on the card
        a.0.key_press(Key::Num2);
        a.0.run_steps(3);
        if !a.w().calib_expanded {
            a.0.state_mut().w.open_card(true);
            a.0.run_steps(3);
        }
        a.shot(&format!("bubble-auto-{name}-card"));
        assert!(a.has("Read row names"));
    }
}

/// Eight names up Y, counted as seven at first: every name is read again when the count is put right.
#[test]
fn names_are_read_again_when_their_count_is_corrected() {
    let mut a = by_hand("pathways", "7");
    a.calibrate();
    for (i, n) in ["a", "b", "c", "d", "e", "f", "g"].into_iter().enumerate() {
        a.0.state_mut().w.session.set_axis_name(1, i, n);
    }
    a.0.state_mut().w.commit();
    a.0.state_mut().w.session.set_calibration_values("y2", &["8".into()]);
    assert!(a.0.state_mut().w.session.run_calibration());
    assert_eq!(a.w().session.names_along(1), Some(8));
    assert!(a.w().session.get_axis_names()[1].iter().all(String::is_empty), "names for seven places say nothing of eight: {:?}", a.w().session.get_axis_names());
}

#[test]
fn swapping_first_and_last_name_keeps_each_bubbles_name() {
    let t = known("pathways");
    let mut a = by_hand("pathways", "8");
    a.calibrate();
    let names = ["a", "b", "c", "d", "e", "f", "g", "h"];
    for (i, n) in names.into_iter().enumerate() {
        a.0.state_mut().w.session.set_axis_name(1, i, n);
    }
    a.0.state_mut().w.commit();
    for (key, end) in [("y1", 1), ("y2", 0)] {
        let (x, y) = two(&t["y"][end]);
        a.0.state_mut().w.session.update_calib_point_pixel(key, x, y);
    }
    assert!(a.0.state_mut().w.session.run_calibration());
    let mut back = names;
    back.reverse();
    assert_eq!(a.w().session.get_axis_names()[1], back);
}

#[test]
fn a_project_with_an_impossible_count_of_names_opens() {
    let png = plottracer_engine::base64::bytes_to_base64(&std::fs::read(at("pathways", "png")).unwrap());
    for count in ["0", "1", "4000000000", "-3", "x"] {
        let project = serde_json::json!({
            "plotTracerProject": 1,
            "image": { "dataURL": format!("data:image/png;base64,{png}"), "fileName": "a.png" },
            "plotData": {
                "version": [4, 2],
                "axesColl": [{ "name": "XY", "type": "XYAxes", "isLogX": false, "isLogY": false,
                    "metadata": { "graphType": "bubble", "bubbleXNames": "", "bubbleYNames": count },
                    "calibrationPoints": [
                        { "px": 100, "py": 400, "dx": "0", "dy": "1", "dz": null }, { "px": 300, "py": 400, "dx": "10", "dy": "1", "dz": null },
                        { "px": 100, "py": 400, "dx": "0", "dy": "1", "dz": null }, { "px": 100, "py": 100, "dx": "0", "dy": "8", "dz": null }] }],
                "datasetColl": [{ "name": "all", "axesName": "XY", "colorRGB": [200, 0, 0, 255], "data": [{ "x": 200, "y": 200 }] }],
                "measurementColl": []
            }
        });
        let path = std::env::temp_dir().join(format!("plottracer-names-{}-{count}.json", std::process::id()));
        std::fs::write(&path, project.to_string()).unwrap();
        let mut a = App::opened("Bubble", &at("pathways", "png"));
        a.0.state_mut().open_path(&path);
        a.0.run_steps(5);
        std::fs::remove_file(&path).unwrap();
        assert_eq!((a.w().config_id.as_str(), a.w().session.names_along(1), a.w().session.get_data_points().len()), ("bubble", None, 1), "{count}");
        a.0.key_press(Key::Num4);
        a.0.run_steps(3);
        csv(&mut a);
    }
}
