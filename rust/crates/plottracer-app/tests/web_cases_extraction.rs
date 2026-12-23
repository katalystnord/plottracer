//! Today's cases for the Data extraction card: tracing by color, filling, guide points, the series row.
mod driver;
mod web;
use driver::*;
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::Queryable;
use web::folder;

const INK: &str = "#1f4e79";

fn curve() -> App {
    let mut a = App::web("XY");
    let (tl, br) = (a.of(68.0, 39.0), a.of(885.0, 637.0));
    a.mark_area(tl, br);
    a.tap(tl.0, br.1);
    a.say("0");
    a.tap(br.0, br.1);
    a.say("15");
    a.say("0");
    a.tap(tl.0, tl.1);
    a.say("60");
    a.calibrate();
    a
}

fn bars() -> App {
    let t = truth("bar-tensile-strength");
    let mut a = App::over("Bar", "bar-tensile-strength");
    let k = &t["calibration"]["anchors"];
    let far = a.w().image.as_ref().unwrap().width as f64 - 15.0;
    a.mark((px(&k["p1"]).0, px(&k["p2"]).1), (far, px(&k["p1"]).1));
    a.walk_anchors(&t);
    a.calibrate();
    a.tool("Colour trace");
    a
}

fn color(a: &App) -> [f64; 3] {
    a.w().session.get_dataset_infos()[0].color
}

#[test]
fn every_bar_is_read_by_its_own_color_and_the_series_wears_it() {
    let t = truth("bar-tensile-strength");
    let mut a = bars();
    a.type_in("Colour", INK);
    a.set("Tolerance", "60");
    a.set("Min bar \u{2300}", "30");
    a.press("Trace");
    a.until("the trace", |a| !a.w().extraction.busy());
    a.assert_says("Placed 6 bars");
    let mut read: Vec<f64> = (0..6).map(|r| a.number(r, 2)).collect();
    let mut want: Vec<f64> = t["series"][0]["points"].as_array().unwrap().iter().map(|p| p["value"].as_f64().unwrap()).collect();
    read.sort_by(f64::total_cmp);
    want.sort_by(f64::total_cmp);
    let range = t["axes"]["y"]["max"].as_f64().unwrap() - t["axes"]["y"]["min"].as_f64().unwrap();
    for (g, w) in read.iter().zip(&want) {
        close(*g, *w, range * 0.03);
    }
    assert_eq!(color(&a), [31.0, 78.0, 121.0]);
    // another color picked: the readings keep the one they came from
    a.press("Pick from image");
    a.click(5.0, 5.0);
    assert_ne!(a.w().extraction.inputs.color, INK);
    assert_eq!(color(&a), [31.0, 78.0, 121.0]);
}

#[test]
fn a_picked_color_is_on_an_empty_series_before_any_trace() {
    let t = truth("bar-tensile-strength");
    let mut a = bars();
    let was = color(&a);
    let b = &t["calibration"]["anchors"]["c1"];
    a.press("Pick from image");
    a.click(b["px"].as_f64().unwrap(), b["py"].as_f64().unwrap() - 30.0);
    let hex: String = color(&a).iter().map(|c| format!("{:02x}", *c as u8)).collect();
    assert_eq!(a.w().extraction.inputs.color.to_lowercase(), format!("#{hex}"));
    assert_ne!(color(&a), was);
}

#[test]
fn a_mask_hides_the_ink_from_the_trace_and_not_from_the_pipette() {
    let mut a = curve();
    let picks = |a: &mut App| {
        a.tool("Colour trace");
        a.press("Pick from image");
        a.click(450.0, 212.0);
        a.w().extraction.inputs.color.clone()
    };
    // the curve's own ink at this column
    let ink = picks(&mut a);
    let run = |a: &mut App| {
        a.type_in("Colour", INK);
        a.set("Tolerance", "60");
        a.press("Trace");
        a.until("the trace", |a| !a.w().extraction.busy());
    };
    run(&mut a);
    assert!(a.rows() > 0);
    a.undo();
    a.press("Legend: mark it, detect it, or mask an area");
    a.press("Mask an area");
    let (p, q) = (a.of(2.0, 2.0), a.of(898.0, 698.0));
    a.pull(p, q);
    assert_eq!(picks(&mut a), ink);
    run(&mut a);
    a.assert_says("No pixels matched that colour");
    assert!(a.points().is_empty());
}

