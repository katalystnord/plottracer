//! Every graph type calibrated by its own on-screen prompts, over the bundled figure of that type, and read back
//! against the values the figure was drawn from.

mod driver;

use driver::{close, px, truth, App};
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::Queryable;
use plottracer_engine::axes_type_configs::all_axes_type_configs;
use plottracer_engine::tool_mode::ToolMode;
use serde_json::Value;

/// The plot's box from the axes' own ends.
fn frame(t: &Value) -> ((f64, f64), (f64, f64)) {
    let a = &t["calibration"]["anchors"];
    let ends: Vec<(f64, f64)> = ["x1", "x2", "y1", "y2", "p1", "p2", "c2"].iter().filter(|k| a[**k].is_object()).map(|k| px(&a[*k])).collect();
    let of = |f: fn(f64, f64) -> f64, start: f64, y: bool| ends.iter().map(|p| if y { p.1 } else { p.0 }).fold(start, f);
    ((of(f64::min, f64::MAX, false), of(f64::min, f64::MAX, true)), (of(f64::max, 0.0, false), of(f64::max, 0.0, true)))
}

#[test]
fn an_xy_figure_from_its_own_prompts() {
    let t = truth("xy-stress-strain");
    let mut a = App::over("XY", "xy-stress-strain");
    a.shot("cal-01-data-area");
    // a click is no box: the walk still asks for the area, and nothing was placed
    a.click(300.0, 300.0);
    assert!(a.has("drag on image") && a.w().session.get_pending_pixel().is_none());
    let (from, to) = frame(&t);
    a.mark(from, to);
    let area = a.w().session.get_data_area().unwrap();
    close(area.x, from.0, 1.0);
    close(area.width, to.0 - from.0, 1.5);
    assert!(a.has("marked"));
    a.click(from.0, to.1);
    a.shot("cal-02-first-value");
    a.enter("0");
    a.step("x2", (to.0, to.1), &["15"]);
    // the shared corner is taken for Y1, and the tips bar says whose it is
    assert_eq!(a.w().pixel_reused_from().as_deref(), Some("X1"));
    a.step("y1", from, &["0"]);
    a.step("y2", from, &["60"]);
    a.shot("cal-03-ready");
    a.calibrate();
    assert!(!a.w().calib_expanded && a.w().mode == ToolMode::Pan, "nothing is left to do: the card folds");
    a.shot("cal-04-folded");
    let p = t["series"][0]["points"][8].clone();
    let (x, y) = (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap());
    let got = a.reads(from.0 + (to.0 - from.0) * x / 15.0, to.1 - (to.1 - from.1) * y / 60.0);
    close(got[0], x, 0.02);
    close(got[1], y, 0.1);
}

#[test]
fn a_placed_value_is_corrected_where_it_stands_and_undo_takes_it_back() {
    let t = truth("xy-stress-strain");
    let mut a = App::over("XY", "xy-stress-strain");
    let (from, to) = frame(&t);
    a.mark(from, to);
    a.walk_anchors(&t);
    a.calibrate();
    a.press("Unfold calibration");
    a.double("X2 X");
    a.shot("cal-05-edit-value");
    a.enter("30");
    // a corrected point takes the calibration with it: the card asks for Calibrate again
    assert!(!a.w().session.is_calibrated() && a.has("press Calibrate to build the axes"));
    a.calibrate();
    a.press("Unfold calibration");
    close(a.reads(to.0, to.1)[0], 30.0, 0.1);
    // Escape puts back what was there
    a.double("X2 X");
    a.0.event(egui::Event::Text("7".into()));
    a.0.step();
    a.0.key_press(Key::Escape);
    a.0.run_steps(2);
    close(a.reads(to.0, to.1)[0], 30.0, 0.1);
    // two steps back: the Calibrate, and the value
    for _ in 0..2 {
        a.0.key_press_modifiers(egui::Modifiers::COMMAND, Key::Z);
        a.0.run_steps(3);
    }
    close(a.reads(to.0, to.1)[0], 15.0, 0.1);
}

