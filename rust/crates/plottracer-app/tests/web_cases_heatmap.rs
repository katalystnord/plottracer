//! Today's cases for the heatmap's grid, cells, table and export, the hidden marks, spans, stacked bars and levels.
mod driver;
mod web;
use driver::*;
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::Queryable;
use serde_json::Value;
use web::folder;

/// The weld figure: two value axes, unequal cells. `named`: the axes said to hold categories.
fn calibrated(sample: &str, named: &[&str], columns: Option<(&str, &str)>) -> (App, Value) {
    let t = truth(sample);
    let mut a = App::over("Heatmap", sample);
    let k = &t["calibration"]["anchors"];
    a.mark(px(&k["y2"]), px(&k["x2"]));
    for axis in named {
        let y = a.0.get_by_label(axis).rect().center().y;
        let at = a.0.query_all_by_role_and_label(Role::RadioButton, "Categories").map(|n| n.rect().center()).min_by(|p, q| (p.y - y).abs().total_cmp(&(q.y - y).abs())).unwrap();
        a.press_at(at, 1);
    }
    walk(&mut a, &t, columns, None);
    a.calibrate();
    (a, t)
}

/// Answer the card's steps up to this one, or all.
fn walk(a: &mut App, t: &Value, columns: Option<(&str, &str)>, up_to: Option<&str>) {
    let k = &t["calibration"]["anchors"];
    while let Some(s) = a.w().session.get_current_step().filter(|s| up_to != Some(s.key.as_str())) {
        if s.key == "k1" {
            a.drag(px(&k["k1"]), px(&k["k2"]));
            continue;
        }
        let count = |axis: &str| match columns {
            Some((c, r)) => (if axis == "x" { c } else { r }).to_string(),
            None => (t["grid"][axis].as_array().unwrap().len() - 1).to_string(),
        };
        let values: Vec<String> = s
            .value_fields
            .iter()
            .map(|f| match f.label.as_str() {
                "Columns" => count("x"),
                "Rows" => count("y"),
                _ => k[&s.key]["value"].to_string(),
            })
            .collect();
        a.step(&s.key, px(&k[&s.key]), &values.iter().map(String::as_str).collect::<Vec<_>>());
    }
}

fn weld() -> (App, Value) {
    calibrated("heatmap-weld-temperature", &[], None)
}

fn cells(a: &App) -> usize {
    a.w().heatmap.cells.len()
}

fn columns(a: &App) -> usize {
    a.w().shown_grid().unwrap().x_dividers.len() - 1
}

fn handle(a: &App, id: &str) -> (f64, f64) {
    let (_, handles) = a.w().grid_handles();
    let h = handles.iter().find(|m| m.id == id).expect("a handle");
    (h.x, h.y)
}

#[test]
fn a_boundary_added_or_dragged_after_reading_reads_the_cells_again() {
    let (mut a, t) = weld();
    a.press("Read cells");
    let n = t["cells"].as_array().unwrap().len();
    let (c, rows) = (t["grid"]["x"].as_array().unwrap().len() - 1, t["grid"]["y"].as_array().unwrap().len() - 1);
    assert_eq!(cells(&a), n);
    a.assert_says(&format!("{n} cells read"));
    a.press("Unfold calibration");
    a.press("+ Column boundary");
    a.assert_says(&format!("Calibration declares {c} columns"));
    a.assert_says("Column boundary at x = ");
    assert_eq!((columns(&a), cells(&a)), (c + 1, (c + 1) * rows));
    a.press("Remove");
    a.assert_silent("Calibration declares");
    assert_eq!((columns(&a), cells(&a)), (c, n));
    a.press("+ Row boundary");
    a.assert_says("Row boundary at y = ");
    a.press("Detect grid");
    assert_eq!((columns(&a), cells(&a)), (c, n));
    let was = a.w().cell(0, 0).unwrap().x_max;
    let h = handle(&a, "hmx:1");
    a.drag(h, (h.0 + 12.0, h.1 + 60.0));
    assert!(a.w().cell(0, 0).unwrap().x_max > was);
    assert_eq!(cells(&a), n);
    assert!(a.calibrated());
    // it stays on its axis: nothing is where the mouse let go
    let at = handle(&a, "hmx:1");
    close(at.1, h.1, 0.01);
    a.undo();
    close(a.w().cell(0, 0).unwrap().x_max, was, 1e-9);
}

#[test]
fn undo_takes_back_the_reading_and_keeps_the_grid_and_a_laid_grid_says_so() {
    let (mut a, _) = weld();
    let was = a.w().shown_grid().unwrap().x_dividers;
    a.press("Read cells");
    a.undo();
    assert_eq!(a.w().shown_grid().unwrap().x_dividers, was);
    let (mut a, _) = weld();
    a.press("Overlay even grid");
    a.assert_says("CHOSEN");
    a.press("Read cells");
    a.press("Unfold calibration");
    a.assert_says("CHOSEN");
}