#[test]
fn a_filled_curve_is_joined_in_runs_with_the_threshold_in_the_box() {
    let mut a = curve();
    a.tool("Fill a region");
    a.assert_says("hreshold");
    a.set("Colour distance threshold", "60");
    let y = (100..600).find(|&y| { let i = a.w().image.clone().unwrap(); let at = (y * i.width + 450) * 4; i.rgba[at] < 60 && i.rgba[at + 2] > 90 }).unwrap();
    a.click(450.0, y as f64 + 1.0);
    let n = a.points().len();
    assert!(n > 5 && n <= 500, "{n}");
    assert_eq!(a.w().extraction.fill_error, None);
    assert_ne!(a.points()[0], a.points()[n - 1]);
}

#[test]
fn guide_points_make_rows_that_are_read_only() {
    let d = folder("guides");
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tool("Follow guide points");
    a.tap(420.0, 450.0);
    a.tap(620.0, 130.0);
    let n = a.rows();
    assert!(n > 30);
    assert_eq!(a.w().active_point, Some(n - 1));
    // Q and W go from guide to guide
    a.key(Key::Q);
    assert_eq!(a.w().active_point, Some(0));
    a.key(Key::W);
    assert_eq!(a.w().active_point, Some(n - 1));
    // a derived row is not taken by a press, and the arrows leave it
    let before = a.text();
    let at = a.cell_at("Series 1 X", 1);
    a.press_at(at, 1);
    assert_eq!(a.w().active_point, None);
    a.points_tool();
    for _ in 0..5 {
        a.key(Key::ArrowUp);
    }
    assert_eq!(a.text(), before);
    a.right_click((a.points()[n / 2].0 as f32 + a.of(0.0, 0.0).0, a.points()[n / 2].1 as f32 + a.of(0.0, 0.0).1));
    assert!(!a.has("Edit value\u{2026}"));
    a.key(Key::Escape);
    a.right_click((420.0, 450.0));
    assert!(a.has("Edit value\u{2026}"));
    a.key(Key::Escape);
    let at = d.join("roles.csv");
    a.export("CSV (.csv)", &at);
    let csv = std::fs::read_to_string(at).unwrap();
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], "x_px,y_px,X,Y,role");
    assert!(lines[1].ends_with(",anchor"));
    assert_eq!(lines.iter().filter(|l| l.ends_with(",anchor")).count(), 2);
    assert_eq!(lines.iter().filter(|l| l.ends_with(",interpolated")).count(), n - 2);
    // a guide taken away: the curve is drawn again through what is left
    a.tool("Follow guide points");
    a.tap(420.0, 450.0);
    a.key(Key::Q);
    a.key(Key::Delete);
    assert_eq!(a.rows(), 1);
}

#[test]
fn a_guide_is_placed_under_the_card_s_empty_part() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    a.tool("Follow guide points");
    let split = a.0.get_by_role_and_label(Role::Button, "Split a line").rect();
    a.press_at(egui::pos2(split.right() + 60.0, split.center().y), 1);
    assert!(!a.points().is_empty(), "the card swallowed the click");
}

#[test]
fn a_color_trace_reads_a_point_for_each_marker_of_the_scatter() {
    let mut a = App::web_over("XY", &repo().join("samples/scatter-crosslink-modulus.png"));
    let (tl, br) = (a.of(78.0, 40.0), a.of(875.0, 636.0));
    a.mark_area(tl, br);
    a.tap(tl.0, br.1);
    a.say("0");
    a.tap(br.0, br.1);
    a.say("10");
    a.say("0");
    a.tap(tl.0, tl.1);
    a.say("120");
    a.calibrate();
    a.trace(INK, "60");
    assert!((24..=28).contains(&a.rows()), "{}", a.rows());
    a.assert_says("one per marker");
    assert_eq!(a.count(Role::ComboBox, "Shape"), 0);
    assert_eq!(a.count(Role::SpinButton, "Min marker \u{2300}"), 1);
    // what it said stands under everything else on the card
    assert!(a.label_at("Placed").y > a.label_at("Tolerance").y);
}

fn matched(a: &App) -> usize {
    let t = a.0.query_all_by_label_contains("px highlighted").next().expect("the preview's count");
    let t = format!("{:?}", t);
    let i = t.find(" px highlighted").unwrap();
    t[..i].rsplit(|c: char| !(c.is_ascii_digit() || c == ',')).next().unwrap().replace(',', "").parse().unwrap()
}

