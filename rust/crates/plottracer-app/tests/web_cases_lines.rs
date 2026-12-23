//! Today's cases for the legend, Find lines, Auto-extract, the Eraser, the settings and closing a card.
mod driver;
mod web;
use driver::*;
use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, PointerButton};
use egui_kittest::kittest::Queryable;
use plottracer_engine::tool_mode::ToolMode;
use serde_json::Value;
use web::{folder, P};

const ERASER: &str = "Erase - click a point, or drag a box over wrong bits to remove them from every line";
const SELECT: &str = "Select - Rectangle: Click a point, or drag a box. Click for more modes; Del removes, arrows nudge.";

fn vector(name: &str) -> (std::path::PathBuf, Value) {
    let at = repo().join("engine/__tests__/fixtures/vector").join(name);
    let t = at.with_extension("truth.json");
    (at, serde_json::from_str(&std::fs::read_to_string(t).unwrap()).unwrap())
}

fn names(a: &App) -> Vec<(String, usize)> {
    a.w().session.get_dataset_infos().into_iter().map(|i| (i.name, i.point_count)).collect()
}

/// A sample figure calibrated from its truth, over the window a person has.
fn sample(kind: &str, name: &str) -> (App, Value) {
    let t = truth(name);
    let mut a = App::web_over(kind, &repo().join(format!("samples/{name}.png")));
    let k = &t["calibration"]["anchors"];
    let (x1, x2, y2) = (px(&k["x1"]), px(&k["x2"]), px(&k["y2"]));
    a.mark((x1.0, y2.1), (x2.0, x1.1));
    let v = |s: &str| k[s]["value"].to_string();
    let at = |a: &App, p: (f64, f64)| a.of(p.0, p.1);
    let p = at(&a, x1);
    a.tap(p.0, p.1);
    a.say(&v("x1"));
    let p = at(&a, x2);
    a.tap(p.0, p.1);
    a.say_all(&[&v("x2"), &v("y1")]);
    let p = at(&a, y2);
    a.tap(p.0, p.1);
    a.say(&v("y2"));
    a.calibrate();
    (a, t)
}

/// Where a point of the truth stands in the figure.
fn place(t: &Value, p: &Value) -> (f64, f64) {
    let k = &t["calibration"]["anchors"];
    let n = |s: &str, f: &str| k[s][f].as_f64().unwrap();
    let (x, y) = (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap());
    (
        n("x1", "px") + (x - n("x1", "value")) * (n("x2", "px") - n("x1", "px")) / (n("x2", "value") - n("x1", "value")),
        n("y1", "py") + (y - n("y1", "value")) * (n("y2", "py") - n("y1", "py")) / (n("y2", "value") - n("y1", "value")),
    )
}

fn find_lines(a: &mut App, on: (f64, f64)) {
    a.tool("Find lines");
    a.press("Pick from image");
    a.click(on.0, on.1);
    let at = a.0.query_all_by_role_and_label(Role::Button, "Find lines").map(|n| n.rect().center()).max_by(|p, q| p.y.total_cmp(&q.y)).unwrap();
    a.press_at(at, 1);
    a.until("the lines", |a| !a.w().extraction.busy());
}

#[test]
fn the_legend_s_corners_move_only_while_its_card_is_open() {
    let mut a = App::web("XY");
    a.key(Key::Num3);
    a.assert_says("Legend - Mark legend");
    a.press("Mark legend");
    a.pull((600.0, 300.0), (800.0, 400.0));
    let legend = |a: &App| a.w().session.get_legend_region().map(|r| [r.x, r.y, r.width, r.height]);
    let was = legend(&a).expect("a legend");
    a.pull((800.0, 400.0), (820.0, 420.0));
    let moved = legend(&a).unwrap();
    assert_eq!(moved[..2], was[..2]);
    assert!(moved[2] > was[2] + 10.0 && moved[3] > was[3] + 10.0);
    a.key(Key::Num3);
    a.pull((820.0, 420.0), (850.0, 450.0));
    assert_eq!(legend(&a), Some(moved));
}

