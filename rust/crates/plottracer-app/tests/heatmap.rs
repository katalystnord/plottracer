//! The heatmap from its first prompt to a corrected cell, over the three bundled figures: two value axes with unequal
//! cells, two category axes under a log key, and one of each.

mod driver;

use driver::{close, px, truth, App};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use serde_json::Value;

fn open(sample: &str) -> (App, Value) {
    let t = truth(sample);
    let mut a = App::over("Heatmap", sample);
    let k = &t["calibration"]["anchors"];
    let (from, to) = ((px(&k["y2"]).0, px(&k["y2"]).1), px(&k["x2"]));
    a.mark(from, to);
    for (axis, name) in [("x", "X axis"), ("y", "Y axis")] {
        if t["axes"][axis]["kind"] == "category" {
            category(&mut a, name);
        }
    }
    if t["axes"]["value"]["log"] == true {
        // three rows offer Log: the last is the key's
        let at = a.0.query_all_by_role_and_label(Role::CheckBox, "Log").map(|n| n.rect().center()).max_by(|p, q| p.y.total_cmp(&q.y)).unwrap();
        a.press_at(at, 1);
    }
    (a, t)
}

/// Say that this axis holds categories: the radio beside the axis's name.
fn category(a: &mut App, axis: &str) {
    let y = a.0.get_by_label(axis).rect().center().y;
    let at = a.0.query_all_by_role_and_label(Role::RadioButton, "Categories").map(|n| n.rect().center()).min_by(|p, q| (p.y - y).abs().total_cmp(&(q.y - y).abs())).unwrap();
    a.press_at(at, 1);
}

/// Walk to Calibrate: the axes, then the key's two corners in one drag, and its two labels.
fn calibrate(a: &mut App, t: &Value) {
    let k = &t["calibration"]["anchors"];
    while let Some(s) = a.w().session.get_current_step() {
        if s.key == "k1" {
            a.shot("heat-key-prompt");
            a.drag(px(&k["k1"]), px(&k["k2"]));
            assert!(a.w().session.get_placed_points().has("k2"), "one drag gives both corners");
            continue;
        }
        // the last column's and row's step also asks how many there are; a category axis asks only that
        let count = |axis: &str| (t["grid"][axis].as_array().unwrap().len() - 1).to_string();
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
    a.calibrate();
}

fn cell_of<'a>(t: &'a Value, col: usize, row: usize) -> &'a Value {
    let n = t["grid"]["x"].as_array().unwrap().len() - 1;
    &t["cells"][row * n + col]
}

fn grid_is(a: &App, t: &Value) {
    let g = a.w().shown_grid().expect("a grid");
    for (got, want) in [(&g.x_dividers, &t["grid"]["x"]), (&g.y_dividers, &t["grid"]["y"])] {
        let want: Vec<f64> = want.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        assert_eq!(got.len(), want.len(), "{got:?}");
        let span = want[want.len() - 1] - want[0];
        for (g, w) in got.iter().zip(&want) {
            close(*g, *w, span * 0.006);
        }
    }
}

fn cells_are(a: &App, t: &Value, within: f64) {
    let log = t["axes"]["value"]["log"] == true;
    let (lo, hi) = (t["axes"]["value"]["min"].as_f64().unwrap(), t["axes"]["value"]["max"].as_f64().unwrap());
    assert_eq!(a.w().heatmap.cells.len(), t["cells"].as_array().unwrap().len());
    for c in &a.w().heatmap.cells {
        let want = cell_of(t, c.col, c.row)["value"].as_f64().unwrap();
        let got = c.value.expect("a value");
        let off = if log { (got / want).ln().abs() / (hi / lo).ln() } else { (got - want).abs() / (hi - lo) };
        assert!(off < within, "C{} R{}: {got}, drawn from {want}", c.col + 1, c.row + 1);
    }
}

#[test]
fn unequal_cells_between_two_value_axes() {
    let (mut a, t) = open("heatmap-weld-temperature");
    calibrate(&mut a, &t);
    // Calibrate looks for the grid at once, and the card stays for the next step
    grid_is(&a, &t);
    a.shot("heat-weld-grid");
    assert!(a.w().calib_expanded && a.has("Both axes are value axes"));
    a.press("Read cells");
    assert!(!a.w().calib_expanded);
    cells_are(&a, &t, 0.01);
    a.shot("heat-weld-cells");
}