#[test]
fn a_saved_heatmap_reopens_with_its_grid_its_cells_and_the_person_s_own_value() {
    let at = folder("heat").join("p.zip");
    let (mut a, _) = weld();
    a.press("Read cells");
    let c = a.0.get_by_label_contains("Cell C2 R1:").rect().center();
    a.press_at(c, 1);
    a.double("Value of C2 R1, picked cell");
    a.enter("400");
    let values = |a: &App| a.w().heatmap.cells.iter().map(|c| c.value.unwrap()).collect::<Vec<_>>();
    let (grid, was) = (a.w().shown_grid().unwrap(), values(&a));
    a.save_to(&at);
    let mut a = App::web_empty();
    a.reopen(&at);
    let g = a.w().shown_grid().unwrap();
    assert_eq!((g.x_dividers, g.y_dividers), (grid.x_dividers, grid.y_dividers));
    for (g, w) in values(&a).iter().zip(&was) {
        close(*g, *w, 1e-9);
    }
    assert!(a.has("[400"));
}

#[test]
fn an_export_is_rounded_as_the_figure_can_be_read() {
    let at = folder("rounded").join("h.csv");
    let (mut a, t) = weld();
    a.press("Read cells");
    a.export("CSV (.csv)", &at);
    let csv = std::fs::read_to_string(at).unwrap();
    assert!(csv.contains("Colour key"));
    let long = csv.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter(|n| n.split_once('.').is_some_and(|(_, d)| d.len() > 4)).collect::<Vec<_>>();
    assert!(long.is_empty(), "{long:?}");
    assert!(csv.lines().filter(|l| l.starts_with('C') && l.contains(",R")).count() >= t["cells"].as_array().unwrap().len());
}

#[test]
fn names_go_into_the_table_and_the_export_and_only_a_named_axis_takes_them() {
    let at = folder("names").join("h.csv");
    let (mut a, _) = calibrated("heatmap-weld-temperature", &["X axis", "Y axis"], None);
    a.press("Read cells");
    for (c, n) in [(1, "BRCA1"), (3, "EGFR, mut")] {
        a.double(&format!("Column {c} name"));
        a.enter(n);
    }
    a.double("Row 1 name");
    a.enter("bottom");
    a.export("CSV (.csv)", &at);
    let csv = std::fs::read_to_string(at).unwrap();
    assert!(csv.contains("x label,y label,x min"), "{csv}");
    assert!(csv.lines().any(|l| l.starts_with("C1,R1,BRCA1,bottom,")), "{csv}");
    assert!(csv.contains("\"EGFR, mut\""));
    let (mut a, _) = calibrated("heatmap-weld-temperature", &["Y axis"], None);
    assert!(a.greyed("Read column names") && !a.greyed("Read row names"));
    a.press("Read cells");
    assert!(!a.has("Column 1 name") && a.has("Row 1 name"));
}

#[test]
fn picking_a_cell_moves_nothing_and_an_editor_left_alone_records_nothing() {
    let (mut a, _) = weld();
    a.press("Read cells");
    let at = |a: &App| a.0.get_by_label_contains("Cell C3 R2:").rect().center();
    let was = at(&a);
    a.press_at(was, 1);
    assert_eq!(at(&a), was);
    a.assert_says("C3");
    let v = a.w().cell(2, 1).unwrap().value;
    a.double("Value of C3 R2, picked cell");
    a.key(Key::Enter);
    assert_eq!(a.w().cell(2, 1).unwrap().value, v);
    assert!(!a.has("[") || !a.has("user edited value"));
}

#[test]
fn the_colour_ruler_gives_a_cell_s_value_and_only_the_colour_where_there_is_no_key() {
    let (mut a, t) = weld();
    let c = &t["cells"][0];
    let g = |axis: &str, i: usize| t["grid"][axis][i].as_f64().unwrap();
    let k = &t["calibration"]["anchors"];
    let along = |p: &str, q: &str, v: f64, axis: usize| {
        let at = |s: &str| [px(&k[s]).0, px(&k[s]).1][axis];
        let val = |s: &str| k[s]["value"].as_f64().unwrap();
        at(p) + (v - val(p)) / (val(q) - val(p)) * (at(q) - at(p))
    };
    let at = (along("x1", "x2", (g("x", 0) + g("x", 1)) / 2.0, 0), along("y1", "y2", (g("y", 0) + g("y", 1)) / 2.0, 1));
    a.press("Measure");
    a.press("Colour");
    a.assert_says("colour key");
    a.click(at.0, at.1);
    let said = a.w().measure_views()[0].clone();
    let text = format!("{said:?}");
    let v: f64 = text.split('[').nth(1).and_then(|s| s.split(']').next()).unwrap_or_else(|| panic!("{text}")).parse().unwrap();
    close(v, c["value"].as_f64().unwrap(), 8.0);
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.press("Measure");
    a.press("Colour");
    a.assert_says("no colour key");
    a.click(400.0, 300.0);
    assert_eq!(a.w().measures.list.len(), 1);
    a.assert_silent("[");
}