#[test]
fn a_drawn_bar_chart_is_read_from_its_rectangles_and_a_bar_off_the_baseline_is_said() {
    let (file, t) = vector("bars-floating.pdf");
    let n = |v: &Value| v.as_f64().unwrap();
    let img = |x: f64, y: f64| (x * 6.0, (216.0 - y) * 6.0);
    let mut a = App::web_over("Bar", &file);
    a.until("the drawing", |a| a.w().extraction.inputs.drawing.is_some());
    let b = &t["box"];
    a.mark(img(n(&b[0]), n(&b[3])), img(n(&b[2]), n(&b[1])));
    let (v0, v1) = (&t["value"][0], &t["value"][1]);
    let (from, to, count) = (n(&t["category"]["from"][0]), n(&t["category"]["to"][0]), n(&t["category"]["count"]));
    let half = (to - from) / (2.0 * count);
    let steps = [(img(n(&b[0]), n(&v0[1])), Some("0".to_string())), (img(n(&b[0]), n(&v1[1])), Some(v1[0].to_string())), (img(from + half, n(&b[1])), None), (img(to - half, n(&b[1])), Some(count.to_string()))];
    for (p, v) in steps {
        a.click(p.0, p.1);
        if let Some(v) = v {
            a.say(&v);
        }
    }
    a.calibrate();
    let h = |i: usize| n(&t["series"][0]["heights"][i]);
    a.tool("Colour trace");
    a.press("Pick from image");
    let on = img(from + half, n(&v0[1]) + (n(&v1[1]) - n(&v0[1])) * h(0) / n(&v1[0]) / 2.0);
    a.click(on.0, on.1);
    a.press("Trace");
    a.until("the trace", |a| !a.w().extraction.busy());
    a.assert_says("Read from the figure\u{2019}s drawing: placed 3 bars (one per drawn rectangle).");
    for (i, top) in [h(0), 1.5 + h(1), h(2)].into_iter().enumerate() {
        close(a.number(i, 2), top, 0.05);
    }
    a.assert_says("1 bar");
    a.assert_says("does not reach the baseline");
}

#[test]
fn a_gesture_armed_on_one_figure_is_put_down_when_another_is_opened() {
    let mut a = App::web("XY");
    a.calibrate_only();
    a.tool("Find lines");
    a.press("Find this line");
    a.assert_says("click the line to find");
    a.open_by("Open Image", &repo().join("samples/xy-stress-strain.png"));
    a.capture();
    a.assert_silent("click the line to find");
    a.assert_says("Mark the data area");
    assert!(a.area().is_none());
}

#[test]
fn a_name_that_is_taken_is_refused_where_it_was_typed() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.press("+ Add");
    a.type_in("Rename the series", "Series 1");
    let said = a.0.query_all_by_label_contains("Kept the previous name.").next().expect("said").rect();
    assert!(said.center().x < 400.0, "beside the card, not in the panel: {said:?}");
    assert_eq!(names(&a)[1].0, "Series 2");
}

#[test]
fn a_contour_line_clicked_all_the_way_round_closes_on_its_own_ink() {
    let (mut a, t) = sample("Contour", "contour-potential-energy");
    a.tool("Place points");
    let ring = t["series"].as_array().unwrap().iter().find(|s| s["closed"] == true).unwrap()["points"].as_array().unwrap();
    let clicks: Vec<(f64, f64)> = ring[..ring.len() - 6].iter().step_by(12).map(|p| place(&t, p)).collect();
    for p in &clicks {
        a.click(p.0, p.1);
    }
    a.until("the ring closes", |a| names(a)[0].1 == clicks.len() + 1);
}

#[test]
fn a_contour_line_found_is_cut_and_joined_again_and_levels_group_the_table() {
    let (mut a, t) = sample("Contour", "contour-potential-energy");
    let on = place(&t, &t["series"][0]["points"][5]);
    find_lines(&mut a, on);
    a.assert_says("7 lines found");
    a.assert_says("Undo removes the whole result");
    assert_eq!(names(&a).len(), 7);
    a.undo();
    assert_eq!(names(&a).len(), 1);
    a.press("Redo (Ctrl+Y or Ctrl+Shift+Z)");
    let before = names(&a);
    a.tool("Split a line");
    a.assert_says("click a line where it should be cut");
    let open = t["series"].as_array().unwrap().iter().map(|s| s["points"].as_array().unwrap()).find(|p| p[0] != p[p.len() - 1]).unwrap();
    let mid = place(&t, &open[open.len() / 2]);
    a.click(mid.0, mid.1);
    assert_eq!(names(&a).len(), 8);
    let i = a.w().session.get_active_dataset_index();
    let whole = before.iter().find(|n| n.0 == names(&a)[i].0).unwrap().1;
    a.choose("Join with", &names(&a)[7].0);
    assert_eq!(names(&a).len(), 7);
    assert_eq!(names(&a)[a.w().session.get_active_dataset_index()].1, whole, "the cut point is not doubled");
    for i in [2, 3] {
        a.pick_series(i);
        a.type_in("Level", "5");
    }
    let s = a.sheet();
    let groups: Vec<_> = s.heads[0].iter().map(|h| (h.text.clone(), h.span)).filter(|h| h.0.starts_with("Level")).collect();
    assert_eq!(groups.iter().find(|g| g.0 == "Level 5").expect("a group").1, 4, "{groups:?}");
    assert_eq!(groups.last().unwrap().0, "Level not set");
}