#[test]
fn a_log_key_between_two_category_axes_and_names_typed_in_the_cells_table() {
    let (mut a, t) = open("heatmap-assay-log");
    calibrate(&mut a, &t);
    grid_is(&a, &t);
    a.press("Read cells");
    cells_are(&a, &t, 0.01);
    a.double("Column 2 name");
    a.enter("BMS-27");
    a.double("Row 1 name");
    a.enter("HeLa");
    let c = a.w().cell(1, 0).unwrap();
    assert_eq!((c.x_label.as_str(), c.y_label.as_str()), ("BMS-27", "HeLa"));
    a.shot("heat-assay-named");
    a.0.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    a.0.run_steps(3);
    assert_eq!(a.w().cell(1, 0).unwrap().y_label, "", "each name is its own undo step");
    assert_eq!(a.w().cell(1, 0).unwrap().x_label, "BMS-27");
    a.press("Table");
    a.shot("heat-assay-table");
}

#[test]
fn a_value_axis_beside_a_category_axis_with_an_even_grid_and_moved_boundaries() {
    let (mut a, t) = open("heatmap-timecourse");
    calibrate(&mut a, &t);
    grid_is(&a, &t);
    let detected = a.w().shown_grid().unwrap();
    a.press("Overlay even grid");
    assert!(a.has("these boundaries are CHOSEN"));
    let even = a.w().shown_grid().unwrap();
    assert_ne!(even.x_dividers, detected.x_dividers, "time is not evenly spaced here");
    a.shot("heat-time-even");
    let n = even.x_dividers.len();
    a.press("+ Column boundary");
    assert_eq!(a.w().shown_grid().unwrap().x_dividers.len(), n + 1);
    a.press("Remove");
    assert_eq!(a.w().shown_grid().unwrap().x_dividers.len(), n);
    a.press("Detect grid");
    grid_is(&a, &t);
    // a boundary's handle beside the plot is dragged along its axis
    let (_, handles) = a.w().grid_handles();
    let h = handles.iter().find(|m| m.id == "hmx:3").expect("a handle").clone();
    a.drag((h.x, h.y), (h.x + 30.0, h.y + 40.0));
    let moved = a.w().shown_grid().unwrap().x_dividers[3];
    close(moved, 4.0 + 30.0 / (871.69 - 132.78) * 24.0, 0.1);
}

fn read(sample: &str) -> (App, Value) {
    let (mut a, t) = open(sample);
    calibrate(&mut a, &t);
    a.press("Read cells");
    (a, t)
}

#[test]
fn cells_are_picked_in_the_matrix_and_on_the_figure() {
    let (mut a, _) = read("heatmap-assay-log");
    let cell = |a: &App, c: usize, r: usize| {
        let name = format!("Cell C{c} R{r}:");
        a.0.get_by_label_contains(&name).rect().center()
    };
    let at = cell(&a, 2, 3);
    a.press_at(at, 1);
    assert_eq!(a.w().picked_cell(), Some((1, 2)));
    a.shot("heat-picked");
    // the same cell again puts it down
    a.press_at(at, 1);
    assert_eq!(a.w().picked_cell(), None);
    a.press("Column C2");
    assert_eq!(a.w().heatmap.picked.len(), 5);
    let row = a.0.get_by_role_and_label(Role::Button, "Row R1").rect().left_center() + egui::vec2(6.0, 0.0);
    a.press_with(row, Modifiers::SHIFT);
    assert_eq!(a.w().heatmap.picked.len(), 10, "a column of five and a row of six share one cell");
    // on the figure: a click takes the cell under it, a box every cell whose center is in it
    a.press("Select - Rectangle: Click a point, or drag a box. Click for more modes; Del removes, arrows nudge.");
    let w = (885.0 - 87.78) / 6.0;
    let h = (495.25 - 35.33) / 5.0;
    a.click(87.78 + 0.5 * w, 495.25 - 0.5 * h);
    assert_eq!(a.w().picked_cell(), Some((0, 0)));
    a.drag((87.78 + 0.2 * w, 495.25 - 0.2 * h), (87.78 + 1.8 * w, 495.25 - 1.8 * h));
    assert_eq!(a.w().heatmap.picked.len(), 4);
}

/// Whichever end of the y axis was clicked first, the matrix stands as the figure does. Today's app prints it upside
/// down when that was the top.
#[test]
fn the_matrix_stands_as_the_figure_does_when_the_rows_were_counted_from_the_top() {
    let (mut a, mut t) = open("heatmap-assay-log");
    let k = &mut t["calibration"]["anchors"];
    let (low, high) = (k["y1"]["py"].clone(), k["y2"]["py"].clone());
    for (name, at) in [("x1", &high), ("x2", &high), ("y1", &high), ("y2", &low)] {
        k[name]["py"] = at.clone();
    }
    calibrate(&mut a, &t);
    a.press("Read cells");
    let row = |n: &str| a.0.get_by_role_and_label(Role::Button, n).rect().center().y;
    assert!(row("Row R1") < row("Row R5"), "the figure's top row is the first");
    a.0.get_by_label_contains("Cell C1 R1: 6.");
}

