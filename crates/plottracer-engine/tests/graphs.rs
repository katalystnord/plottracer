//! Several graphs on one figure: what a new one takes from the one beside it (docs/v3.2-graphs-cases.md).

use plottracer_core::model::date_conversion::{Clock, Utc};
use plottracer_engine::axes_type_configs::{all_axes_type_configs, config_by_id};
use plottracer_engine::calibration_session::CalibrationSession;
use plottracer_engine::graphs::{can_share_axes, graphs_json, titled_by_graph, GraphPlace, SharedAxes};
use plottracer_engine::project_container::{deserialize_multi_figure_zip, serialize_multi_figure_zip};
use plottracer_engine::project_file::{serialize_multi_figure_project, FigureToSave};
use plottracer_engine::table_formats::TableSection;

fn session(kind: &str, steps: &[(f64, f64, &[&str])]) -> CalibrationSession {
    let mut s = CalibrationSession::new(config_by_id(kind).unwrap());
    for (x, y, values) in steps {
        s.handle_calibration_click(*x, *y);
        s.confirm_calibration_values(&values.iter().map(|v| v.to_string()).collect::<Vec<_>>());
    }
    assert!(s.is_calibrated() || s.run_calibration(), "{:?}", s.get_calibration_error());
    s
}

fn xy() -> CalibrationSession {
    session("xy", &[(100.0, 400.0, &["0"]), (500.0, 400.0, &["10"]), (100.0, 400.0, &["0"]), (100.0, 100.0, &["30"])])
}

fn bars() -> CalibrationSession {
    session("bar", &[(100.0, 400.0, &["0"]), (100.0, 100.0, &["30"]), (150.0, 400.0, &[]), (450.0, 400.0, &["4"])])
}

fn beside(from: &CalibrationSession, kind: &str, shared: SharedAxes) -> CalibrationSession {
    let mut s = CalibrationSession::new(config_by_id(kind).unwrap());
    assert!(s.start_on_axes_of(from, shared), "{kind} {shared:?}");
    s
}

#[test]
fn a_second_y_axis_keeps_the_x_axis_and_asks_for_y1() {
    let mut s = beside(&xy(), "xy", SharedAxes::Along);
    assert!(!s.is_calibrated());
    assert_eq!(s.get_current_step().unwrap().key, "y1");
    for (y, v) in [(400.0, "100"), (100.0, "400")] {
        s.handle_calibration_click(500.0, y);
        s.confirm_calibration_values(&[v.to_string()]);
    }
    assert!(s.is_calibrated() || s.run_calibration());
    let at = s.get_axes().unwrap().pixel_to_data(300.0, 250.0);
    assert!((at[0] - 5.0).abs() < 1e-9 && (at[1] - 250.0).abs() < 1e-9, "{at:?}");
}

#[test]
fn a_line_on_the_bars_axes_is_calibrated_at_once_with_their_category_names() {
    let mut from = bars();
    assert!(from.rename_category(1.0, "Copper"));
    let s = beside(&from, "categorical", SharedAxes::Both);
    assert!(s.is_calibrated());
    assert_eq!(s.get_category_axis().get_categories(), from.get_category_axis().get_categories());
    assert_eq!(s.get_category_axis().get_categories()[1], "Copper");
    let (a, b) = (s.get_axes().unwrap().pixel_to_data(200.0, 250.0), from.get_axes().unwrap().pixel_to_data(200.0, 250.0));
    assert_eq!(a[0], b[0]);
}

#[test]
fn a_line_with_a_value_axis_of_its_own_keeps_the_categories_and_asks_for_v1() {
    let s = beside(&bars(), "categorical", SharedAxes::Along);
    assert_eq!(s.get_current_step().unwrap().key, "v1");
    assert_eq!(s.get_category_axis().get_category_count(), 4);
}

#[test]
fn a_log_scale_goes_with_the_axis_it_is_of() {
    let mut from = session("xy", &[(100.0, 400.0, &["1"]), (500.0, 400.0, &["10"]), (100.0, 400.0, &["1"]), (100.0, 100.0, &["100"])]);
    from.set_option("isLogX", "true");
    from.set_option("isLogY", "true");
    assert!(from.is_calibrated() || from.run_calibration());
    let s = beside(&from, "xy", SharedAxes::Along);
    assert_eq!((s.get_options()["isLogX"].as_str(), s.get_options()["isLogY"].as_str()), ("true", "false"));
    let s = beside(&from, "xy", SharedAxes::Both);
    assert_eq!((s.get_options()["isLogX"].as_str(), s.get_options()["isLogY"].as_str()), ("true", "true"));
}

