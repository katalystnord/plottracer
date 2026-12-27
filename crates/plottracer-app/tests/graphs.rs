//! Several graphs on one figure, driven as a user drives them: each test is a case of docs/v3.2-graphs-cases.md.

mod driver;

use driver::{px, repo, truth, App};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use plottracer_app::export_menu::Rendered;
use plottracer_engine::export_capability::ExportTarget;
use plottracer_engine::table_formats::TableFormat;
use serde_json::Value;
use std::path::PathBuf;

const XY: &str = "xy-stress-strain";
const BARS: &str = "bar-tensile-strength";

fn calibrated(kind: &str, sample: &str) -> App {
    let mut a = App::over(kind, sample);
    let t = truth(sample);
    a.mark((70.0, 40.0), (884.0, 635.0));
    while !a.w().session.is_calibrated() {
        match a.w().session.get_current_step() {
            Some(_) => a.walk_anchors(&t),
            None => a.calibrate(),
        }
    }
    a
}

fn undo(a: &mut App) {
    a.0.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    a.0.run_steps(3);
}

fn count(a: &App) -> usize {
    a.w().session.all_series().iter().map(|s| s.get_count()).sum()
}

/// XY with a second Y axis whose values are ten times the first's, a point on each graph.
fn two_y_axes() -> App {
    let mut a = calibrated("XY", XY);
    a.place(&[(300.0, 200.0)]);
    a.press("+ Add a graph");
    a.press("Add graph");
    let t = truth(XY);
    for k in ["y1", "y2"] {
        let anchor = &t["calibration"]["anchors"][k];
        let value = (anchor["value"].as_f64().unwrap() * 10.0).to_string();
        a.step(k, px(anchor), &[&value]);
    }
    a.calibrate();
    a.place(&[(340.0, 240.0), (380.0, 220.0)]);
    a
}

fn exported(a: &mut App, target: ExportTarget) -> String {
    match a.0.state_mut().w.render_export(target, false, false).unwrap() {
        Rendered::Text(t) => t,
        _ => panic!("no text"),
    }
}

fn folder(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("graphs");
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}

#[test]
fn a_figure_with_one_graph_shows_no_more_than_a_button() {
    let a = calibrated("XY", XY);
    assert!(a.has("+ Add a graph") && !a.has("Graph 1") && !a.has("Graphs on this figure".to_uppercase().as_str()));
}

#[test]
fn a_second_y_axis_keeps_the_x_axis_and_asks_for_the_y_values() {
    let mut a = calibrated("XY", XY);
    a.press("+ Add a graph");
    a.shot("graphs-01-form");
    for choice in ["Same X axis, its own Y axis", "The same axes", "Its own axes"] {
        assert!(a.has(choice), "{choice}");
    }
    let x_before = a.reads(300.0, 200.0)[0];
    a.press("Add graph");
    assert_eq!(a.w().session.get_current_step().unwrap().key, "y1");
    assert!(a.w().session.get_placed_points().has("x2"));
    let t = truth(XY);
    for k in ["y1", "y2"] {
        a.step(k, px(&t["calibration"]["anchors"][k]), &[&(t["calibration"]["anchors"][k]["value"].as_f64().unwrap() * 10.0).to_string()]);
    }
    a.calibrate();
    assert_eq!(a.reads(300.0, 200.0)[0], x_before);
    assert_eq!(a.w().graphs.list.len(), 2);
    a.shot("graphs-02-two-y-axes");
}

#[test]
fn a_line_over_bars_takes_their_axes_and_categories() {
    let mut a = calibrated("Bar", BARS);
    let categories = a.w().session.get_category_axis().get_category_count();
    a.press("+ Add a graph");
    let combo = a.0.get_by_role_and_label(Role::ComboBox, "Type of the new graph").rect().center();
    a.press_at(combo, 1);
    a.press("Line");
    assert!(a.has("Same category axis, its own value axis"));
    a.tick(Role::RadioButton, "The same axes");
    a.press("Add graph");
    assert_eq!(a.w().config_id, "categorical");
    assert!(a.w().session.is_calibrated());
    assert_eq!(a.w().session.get_category_axis().get_category_count(), categories);
    a.shot("graphs-03-line-over-bars");
}