#[test]
fn a_whole_found_line_is_picked_by_its_heading_added_to_with_shift_and_deleted() {
    let (mut a, t) = sample("XY", "xy-dashed-release");
    let p = t["series"][0]["points"].as_array().unwrap();
    find_lines(&mut a, place(&t, &p[p.len() / 3]));
    let n = names(&a);
    assert!(n.len() > 4, "{n:?}");
    a.press("Pan");
    let head = |a: &App, name: &str| a.0.query_all_by_role_and_label(Role::ColumnHeader, name).next().unwrap_or_else(|| panic!("no heading {name}")).rect().center();
    let at = head(&a, &n[1].0);
    a.press_at(at, 1);
    assert_eq!((a.w().session.get_active_dataset_index(), a.mode()), (1, ToolMode::Select));
    a.assert_says(&format!("{} points selected", n[1].1));
    a.0.run_steps(30);
    let at = head(&a, &n[1].0);
    a.press_at(at, 1);
    a.assert_silent("points selected");
    a.0.run_steps(30);
    let at = head(&a, &n[1].0);
    a.press_at(at, 1);
    a.key(Key::Delete);
    assert_eq!(names(&a).len(), n.len() - 1);
    // the places left name only series that are there
    let left: Vec<String> = names(&a).into_iter().map(|n| n.0).collect();
    for p in a.w().extraction.places.iter().map(|p| a.w().place_text(p)) {
        for w in p.split("Series ").skip(1) {
            let digits: String = w.chars().take_while(char::is_ascii_digit).collect();
            assert!(digits.is_empty() || left.contains(&format!("Series {digits}")), "{p}: {left:?}");
        }
    }
    let n = names(&a);
    a.0.run_steps(30);
    let at = head(&a, &n[1].0);
    a.press_at(at, 1);
    a.0.run_steps(30);
    let at = head(&a, &n[2].0);
    a.0.hover_at(at);
    a.0.step();
    for pressed in [true, false] {
        a.0.event_modifiers(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::SHIFT }, Modifiers::SHIFT);
        a.0.step();
    }
    a.0.event(Event::ModifiersChanged(Modifiers::NONE));
    a.0.run_steps(3);
    a.assert_says(&format!("{} points selected", n[1].1 + n[2].1));
    a.key(Key::Delete);
    assert_eq!(names(&a).len(), n.len() - 2);
}

const FOUR: [P; 4] = [(200.0, 200.0), (250.0, 180.0), (320.0, 300.0), (360.0, 320.0)];

fn four() -> App {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.fold();
    a.undo();
    for p in FOUR {
        a.tap(p.0, p.1);
    }
    a
}

/// Two of the four points selected, then the Eraser taken.
fn two_and_the_eraser() -> App {
    let mut a = four();
    a.press(SELECT);
    a.pull((170.0, 150.0), (285.0, 230.0));
    a.assert_says("2 points selected");
    a.press(ERASER);
    a
}

#[test]
fn the_eraser_on_a_selected_point_takes_the_selection_and_on_another_only_that_one() {
    let mut a = two_and_the_eraser();
    assert_eq!(a.rows(), 4);
    a.assert_says("A click on a selected point removes the whole selection");
    a.tap(200.0, 200.0);
    assert_eq!(a.rows(), 2);
    a.ctrl(Key::Z);
    assert_eq!(a.rows(), 4);
    let mut a = two_and_the_eraser();
    a.tap(360.0, 320.0);
    assert_eq!(a.rows(), 3);
    a.key(Key::Delete);
    assert_eq!(a.rows(), 1);
}