#[test]
fn the_matching_pixels_follow_the_tolerance_and_the_data_area() {
    let mut a = curve();
    a.tool("Colour trace");
    a.tap(600.0, 400.0);
    assert!(a.points().is_empty(), "a plain click records nothing");
    a.type_in("Colour", INK);
    a.set("Tolerance", "160");
    let wide = matched(&a);
    a.set("Tolerance", "20");
    let narrow = matched(&a);
    assert!(narrow > 0 && narrow < wide);
    let at = |a: &App, x, y| a.of(x, y);
    let (p, q) = (at(&a, 300.0, 200.0), at(&a, 500.0, 400.0));
    a.pull(p, q);
    assert_eq!(matched(&a), narrow, "it has no box of its own");
    a.press("Calibrate");
    let (p, q) = (at(&a, 885.0, 39.0), at(&a, 500.0, 300.0));
    a.pull(p, q);
    a.calibrate();
    a.tool("Colour trace");
    assert!(matched(&a) < narrow);
    a.press("Data extraction");
    a.assert_silent("px highlighted");
}

#[test]
fn a_press_through_the_armed_pipette_s_words_reaches_the_figure() {
    let mut a = curve();
    a.tool("Colour trace");
    a.press("Pick from image");
    let words = a.label_at("Pipette armed");
    a.press_at(words, 1);
    assert!(a.w().eyedropper.is_none());
    a.assert_silent("Pipette armed");
}

#[test]
fn a_picked_color_shows_where_it_was_picked_and_a_typed_one_does_not() {
    let mut a = curve();
    a.tool("Colour trace");
    assert!(a.w().color_crop().is_none());
    a.press("Pick from image");
    a.click(400.0, 300.0);
    a.0.run_steps(2);
    assert!(a.w().color_crop().is_some());
    a.type_in("Colour", "#ff0000");
    a.0.run_steps(2);
    assert!(a.w().color_crop().is_none());
}

#[test]
fn the_card_reads_from_the_top_in_todays_order() {
    let mut a = App::web("XY");
    a.calibrate_standard();
    let order = ["Data extraction", "Auto-extract all series", "Reads every series the legend names", "Find individual series", "Series:", "Find lines", "Fill a region", "Trace by hand", "Place points", "Split a line"];
    let y = |a: &App, w: &str| {
        let rail = a.0.query_all_by_label_contains(w).map(|n| n.rect()).filter(|r| r.left() > 55.0).map(|r| r.center().y).next();
        rail.unwrap_or_else(|| panic!("not on the card: {w}"))
    };
    let ys: Vec<f32> = order.iter().map(|w| y(&a, w)).collect();
    assert!(ys.windows(2).all(|p| p[1] > p[0] - 1.0), "{ys:?}");
    // one color for the two tools that read one, and none for the others
    a.tool("Find lines");
    a.type_in("Colour", INK);
    a.press("Colour trace");
    assert_eq!((a.count(Role::TextInput, "Colour"), a.w().extraction.inputs.color.as_str()), (1, INK));
    a.press("Place points");
    assert_eq!(a.count(Role::TextInput, "Colour"), 0);
}

#[test]
fn a_series_is_added_and_named_on_the_card_and_each_keeps_its_points() {
    let at = folder("series").join("p.zip");
    let mut a = App::web("XY");
    assert!(a.greyed("Data extraction") && !a.shows("+ Add"));
    a.calibrate_standard();
    a.tap(250.0, 175.0);
    assert_eq!(a.count(Role::Button, "+ Add"), 1);
    a.press("+ Add");
    assert_eq!(a.w().session.get_active_dataset_index(), 1);
    a.type_in("Rename the series", "Treated");
    a.tap(400.0, 100.0);
    a.assert_row(0, &[5.0, 5.0, 10.0, 10.0]);
    let names = |a: &App| a.w().session.get_dataset_infos().into_iter().map(|i| (i.name, i.point_count)).collect::<Vec<_>>();
    let want = vec![("Series 1".to_string(), 1), ("Treated".to_string(), 1)];
    assert_eq!(names(&a), want);
    a.save_to(&at);
    a.reopen(&at);
    assert_eq!(names(&a), want);
    a.assert_row(0, &[5.0, 5.0, 10.0, 10.0]);
    // a drag on the other series' point in Pan moves the figure, not the point
    a.press("Pan");
    let was = a.of(0.0, 0.0);
    a.pull((250.0, 175.0), (300.0, 220.0));
    assert_ne!(a.of(0.0, 0.0), was);
    a.assert_row(0, &[5.0, 5.0, 10.0, 10.0]);
    // the active series deleted: what was picked in it is no longer picked, and Del takes nothing
    a.pick_series(1);
    a.press("Delete");
    if a.has("OK") {
        a.press("OK");
    }
    assert_eq!(names(&a), want[..1]);
    assert!(!a.shows("Delete"));
    a.key(Key::Delete);
    assert_eq!(names(&a), want[..1]);
}