#[test]
fn axes_that_cannot_be_shared_cannot_be_picked() {
    let mut a = App::over("XY", XY);
    a.press("+ Add a graph");
    a.tick(Role::RadioButton, "The same axes");
    a.press("Add graph");
    // not calibrated: the new graph has axes of its own
    assert!(a.w().session.get_placed_points().0.is_empty() && a.w().graphs.list.len() == 2);
}

#[test]
fn going_to_another_graph_brings_its_series_and_leaves_the_figure_where_it_was() {
    let mut a = two_y_axes();
    assert_eq!(count(&a), 2);
    let (view, y) = (a.w().view, a.reads(300.0, 200.0)[1]);
    a.tick(Role::RadioButton, "Graph 1");
    assert_eq!((count(&a), a.w().graphs.active), (1, 0));
    assert_eq!(a.w().view, view);
    driver::close(a.reads(300.0, 200.0)[1] * 10.0, y, 1e-6);
    a.shot("graphs-04-first-in-hand");
}

#[test]
fn undo_goes_back_to_the_graph_that_was_changed() {
    let mut a = two_y_axes();
    a.tick(Role::RadioButton, "Graph 1");
    undo(&mut a);
    assert_eq!((a.w().graphs.active, count(&a)), (1, 1), "the last point of graph 2 is gone, and it is in hand");
    a.0.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    a.0.run_steps(3);
    let all: usize = (0..2).map(|i| a.w().graph_points(i)).sum();
    assert_eq!(all, 3);
}

#[test]
fn the_points_of_every_graph_turn_with_the_picture_and_back() {
    let mut a = two_y_axes();
    let height = a.w().image.as_ref().unwrap().height as f64;
    let values = |a: &mut App| {
        a.0.state_mut().w.export_all = true;
        exported(a, ExportTarget::Table(TableFormat::Csv))
    };
    let before = values(&mut a);
    a.0.state_mut().w.edit_image(plottracer_engine::image_edit::ImageEditOp::RotateCw);
    a.0.run_steps(3);
    assert_eq!(values(&mut a), before, "the values are what they were");
    a.tick(Role::RadioButton, "Graph 1");
    let p = a.w().session.get_dataset().all_points()[0].clone();
    assert!((p.x - (height - 200.0)).abs() <= 1.5 && (p.y - 300.0).abs() <= 1.5, "{} {}", p.x, p.y);
    undo(&mut a);
    a.tick(Role::RadioButton, "Graph 1");
    let p = a.w().session.get_dataset().all_points()[0].clone();
    assert!((p.x - 300.0).abs() <= 1.0 && (p.y - 200.0).abs() <= 1.0, "{} {}", p.x, p.y);
}

#[test]
fn a_deleted_graph_is_asked_about_and_comes_back() {
    let mut a = two_y_axes();
    a.press("Delete graph");
    assert!(a.asked());
    a.say_yes();
    assert!(!a.w().graphs.several() && count(&a) == 1);
    undo(&mut a);
    assert_eq!((a.w().graphs.list.len(), a.w().graphs.active, count(&a)), (2, 1, 2));
}

#[test]
fn an_export_of_all_series_holds_every_graph_under_its_name() {
    let mut a = two_y_axes();
    let name = a.0.get_by_role_and_label(Role::TextInput, "Graph name").rect().center();
    a.press_at(name, 1);
    a.enter("Temperature");
    let one = exported(&mut a, ExportTarget::Table(TableFormat::Csv));
    assert!(!one.contains("Graph 1") && !a.w().export_is_whole(), "{one}");
    a.press("All graphs");
    let csv = exported(&mut a, ExportTarget::Table(TableFormat::Csv));
    let (first, second) = (csv.find("Graph 1").unwrap(), csv.find("Temperature").unwrap());
    assert!(first < second, "{csv}");
    assert!(a.w().export_is_whole());
    let j: Value = serde_json::from_str(&exported(&mut a, ExportTarget::Json)).unwrap();
    let names: Vec<_> = j["graphs"].as_array().unwrap().iter().map(|g| (g["graph"].as_str().unwrap(), g["graphType"].as_str().unwrap())).collect();
    assert_eq!(names, [("Graph 1", "xy"), ("Temperature", "xy")]);
    assert_eq!(a.w().graphs.active, 1, "the graph in hand is still in hand");
}