#[test]
fn the_eraser_over_nothing_takes_nothing_and_over_a_bar_s_top_the_bar() {
    let mut a = four();
    a.press(ERASER);
    a.tap(300.0, 120.0);
    a.pull((420.0, 120.0), (470.0, 160.0));
    assert_eq!(a.rows(), 4);
    let mut a = App::web("Bar");
    a.calibrate_bars(4);
    a.pull((200.0, 400.0), (200.0, 250.0));
    a.pull((400.0, 400.0), (400.0, 200.0));
    let bars = |a: &App| a.w().session.get_tuple_rows(None).len();
    assert_eq!(bars(&a), 2);
    a.press("Erase - click a point, or drag a box to remove every point inside it");
    a.assert_says("drag a box: every point inside it is removed");
    a.pull((180.0, 230.0), (220.0, 270.0));
    assert_eq!(bars(&a), 1);
}

#[test]
fn settings_start_the_tools_and_never_enter_a_project() {
    let dir = folder("settings");
    std::fs::write(dir.join("settings.json"), r#"{"colourTolerance": 9999, "floodFillThreshold": 25, "pointsPerTrace": 100, "decimalComma": true, "exportFullPrecision": true}"#).unwrap();
    let mut a = App::web_empty();
    a.0.state_mut().use_config_dir(dir.clone());
    a.0.run_steps(2);
    let now = a.0.state().settings.now.clone();
    assert_eq!((now.color_tolerance, now.flood_fill_threshold), (60.0, 25.0), "the one out of range starts at its default");
    a.0.state_mut().open_path(&repo().join("samples/xy-stress-strain.png"));
    a.until("the picture is open", |a| a.w().image.is_some());
    a.capture();
    let (tl, br) = (a.of(68.0, 39.0), a.of(885.0, 637.0));
    a.mark_area(tl, br);
    a.tap(tl.0, br.1);
    a.say("0");
    a.tap(br.0, br.1);
    a.say_all(&["15", "0"]);
    a.tap(tl.0, tl.1);
    a.say("60");
    a.calibrate();
    assert_eq!((a.w().extraction.inputs.tolerance, a.w().extraction.inputs.fill_threshold), (60.0, 25.0));
    a.trace("#1f4e79", "160");
    let n = a.points().len();
    assert!(n > 0 && n <= 100, "{n}");
    let csv = dir.join("a.csv");
    a.export("CSV (.csv)", &csv);
    let csv = std::fs::read_to_string(csv).unwrap();
    let mut lines = csv.lines();
    assert_eq!(lines.next(), Some("x_px;y_px;X;Y"));
    let first = lines.next().unwrap();
    assert!(!first.contains('.') && first.split(';').count() == 4, "{first}");
    let zip = dir.join("p.zip");
    a.save_to(&zip);
    let saved = App::saved(&zip).to_string();
    for k in ["decimalComma", "exportFullPrecision", "colourTolerance", "pointsPerTrace", "labelConfidence", "readContourLabels"] {
        assert!(!saved.contains(k), "{k}");
    }
}

#[test]
fn a_card_is_closed_by_its_own_icon_and_opens_no_other() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.press("Legend: mark it, detect it, or mask an area");
    assert!(a.shows("Mark legend"));
    a.press("Data extraction");
    assert!(a.shows("Place points") && !a.shows("Mark legend"));
    a.press("Data extraction");
    assert!(!a.shows("Place points") && !a.shows("Mark legend"));
    assert_eq!(a.mode(), ToolMode::Pan);
}

#[test]
fn a_press_held_while_the_screen_changes_still_counts() {
    let mut a = App::web("XY");
    a.press("XY");
    let at = a.0.query_all_by_role_and_label(Role::Button, "Bar").next().unwrap().rect().center();
    a.0.hover_at(at);
    a.0.step();
    a.0.drag_at(at);
    a.0.step();
    for m in [Modifiers::ALT, Modifiers::NONE] {
        a.0.event_modifiers(Event::ModifiersChanged(m), m);
        a.0.run_steps(2);
    }
    a.0.drop_at(at);
    a.0.run_steps(3);
    assert_eq!(a.w().config_id, "bar");
    assert!(!a.shows("Candlestick"), "the menu is closed");
}

#[test]
fn a_figure_without_a_legend_says_that_none_was_found() {
    let mut a = App::web("XY");
    let models = plottracer_models::Models::new(plottracer_models::reader::ModelDirs::find(), None);
    a.0.state_mut().use_models(models);
    a.press("Legend: mark it, detect it, or mask an area");
    a.press("Auto detect legend");
    a.until("the legend", |a| !a.w().extraction.busy());
    a.assert_says("No legend could be found on this figure");
    assert!(a.w().session.get_legend_region().is_none());
}