#[test]
fn a_cell_read_by_the_user_takes_its_place_on_the_key_and_gives_it_back() {
    let (mut a, _) = read("heatmap-weld-temperature");
    let at = a.0.get_by_label_contains("Cell C2 R1:").rect().center();
    a.press_at(at, 1);
    let ours = a.w().cell(1, 0).unwrap().value.unwrap();
    let t0 = a.w().key_cursor().expect("the key shows where it reads").t;
    a.double("Value of C2 R1, picked cell");
    a.enter("400");
    let mine = a.w().cell(1, 0).unwrap().value.unwrap();
    close(mine, 400.0, 1.0);
    assert!(a.w().key_cursor().unwrap().t > t0);
    assert!(a.has("[400"), "the brackets say whose number it is");
    assert!(a.has("= user edited value"), "and a line under the table says what brackets mean");
    a.shot("heat-own-value");
    // off the key: refused in words, and the reading stands
    a.double("Value of C2 R1, picked cell");
    a.enter("90000");
    assert!(a.w().heatmap.value_error.is_some());
    close(a.w().cell(1, 0).unwrap().value.unwrap(), 400.0, 1.0);
    a.press("Reset to key");
    close(a.w().cell(1, 0).unwrap().value.unwrap(), ours, 1e-9);
    assert!(a.w().heatmap.value_error.is_none());
}

#[test]
fn the_key_s_own_marker_moves_the_picked_cell() {
    let (mut a, _) = read("heatmap-weld-temperature");
    let at = a.0.get_by_label_contains("Cell C1 R1:").rect().center();
    a.press_at(at, 1);
    let k = a.w().key_cursor().unwrap();
    let here = |t: f64| (k.from.x + (k.to.x - k.from.x) * t, k.from.y + (k.to.y - k.from.y) * t);
    a.shot("heat-key-marker");
    // dragged past the end of the key, it stops there
    a.drag(here(k.t), (here(1.0).0 + 60.0, here(1.0).1 + 30.0));
    close(a.w().key_cursor().unwrap().t, 1.0, 1e-9);
    close(a.w().cell(0, 0).unwrap().value.unwrap(), 780.0, 8.0);
    assert!(a.w().heatmap.drag_tint.is_none());
}

#[test]
fn a_moved_key_reads_every_cell_again_at_calibrate() {
    let (mut a, t) = read("heatmap-weld-temperature");
    let was = a.w().cell(4, 3).unwrap().value.unwrap();
    a.press("Unfold calibration");
    let k = px(&t["calibration"]["anchors"]["kv2"]);
    a.drag(k, (k.0 + 40.0, k.1));
    // a point that moved takes the calibration with it: Calibrate is asked for again
    assert!(!a.w().session.is_calibrated() && a.has("press Calibrate to build the axes"));
    a.calibrate();
    assert!(a.w().cell(4, 3).unwrap().value.unwrap() < was - 50.0, "200 is printed further along, so every value beyond it is lower");
}

#[test]
fn undo_returns_the_grid_that_was_there() {
    let (mut a, t) = open("heatmap-timecourse");
    calibrate(&mut a, &t);
    let was = a.w().shown_grid();
    a.press("Overlay even grid");
    a.0.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    a.0.run_steps(3);
    assert_eq!(a.w().shown_grid().map(|g| g.x_dividers), was.map(|g| g.x_dividers));
}

/// W4 of the 2026-12-23 review: every cell was laid out again in every frame.
#[test]
fn the_tables_are_laid_out_again_only_when_the_cells_change() {
    let (mut a, _) = read("heatmap-weld-temperature");
    for (button, other) in [("Table", "Matrix"), ("Matrix", "Table")] {
        a.press(button);
        assert!(a.has(other));
        let was = a.w().heatmap.plans_made;
        a.0.hover_at(egui::pos2(300.0, 300.0));
        a.0.run_steps(5);
        assert_eq!(a.w().heatmap.plans_made, was, "{button}");
    }
    let at = a.0.get_by_label_contains("Cell C2 R1:").rect().center();
    a.press_at(at, 1);
    let was = a.w().heatmap.plans_made;
    a.double("Value of C2 R1, picked cell");
    a.enter("400");
    assert!(a.w().heatmap.plans_made > was);
}