fn save(a: &mut App, to: &std::path::Path) {
    let bytes = a.w().project_to_save().unwrap().bytes().unwrap();
    std::fs::write(to, bytes).unwrap();
}

fn reopened(from: &std::path::Path) -> App {
    let mut a = App::over("XY", XY);
    a.0.state_mut().w.mark_clean();
    a.0.state_mut().open_path(from);
    a.0.run_steps(4);
    assert_eq!(a.w().error, None);
    a
}

#[test]
fn a_project_keeps_its_graphs_over_one_picture() {
    let mut a = two_y_axes();
    let to = folder("two.zip");
    a.tick(Role::RadioButton, "Graph 1");
    a.0.state_mut().w.export_all = true;
    let csv = exported(&mut a, ExportTarget::Table(TableFormat::Csv));
    save(&mut a, &to);
    let picture = std::fs::metadata(repo().join(format!("samples/{XY}.png"))).unwrap().len();
    assert!(std::fs::metadata(&to).unwrap().len() < picture * 2, "the picture is in the file once");
    let mut b = reopened(&to);
    assert!(!b.w().documents.figures.several(), "one figure");
    assert_eq!((b.w().graphs.active, b.w().graphs.list.len()), (0, 2));
    b.0.state_mut().w.export_all = true;
    assert_eq!(exported(&mut b, ExportTarget::Table(TableFormat::Csv)), csv);
}

#[test]
fn a_figure_of_several_keeps_its_graphs() {
    use plottracer_app::figures::PageOrigin;
    let mut a = two_y_axes();
    let page = (**a.w().image.as_ref().unwrap()).clone();
    a.0.state_mut().w.another_figure(page, PageOrigin { name: None, page: 1, page_transform: None });
    a.0.run_steps(3);
    assert!(!a.w().graphs.several(), "the new figure has one graph");
    assert!(a.w().documents.figures.several());
    a.0.state_mut().w.switch_to_figure(0);
    a.0.run_steps(3);
    assert_eq!((a.w().graphs.list.len(), count(&a)), (2, 2));
    // a figure not calibrated yet cannot be saved: give it back
    a.0.state_mut().w.switch_to_figure(1);
    a.0.state_mut().w.remove_figure();
    assert_eq!((a.w().graphs.list.len(), a.w().documents.figures.several()), (2, false));
}

#[test]
fn a_new_graph_is_given_its_type_without_a_question() {
    let mut a = two_y_axes();
    a.press("+ Add a graph");
    a.tick(Role::RadioButton, "Its own axes");
    a.press("Add graph");
    assert_eq!(a.w().graphs.active_name(), Some("Graph 3"));
    a.0.state_mut().w.request_type("pie");
    assert!(!a.asked() && a.w().config_id == "pie", "nothing would be lost");
    a.tick(Role::RadioButton, "Graph 2");
    a.0.state_mut().w.request_type("pie");
    assert!(a.asked());
}

/// Case 23: a second Y axis over the same X is in the table at common X values, whichever graph is in hand.
#[test]
fn one_table_at_common_x_values_holds_the_graphs_on_one_x_axis() {
    use plottracer_engine::common_x::XValues;
    let mut a = two_y_axes();
    let csv = ExportTarget::Table(TableFormat::Csv);
    a.0.state_mut().w.export_all = true;
    a.0.state_mut().w.export_x = XValues::EverySeries;
    let table = exported(&mut a, csv);
    let mut lines = table.lines();
    assert_eq!(lines.next().unwrap(), "X,Graph 1: Series 1 Y,Graph 2: Series 1 Y", "{table}");
    let rows: Vec<Vec<&str>> = lines.map(|l| l.split(',').collect()).collect();
    assert!(rows.len() == 3 && !rows[0][1].is_empty() && rows[0][2].is_empty() && rows[1][1].is_empty() && !rows[1][2].is_empty(), "{table}");
    a.0.state_mut().w.switch_to_graph(0);
    a.0.state_mut().w.export_x = XValues::EverySeries;
    assert_eq!(exported(&mut a, csv), table);
    // of one graph alone when that is what is asked for
    a.0.state_mut().w.export_all = false;
    assert_eq!(exported(&mut a, csv).lines().next().unwrap(), "X,Series 1 Y");
    a.0.state_mut().w.export_all = true;
    a.press("Export");
    a.shot("graphs-common-x");
}