#[test]
fn axes_of_another_kind_or_not_calibrated_are_not_shared() {
    let start = |from: &CalibrationSession, kind: &str, shared| CalibrationSession::new(config_by_id(kind).unwrap()).start_on_axes_of(from, shared);
    assert!(!start(&xy(), "bar", SharedAxes::Both));
    assert!(!start(&xy(), "pie", SharedAxes::Along));
    assert!(!start(&xy(), "xy", SharedAxes::None));
    assert!(!start(&CalibrationSession::new(config_by_id("xy").unwrap()), "xy", SharedAxes::Along));
    // every pair either shares both ways or not at all, and a kind shares with itself where it has two axes
    let all = all_axes_type_configs();
    for a in &all {
        for b in &all {
            assert_eq!(can_share_axes(a, b), can_share_axes(b, a), "{} {}", a.id, b.id);
        }
    }
    assert!(can_share_axes(&config_by_id("bar").unwrap(), &config_by_id("categorical").unwrap()));
}

#[test]
fn the_graphs_of_a_figure_are_saved_over_one_picture() {
    let clock = Clock::new(1.7e12, &Utc);
    let (one, two, other) = (xy(), beside(&xy(), "xy", SharedAxes::Both), bars());
    let png = |b: &str| format!("data:image/png;base64,{b}");
    let place = |picture, name: &str| Some(GraphPlace { picture, figure: None, name: name.into() });
    let f = |name: &str, session, image: String, graph| FigureToSave { name: name.into(), session, image_data_url: image, image_file_name: None, measures: None, provenance: None, graph, source: Default::default() };
    let figures = [f("Left", &one, png("AAAA"), place(0, "Left")), f("Right", &two, png("AAAA"), place(0, "Right")), f("Bars", &other, png("AAAA"), None)];
    let zip = serialize_multi_figure_zip(&serialize_multi_figure_project(&figures, 1.0, None, None).unwrap(), &clock).unwrap();
    let text = String::from_utf8_lossy(&zip);
    // each entry is named twice in a zip: before its bytes and in the list at the end
    assert_eq!(text.matches("figures/0/image.png").count(), 2);
    assert_eq!(text.matches("figures/1/image.png").count(), 0);
    assert_eq!(text.matches("figures/2/image.png").count(), 2);
    let m = deserialize_multi_figure_zip(&zip, &clock).unwrap();
    assert_eq!(m.figures.iter().map(|f| f.graph.clone()).collect::<Vec<_>>(), [place(0, "Left"), place(0, "Right"), None]);
    assert!(m.figures.iter().all(|f| f.project.image_data_url == png("AAAA")));
}

#[test]
fn a_file_of_several_graphs_names_each() {
    let s = |title: Option<&str>| TableSection { title: title.map(str::to_string), header: vec![], rows: vec![] };
    let titles: Vec<_> = titled_by_graph("Right", vec![s(None), s(Some("Measurements"))]).into_iter().map(|s| s.title.unwrap()).collect();
    assert_eq!(titles, ["Right", "Right: Measurements"]);
    let j: serde_json::Value = serde_json::from_str(&graphs_json(&[("Left".into(), "xy".into(), "[1,2]".into()), ("Right".into(), "bar".into(), "{\"a\":1}".into())])).unwrap();
    assert_eq!(j, serde_json::json!({"graphs": [{"graph": "Left", "graphType": "xy", "data": [1, 2]}, {"graph": "Right", "graphType": "bar", "data": {"a": 1}}]}));
}

/// Broken axes (3.6): a break belongs to its axis, so it goes where the axis goes.
#[test]
fn a_break_goes_with_the_axis_it_is_on() {
    let mut from = CalibrationSession::new(config_by_id("xy").unwrap());
    from.set_option("isBrokenX", "true");
    from.set_option("isBrokenY", "true");
    let places = [(100.0, 400.0, "0"), (200.0, 400.0, "10"), (100.0, 400.0, "0"), (100.0, 300.0, "10"), (250.0, 400.0, ""), (300.0, 400.0, "100"), (400.0, 400.0, "120"), (100.0, 250.0, ""), (100.0, 200.0, "500"), (100.0, 100.0, "600")];
    for (x, y, v) in places {
        from.handle_calibration_click(x, y);
        if !v.is_empty() {
            from.confirm_calibration_values(&[v.to_string()]);
        }
    }
    assert!(from.is_calibrated() || from.run_calibration(), "{:?}", from.get_calibration_error());
    let at = |s: &CalibrationSession| s.get_axes().unwrap().pixel_to_data(350.0, 150.0);
    assert_eq!(at(&from), [110.0, 550.0]);
    let mut both = beside(&from, "xy", SharedAxes::Both);
    assert_eq!(at(&both), [110.0, 550.0]);
    // its own Y axis: X's break comes along, Y's does not
    let along = beside(&from, "xy", SharedAxes::Along);
    assert_eq!(along.get_steps().len(), 7);
    assert_eq!(along.get_current_step().unwrap().key, "y1");
    // the first graph's break is corrected: the other follows
    let was = from.standing();
    from.choose_step("xpast2");
    from.handle_calibration_click(400.0, 400.0);
    from.confirm_calibration_values(&["140".to_string()]);
    assert!(from.is_calibrated() || from.run_calibration());
    assert!(both.follow_axes(&was, &from));
    assert_eq!(at(&both), [120.0, 550.0]);
}