#[test]
fn any_point_can_be_placed_first_and_the_area_marked_again() {
    let t = truth("xy-stress-strain");
    let mut a = App::over("XY", "xy-stress-strain");
    let (from, to) = frame(&t);
    // the points can be placed without the area
    a.press("Y2");
    a.step("y2", from, &["60"]);
    a.press("Data area");
    assert!(a.has("Mark the data area: drag a box"));
    // from a corner no calibration point stands on: a handle under the press would be dragged instead
    a.drag((to.0, from.1), (from.0, to.1));
    let first = a.w().session.get_data_area().unwrap();
    a.press("Data area");
    a.drag((from.0 + 100.0, from.1 + 100.0), to);
    let second = a.w().session.get_data_area().unwrap();
    close(second.width, first.width - 100.0, 1.5);
}

#[test]
fn a_log_axis_is_an_option_under_its_axis() {
    let t = truth("xy-stress-strain");
    let mut a = App::over("XY", "xy-stress-strain");
    let (from, to) = frame(&t);
    a.mark(from, to);
    a.step("x1", (from.0, to.1), &["1"]);
    a.step("x2", to, &["100"]);
    a.step("y1", (from.0, to.1), &["0"]);
    a.step("y2", from, &["60"]);
    a.tick(Role::CheckBox, "Log X");
    a.calibrate();
    close(a.reads((from.0 + to.0) / 2.0, to.1)[0], 10.0, 0.05);
}