/// Rows at common X values are asked for one graph; every graph in a file is its record.
#[test]
fn all_graphs_are_written_as_recorded_whatever_rows_were_chosen_on_another_graph() {
    use plottracer_engine::common_x::XValues;
    let mut a = two_y_axes();
    let csv = ExportTarget::Table(TableFormat::Csv);
    a.0.state_mut().w.export_all = true;
    let recorded = exported(&mut a, csv);
    a.press("+ Add a graph");
    a.tick(Role::RadioButton, "Its own axes");
    a.press("Add graph");
    a.0.state_mut().w.export_x = XValues::Step(0.001);
    assert_eq!(exported(&mut a, csv), recorded);
    assert!(a.w().export_is_whole());
}

/// X2 of the first graph is typed again: what stands on the same X axis goes with it, in one step.
#[test]
fn correcting_a_shared_x_axis_reaches_every_graph_on_it() {
    let mut a = two_y_axes();
    a.tick(Role::RadioButton, "Graph 1");
    let (x, y) = (a.reads(300.0, 200.0)[0], a.reads(300.0, 200.0)[1]);
    let p = a.w().session.get_placed_points().get("x2").unwrap().clone();
    let twice = (p.values[0].parse::<f64>().unwrap() * 2.0).to_string();
    a.0.state_mut().w.choose_step("x2");
    a.0.state_mut().w.canvas_click(p.px, p.py);
    a.0.state_mut().w.value_inputs[0] = twice;
    a.0.state_mut().w.confirm_value();
    a.0.run_steps(2);
    a.calibrate();
    let now = a.reads(300.0, 200.0);
    assert!((now[0] - x).abs() > 0.1 * x && now[1] == y, "{now:?} {x}");
    assert!(a.w().notice.as_ref().is_some_and(|n| n.contains("\u{201c}Graph 2\u{201d}")), "{:?}", a.w().notice);
    a.tick(Role::RadioButton, "Graph 2");
    assert_eq!(a.reads(300.0, 200.0)[0], now[0]);
    driver::close(a.reads(300.0, 200.0)[1], y * 10.0, 1e-6);
    // and back
    while a.w().can_undo() {
        undo(&mut a);
        if a.w().session.is_calibrated() && a.w().graphs.several() && a.reads(300.0, 200.0)[0] == x {
            break;
        }
    }
    for g in ["Graph 1", "Graph 2"] {
        a.tick(Role::RadioButton, g);
        assert_eq!(a.reads(300.0, 200.0)[0], x, "{g}");
    }
}

#[test]
fn a_graph_not_calibrated_yet_does_not_keep_the_others_from_being_saved() {
    let mut a = two_y_axes();
    a.press("+ Add a graph");
    a.tick(Role::RadioButton, "Its own axes");
    a.press("Add graph");
    let p = a.w().project_to_save().unwrap();
    assert!(p.left_out.as_ref().is_some_and(|l| l.contains("\u{201c}Graph 3\u{201d}")), "{:?}", p.left_out);
    let to = folder("without.zip");
    std::fs::write(&to, p.bytes().unwrap()).unwrap();
    let b = reopened(&to);
    assert_eq!((b.w().graphs.list.len(), b.w().graph_points(0) + b.w().graph_points(1)), (2, 3));
}

/// With the new graph left out there is one: the file is that of a figure with one graph.
#[test]
fn a_project_without_the_graph_not_calibrated_is_an_ordinary_one() {
    let mut a = calibrated("XY", XY);
    a.place(&[(300.0, 200.0)]);
    let files = |a: &App| {
        let bytes = a.w().project_to_save().unwrap().bytes().unwrap();
        let mut names = Vec::new();
        for (i, _) in bytes.windows(4).enumerate().filter(|(_, w)| *w == b"PK\x01\x02") {
            let n = u16::from_le_bytes([bytes[i + 28], bytes[i + 29]]) as usize;
            names.push(String::from_utf8_lossy(&bytes[i + 46..i + 46 + n]).into_owned());
        }
        names
    };
    let was = files(&a);
    a.press("+ Add a graph");
    a.press("Add graph");
    assert!(!a.w().session.is_calibrated());
    assert_eq!(files(&a), was);
}