#[test]
fn a_miss_is_reported_and_the_last_two_boundaries_stay() {
    let (mut a, _) = calibrated("heatmap-weld-temperature", &[], Some(("15", "4")));
    a.press("Detect grid");
    a.assert_says("of the 14 boundaries");
    a.assert_says("by hand");
    let (mut a, _) = calibrated("heatmap-weld-temperature", &[], Some(("1", "1")));
    let h = handle(&a, "hmx:0");
    a.click(h.0, h.1);
    a.assert_says("Column boundary at x = ");
    assert!(a.greyed("Remove"));
    a.press("Data extraction");
    for t in ["Find lines", "Colour trace", "Fill a region", "Follow guide points", "Place points", "Split a line"] {
        assert!(a.greyed(t), "{t}");
    }
}

fn two() -> App {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tap(200.0, 200.0);
    a.tap(260.0, 170.0);
    a
}

#[test]
fn hidden_marks_grey_the_tools_that_need_them_and_nothing_moves_unseen() {
    let mut a = two();
    let was = a.points();
    a.press("Hide all marks on the figure (H)");
    let tools = ["Calibrate", "Data extraction", "Measure"];
    for t in tools {
        assert!(a.greyed(t), "{t}");
    }
    for _ in 0..8 {
        a.key(Key::ArrowRight);
    }
    a.tap(320.0, 220.0);
    a.press("Marks hidden - click to show them (H)");
    assert_eq!(a.points(), was);
    for t in tools {
        assert!(!a.greyed(t), "{t}");
    }
}

#[test]
fn a_span_has_an_error_at_each_end() {
    let mut a = App::web("Span chart");
    a.calibrate_bars(4);
    a.assert_says("opposite corner");
    a.pull((150.0, 300.0), (150.0, 250.0));
    a.assert_number_in(0, 2, 3.33);
    a.assert_number_in(0, 3, 5.0);
    a.assert_silent("does not reach the baseline");
    a.press("Error bars (add to a traced series)");
    a.type_in("Name", "SD");
    a.pull((150.0, 250.0), (150.0, 235.0));
    a.pull((150.0, 300.0), (150.0, 285.0));
    let s = a.sheet();
    for (head, v) in [("Min SD upper", 3.83), ("Max SD upper", 5.5)] {
        let c = s.columns.iter().position(|c| c.title.contains(head)).unwrap_or_else(|| panic!("no {head} in {:?}", s.columns.iter().map(|c| c.title.clone()).collect::<Vec<_>>()));
        close(s.cell(0, c).text.parse().unwrap(), v, 0.05);
    }
}

#[test]
fn a_level_is_kept_for_each_line() {
    let mut a = App::web("XY");
    assert_eq!(a.count(Role::TextInput, "Level"), 0);
    drop(a);
    a = App::web("Contour");
    a.calibrate_standard();
    for (x, y) in [(150.0, 200.0), (250.0, 180.0), (350.0, 210.0)] {
        a.tap(x, y);
    }
    a.type_in("Level", "lots");
    a.assert_says("not a number");
    a.type_in("Level", "0.4");
    a.assert_silent("not a number");
    let level = |a: &App| a.w().session.get_contour_level(a.w().session.get_active_dataset_index() as i64).map(|l| l.value);
    assert_eq!(level(&a), Some(0.4));
    a.press("+ Add");
    assert_eq!(level(&a), None);
    a.pick_series(0);
    assert_eq!(level(&a), Some(0.4));
}

#[test]
fn a_mistyped_count_is_corrected_on_the_card_without_the_walk_again() {
    let t = truth("heatmap-weld-temperature");
    let k = &t["calibration"]["anchors"];
    let mut a = App::over("Heatmap", "heatmap-weld-temperature");
    a.mark(px(&k["y2"]), px(&k["x2"]));
    let right = |axis: &str| t["grid"][axis].as_array().unwrap().len() - 1;
    walk(&mut a, &t, Some(("7", &right("y").to_string())), Some("k1"));
    a.double("Cn \u{d7} R1 Columns");
    a.enter(&right("x").to_string());
    walk(&mut a, &t, None, None);
    a.calibrate();
    assert_eq!(columns(&a), right("x"));
}

#[test]
fn tab_goes_from_a_value_to_the_count_beside_it() {
    let t = truth("heatmap-weld-temperature");
    let k = &t["calibration"]["anchors"];
    let mut a = App::over("Heatmap", "heatmap-weld-temperature");
    a.mark(px(&k["y2"]), px(&k["x2"]));
    walk(&mut a, &t, None, Some("x2"));
    let at = px(&k["x2"]);
    a.click(at.0, at.1);
    a.0.event(egui::Event::Text("40".into()));
    a.0.run_steps(2);
    a.key(Key::Tab);
    a.0.event(egui::Event::Text("5".into()));
    a.0.run_steps(2);
    a.key(Key::Enter);
    assert_eq!(a.w().session.get_placed_points().get("x2").unwrap().values, ["40", "5"]);
}