#[test]
fn a_bubble_chart_shares_the_xy_walk() {
    let t = truth("bubble-catalyst-screening");
    let mut a = App::over("Bubble", "bubble-catalyst-screening");
    let (from, to) = frame(&t);
    a.mark(from, to);
    a.walk_anchors(&t);
    a.calibrate();
    let got = a.reads((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
    close(got[0], 210.0, 0.2);
    close(got[1], 50.0, 0.1);
}

#[test]
fn a_mosaic_shares_the_xy_walk() {
    let t = truth("mosaic-packaging-market");
    let mut a = App::over("Mosaic", "mosaic-packaging-market");
    let (from, to) = frame(&t);
    a.mark(from, to);
    a.walk_anchors(&t);
    a.shot("cal-mosaic");
    a.calibrate();
    let got = a.reads((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
    close(got[0], 50.0, 0.1);
    close(got[1], 50.0, 0.1);
}

#[test]
fn a_histogram_shares_the_xy_walk() {
    let t = truth("histogram-pore-size");
    let mut a = App::over("Histogram", "histogram-pore-size");
    let (from, to) = frame(&t);
    a.mark(from, to);
    a.walk_anchors(&t);
    a.shot("cal-histogram");
    a.calibrate();
    let bin = &t["series"][0]["points"][4];
    let n = |k: &str| bin[k].as_f64().unwrap();
    // the top right corner of the fifth bar
    let got = a.reads(from.0 + n("binEnd") / 100.0 * (to.0 - from.0), to.1 - (to.1 - from.1) * n("value") / 60.0);
    close(got[0], n("binEnd"), 0.1);
    close(got[1], n("value"), 0.1);
}

fn anchors_x(t: &Value, n: usize, count: usize) -> f64 {
    let a = &t["calibration"]["anchors"];
    let (first, last) = (px(&a["c1"]).0, px(&a["c2"]).0);
    first + (last - first) * n as f64 / (count - 1) as f64
}

/// The bar family: two values and the two ends of the category axis, then the ticks as the second stage.
fn bar_family(kind: &str, sample: &str, value: impl Fn(&Value) -> f64) {
    let t = truth(sample);
    let mut a = App::over(kind, sample);
    let (from, to) = frame(&t);
    a.mark(from, (to.0.max(885.0), to.1));
    a.walk_anchors(&t);
    a.calibrate();
    let count = t["calibration"]["anchors"]["c2"]["value"].as_f64().unwrap() as usize;
    let ca = a.w().session.get_category_axis().clone();
    assert_eq!(ca.get_category_count(), count);
    assert!(a.w().calib_expanded, "the Categories stage is next");
    a.shot(&format!("cal-{sample}"));
    let ticks: Vec<f64> = (0..count).map(|n| anchors_x(&t, n, count)).collect();
    a.press("Mark categories");
    assert!(!a.w().calib_expanded && a.has("Categories marked"));
    // the third category's bar, at the height the truth gives it, reads that value and sits in that category
    let p = &t["series"][0]["points"][2];
    let anchors = &t["calibration"]["anchors"];
    let (p1, p2) = (px(&anchors["p1"]), px(&anchors["p2"]));
    let (v1, v2) = (anchors["p1"]["value"].as_f64().unwrap(), anchors["p2"]["value"].as_f64().unwrap());
    let y = p1.1 + (p2.1 - p1.1) * (value(p) - v1) / (v2 - v1);
    close(a.reads(ticks[2], y)[0], value(p), 0.01 * (v2 - v1));
    assert_eq!(a.w().session.category_band_at(ticks[2], y), Some(2));
}

#[test]
fn a_bar_figure() {
    bar_family("Bar", "bar-tensile-strength", |p| p["value"].as_f64().unwrap());
}

#[test]
fn a_stacked_bar_figure() {
    bar_family("Stacked bar", "bar-stacked-cost", |p| p["value"].as_f64().unwrap());
}

#[test]
fn a_floating_bar_figure() {
    bar_family("Span chart", "bar-floating-temperature", |p| p["start"].as_f64().unwrap());
}

#[test]
fn a_box_plot() {
    bar_family("Box Plot", "bar-box-plot-tensile-strength", |p| p["median"].as_f64().unwrap());
}

#[test]
fn a_candlestick_figure() {
    bar_family("Candlestick", "candlestick-trading-week", |p| p["high"].as_f64().unwrap());
}

#[test]
fn a_line_over_categories() {
    let t = truth("categorical-fibre-modulus");
    let mut a = App::over("Line", "categorical-fibre-modulus");
    a.mark((68.0, 39.0), (885.0, 660.0));
    a.step("v1", (68.0, 660.0), &["0"]);
    a.step("v2", (68.0, 39.3), &["35"]);
    a.step("c1", (105.0, 660.0), &[]);
    a.step("c2", (848.0, 660.0), &["5"]);
    a.calibrate();
    a.press("Mark categories");
    close(a.reads(476.0, 131.7)[0], t["series"][0]["points"][2]["value"].as_f64().unwrap(), 0.2);
    assert_eq!(a.w().session.category_band_at(476.0, 131.7), Some(2));
}

#[test]
fn the_ticks_are_found_on_the_figure_dragged_and_asked_for_between_or_under() {
    let t = truth("bar-tensile-strength");
    let mut a = App::over("Bar", "bar-tensile-strength");
    let (from, to) = frame(&t);
    a.mark(from, to);
    a.walk_anchors(&t);
    a.calibrate();
    a.press("Find the figure's own ticks");
    let said = a.w().calib.tick_notice.clone().expect("what was found is said");
    assert!(!said.failed, "{}", said.text);
    a.shot("cal-ticks-found");
    // a tick is dragged along its axis, and only there
    let was = a.w().session.get_category_axis().get_tick_points()[2];
    a.drag((was.x, was.y + 14.0), (was.x + 20.0, was.y + 60.0));
    let now = a.w().session.get_category_axis().get_tick_points()[2];
    close(now.x, was.x + 20.0, 1.0);
    close(now.y, was.y, 0.6);
    a.shot("cal-tick-moved");
    a.tick(Role::RadioButton, "Boundaries");
    assert_eq!(a.w().session.get_category_axis().get_tick_points().len(), 5, "six categories have five boundaries between them");
}

#[test]
fn a_polar_figure() {
    let t = truth("polar-diffusion-rate");
    let mut a = App::over("Polar", "polar-diffusion-rate");
    a.mark((154.0, 66.0), (746.0, 658.0));
    a.step("origin", (450.0, 362.0), &[]);
    a.step("p1", (746.0, 362.0), &["10", "0"]);
    a.step("p2", (568.4, 362.0), &["4"]);
    a.shot("cal-polar");
    a.calibrate();
    let r = t["series"][0]["points"][6]["radius"].as_f64().unwrap();
    let got = a.reads(450.0, 134.0);
    close(got[0], r, 0.05);
    close(got[1], 90.0, 0.2);
}

#[test]
fn a_ternary_figure_with_its_corners_named() {
    let mut a = App::over("Ternary", "ternary-blend-composition");
    a.mark((158.0, 110.0), (742.0, 615.0));
    a.step("a", (158.0, 615.0), &["Alginate"]);
    a.step("b", (742.0, 615.0), &["Cellulose"]);
    // a name is optional
    a.step("c", (450.0, 110.0), &[""]);
    a.shot("cal-ternary");
    a.calibrate();
    // the blends where they are drawn, against what they were drawn from
    let t = truth("ternary-blend-composition");
    let drawn = [(421.0, 261.0), (421.0, 362.0), (567.0, 413.0), (453.0, 448.0), (392.0, 514.0), (611.5, 539.0)];
    for (p, (x, y)) in t["series"][0]["points"].as_array().unwrap().iter().zip(drawn) {
        for (g, k) in a.reads(x, y).iter().zip(["a", "b", "c"]) {
            close(*g, p[k].as_f64().unwrap(), 0.6);
        }
    }
}

#[test]
fn a_map_from_its_scale_bar() {
    let mut a = App::over("Area", "map-collection-sites");
    a.mark((70.0, 170.0), (910.0, 640.0));
    a.step("p1", (90.0, 730.0), &[]);
    a.step("p2", (290.0, 730.0), &["200"]);
    a.shot("cal-map");
    a.calibrate();
    let t = truth("map-collection-sites");
    for (p, (x, y)) in t["series"][0]["points"].as_array().unwrap().iter().zip([(180.0, 670.0), (470.0, 500.0), (700.0, 240.0), (860.0, 330.0)]) {
        let got = a.reads(x, y);
        close(got[0], p["x"].as_f64().unwrap(), 1.5);
        close(got[1], p["y"].as_f64().unwrap(), 1.5);
    }
}

#[test]
fn a_chart_recorder_reads_its_clock() {
    let mut a = App::over("Circular Chart Recorder", "circular-temperature-recording");
    a.mark((154.0, 66.0), (746.0, 658.0));
    a.tick(Role::RadioButton, "1 day (24 hours)");
    a.step("t0r0", (450.0, 312.7), &["2026/01/01 00:00:00", "5"]);
    // this figure's time axes are straight, and three clicks on one straight line fix no pen arc: a hair off it does
    a.step("t0r1", (450.4, 214.0), &[]);
    a.step("t0r2", (450.0, 66.0), &["30"]);
    a.step("t1r2", (746.3, 362.0), &[]);
    a.step("t2r2", (153.7, 362.0), &[]);
    let at = a.0.get_by_role_and_label(Role::TextInput, "Chart Start Time").rect().center();
    a.press_at(at, 1);
    a.enter("2026/01/01 00:00:00");
    a.shot("cal-recorder");
    a.calibrate();
    let t = truth("circular-temperature-recording");
    let at_six = t["series"][0]["points"].as_array().unwrap().iter().find(|p| p["time"] == 6.0).unwrap();
    let got = a.reads(643.0, 362.0);
    // 2026/01/01 is 1767225600 seconds; the right of the circle is six hours on
    close((got[0] / 1000.0 - 1_767_225_600.0) / 3600.0, 6.0, 0.05);
    close(got[1], at_six["value"].as_f64().unwrap(), 0.15);
    // the table prints the time as it was typed, never as a count of milliseconds
    let formats = a.w().session.get_table_date_formats();
    assert!(formats[0].is_some() && formats[1].is_none(), "{formats:?}");
}

#[test]
fn a_spider_with_as_many_axes_as_the_figure_draws() {
    let t = truth("spider-material-profile");
    let anchors = &t["calibration"]["anchors"];
    let mut a = App::over("Spider / Radar", "spider-material-profile");
    a.mark((253.0, 134.0), (647.0, 590.0));
    assert_eq!(a.w().session.get_repeat_count(), 3);
    for _ in 0..3 {
        a.press("+ Add axis");
    }
    a.step("origin", px(&anchors["origin"]), &["0"]);
    for n in 1..=6 {
        let s = &anchors[format!("spoke{n}")];
        a.step(&format!("spoke{n}"), px(s), &[&s["value"].to_string(), s["name"].as_str().unwrap()]);
    }
    a.shot("cal-spider");
    a.press("+ Add axis");
    a.press("\u{2212} Remove axis");
    assert_eq!(a.w().session.get_repeat_count(), 6);
    a.calibrate();
    // the first profile, a point an axis
    let points = t["series"][0]["points"].as_array().unwrap();
    let origin = px(&anchors["origin"]);
    let at: Vec<(f64, f64)> = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let s = &anchors[format!("spoke{}", i + 1)];
            let share = p["value"].as_f64().unwrap() / s["value"].as_f64().unwrap();
            (origin.0 + (px(s).0 - origin.0) * share, origin.1 + (px(s).1 - origin.1) * share)
        })
        .collect();
    a.place(&at);
    a.shot("cal-spider-points");
    let read = a.w().session.get_data_points();
    assert_eq!(read.len(), 6);
    for (d, p) in read.iter().zip(points) {
        let v = p["value"].as_f64().unwrap();
        assert!(d.data.as_ref().unwrap().iter().any(|g| (g - v).abs() < v * 0.01), "{:?} for {v}", d.data);
    }
    a.press("Calibrate");
    if a.has("Unfold calibration") {
        a.press("Unfold calibration");
    }
    // an axis is renamed where it stands
    a.double("Axis 2 Name (optional)");
    a.enter("Elongation");
    assert_eq!(a.w().session.get_placed_points().get("spoke2").unwrap().values[1], "Elongation");
}

/// A pie by its outline, then every slice by its edges, each read against the value it was drawn from.
fn pie(sample: &str, tilted: bool) {
    let t = truth(sample);
    let anchors = &t["calibration"]["anchors"];
    let mut a = App::over("Pie / Donut", sample);
    let c = px(&anchors["centre"]);
    a.mark((c.0 - 260.0, c.1 - 230.0), (c.0 + 260.0, c.1 + 230.0));
    if tilted {
        a.tick(Role::CheckBox, "Tilted / 3D pie");
    }
    let total = t["total"].as_f64().unwrap();
    if total != 100.0 {
        let at = a.0.get_by_role_and_label(Role::TextInput, "Total").rect().center();
        a.press_at(at, 1);
        a.enter(&total.to_string());
    }
    let outline = anchors["outline"].as_array().unwrap();
    let want = if tilted { 5 } else { 3 };
    while a.w().session.get_repeat_count() < want {
        a.press("+ Add outline point");
    }
    let mut next = 0;
    while let Some(s) = a.w().session.get_current_step() {
        a.step(&s.key, px(&outline[next * outline.len() / want]), &[]);
        next += 1;
    }
    a.shot(&format!("cal-{sample}"));
    a.calibrate();
    // a slice begins where the one before it ends: one click for the first edge, then one a slice
    let slices = t["calibration"]["slices"].as_array().unwrap();
    let mut edges = vec![px(&slices[0]["startEdge"])];
    edges.extend(slices.iter().map(|s| px(&s["endEdge"])));
    a.place(&edges);
    a.shot(&format!("cal-{sample}-slices"));
    let read: Vec<f64> = a.w().session.get_tuple_rows(None).iter().filter_map(|r| r.derived).collect();
    let points = t["series"][0]["points"].as_array().unwrap();
    assert_eq!(read.len(), points.len(), "{read:?}");
    for (got, p) in read.iter().zip(points) {
        close(*got, p["value"].as_f64().unwrap(), total * 0.004);
    }
}

#[test]
fn a_round_pie() {
    pie("pie-filler-composition", false);
}

#[test]
fn a_donut_with_its_own_total() {
    pie("donut-donut-flavours", false);
}

#[test]
fn a_tilted_pie() {
    pie("pie-tilted-market-segments", true);
}

#[test]
fn a_spider_keeps_the_axes_it_needs() {
    let mut a = App::over("Spider / Radar", "spider-material-profile");
    a.press("\u{2212} Remove axis");
    assert_eq!(a.w().session.get_repeat_count(), 3);
}

#[test]
fn a_contour_figure_reads_its_levels_from_the_color_key_once_it_has_one() {
    let t = truth("contour-potential-energy");
    let mut a = App::over("Contour", "contour-potential-energy");
    let (from, to) = frame(&t);
    a.mark(from, to);
    a.walk_anchors(&t);
    a.shot("cal-contour");
    // a point of the 3 kJ/mol line, where the figure's own axes put it
    a.calibrate();
    let p = &t["series"][0]["points"][0];
    let (x, y) = (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap());
    let got = a.reads(from.0 + x / 4.0 * (to.0 - from.0), to.1 - y / 3.0 * (to.1 - from.1));
    close(got[0], x, 0.01);
    close(got[1], y, 0.01);
    a.press("Unfold calibration");
    // the key's own steps come with the option
    a.tick(Role::CheckBox, "Color key");
    assert_eq!(a.w().session.get_current_step().map(|s| s.key).as_deref(), Some("k1"));
}

#[test]
fn reset_asks_only_when_there_is_something_to_lose() {
    let t = truth("xy-stress-strain");
    let mut a = App::over("XY", "xy-stress-strain");
    let (from, to) = frame(&t);
    a.mark(from, to);
    a.step("x1", (from.0, to.1), &["0"]);
    a.press("Reset calibration");
    assert!(a.w().confirm.is_none() && a.w().session.get_placed_points().0.is_empty());
}

#[test]
fn every_graph_type_has_a_walk_here() {
    let here = include_str!("calibration.rs").to_owned() + include_str!("heatmap.rs") + include_str!("forest.rs");
    for c in all_axes_type_configs() {
        assert!(here.contains(&format!("\"{}\"", c.label)), "no walk for {}", c.label);
    }
}

/// Broken axes. Cases: `docs/v3.6-broken-axes-cases.md`.
fn broken_bars() -> App {
    let t = truth("bar-broken-leaching");
    let mut a = App::over("Bar", "bar-broken-leaching");
    a.mark((108.0, 56.0), (873.0, 644.0));
    let steps = |a: &mut App| a.w().session.get_steps().len();
    assert_eq!(steps(&mut a), 4);
    a.tick(Role::CheckBox, "Broken axis");
    assert_eq!(steps(&mut a), 7);
    a.tick(Role::CheckBox, "Broken axis");
    assert_eq!(steps(&mut a), 4);
    a.tick(Role::CheckBox, "Broken axis");
    a.walk_anchors(&t);
    a.shot("cal-broken");
    a.calibrate();
    a.press("Mark categories");
    a
}

#[test]
fn a_bar_figure_with_a_broken_axis() {
    let a = broken_bars();
    for (y, want) in [(506.4, 12.0), (644.0, 0.0), (186.8, 243.0), (122.5, 271.0)] {
        close(a.reads(641.0, y)[0], want, 0.4);
    }
}

#[test]
fn bars_through_the_break_are_extracted_as_one_bar_each() {
    let mut a = broken_bars();
    a.0.key_press(egui::Key::Num4);
    a.0.run_steps(3);
    a.press("Color trace");
    a.0.state_mut().w.extraction.inputs.color = "#c2703d".into();
    a.0.run_steps(3);
    a.press("Trace");
    for _ in 0..3000 {
        if !a.w().extraction.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        a.0.step();
    }
    a.0.run_steps(3);
    a.shot("bars-broken");
    let s = &a.w().session;
    let got: Vec<Vec<Option<f64>>> = s.get_tuple_rows(None).iter().map(|t| t.points.iter().map(|p| p.as_ref().and_then(|p| p.data.as_ref()).map(|d| d[0])).collect()).collect();
    println!("{got:?}");
    let mut tops: Vec<f64> = got.iter().map(|t| t.iter().flatten().copied().fold(f64::MIN, f64::max)).collect();
    tops.sort_by(f64::total_cmp);
    assert_eq!(tops.len(), 5, "{got:?}");
    for (g, w) in tops.iter().zip([9.0, 12.0, 18.5, 243.0, 271.0]) {
        close(*g, w, 0.01 * w + 0.1);
    }
}

#[test]
fn a_broken_axis_is_saved_and_a_typed_value_goes_past_the_break() {
    let a = broken_bars();
    let f = std::env::temp_dir().join(format!("plottracer-broken-{}.zip", std::process::id()));
    std::fs::write(&f, a.w().project_to_save().unwrap().bytes().unwrap()).unwrap();
    let mut b = plottracer_app::app::PlotTracerApp::default();
    b.open_path(&f);
    let _ = std::fs::remove_file(&f);
    let s = &mut b.w.session;
    assert_eq!(b.w.notice, None);
    assert!(s.is_calibrated() && s.get_steps().len() == 7, "{:?}", s.get_calibration_error());
    let n = s.add_bar_detect_boxes(&[((143.0, 506.4), (233.0, 644.0))]);
    assert_eq!(n, 1);
    let top = |s: &plottracer_engine::calibration_session::CalibrationSession| s.get_dataset().get_pixel(0).unwrap().y;
    assert!((top(s) - 506.4).abs() < 1.0);
    // 100 lies in the stretch left out
    assert!(!s.set_data_point_value(0, 0, 100.0));
    assert!((top(s) - 506.4).abs() < 1.0);
    assert!(s.set_data_point_value(0, 0, 250.0));
    assert!((top(s) - 170.73).abs() < 1.0, "{}", top(s));
}
