//! The website's pictures of the app, taken by using it as its reader would: `docs/assets/shot-*.png`.
//!
//!   ./capped cargo test --release -p plottracer-app --test website_shots -- --ignored
//!
//! They go to `target/screenshots/website`, two pixels to a point. Each checks what it shows, so that no picture is of a failure.

mod driver;

use driver::{px, repo, truth, App};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use plottracer_core::model::export_precision::PrecisionMode;
use plottracer_models::reader::ModelDirs;
use plottracer_models::Models;
use egui_kittest::kittest::Queryable;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

fn start(kind: &str, sample: &str) -> App {
    static MODELS: OnceLock<Models> = OnceLock::new();
    let mut a = App::opened_at(kind, &repo().join(format!("samples/{sample}.png")), 2.0);
    if matches!(kind, "Pie / Donut" | "Spider / Radar" | "Heatmap") {
        a.clear_of_the_card();
    }
    a.0.state_mut().use_models(MODELS.get_or_init(|| Models::new(ModelDirs::find(), None)).clone());
    a
}

fn wait(a: &mut App, what: &str, done: impl Fn(&App) -> bool) {
    let start = Instant::now();
    while !done(a) {
        assert!(start.elapsed() < Duration::from_secs(120), "{what} never came");
        std::thread::sleep(Duration::from_millis(20));
        a.0.step();
    }
    a.0.run_steps(3);
}

fn detect(a: &mut App) {
    a.press("Automatic axis detection");
    wait(a, "the axes", |a| !a.0.state().auto_axes.busy());
    assert_eq!(a.w().calib.refusal, None);
    a.calibrate();
}

/// The names offered are used, and the stage is ended.
fn name_the_categories(a: &mut App) {
    wait(a, "the names", |a| a.has("Use them"));
    a.press("Use them");
    a.press("Mark categories");
}

fn auto_legend(a: &mut App) {
    a.press("Legend: mark it, detect it, or mask an area");
    a.press("Auto detect legend");
    wait(a, "the legend", |a| a.w().session.get_legend_region().is_some());
}

fn auto_extract(a: &mut App, button: &str) {
    a.press("Data extraction");
    a.press(button);
    wait(a, "the reading", |a| !a.w().extraction.busy());
}

/// The whole figure in view, no tool in hand, the pointer out of the way.
fn picture(a: &mut App, name: &str) {
    a.press("Pan");
    finish(a, name);
}

fn finish(a: &mut App, name: &str) {
    a.0.key_press_modifiers(Modifiers::COMMAND, Key::Num0);
    a.0.remove_cursor();
    a.0.run_steps(6);
    // the answer to a press fades; what is left is the window at rest
    std::thread::sleep(Duration::from_millis(1200));
    a.0.run_steps(6);
    let out = repo().join("target/screenshots/website");
    std::fs::create_dir_all(&out).unwrap();
    a.0.render().unwrap().save(out.join(format!("{name}.png"))).unwrap();
}

#[test]
#[ignore = "takes the website's pictures"]
fn hero() {
    let mut a = start("XY", "xy-multiseries-modulus");
    detect(&mut a);
    auto_legend(&mut a);
    auto_extract(&mut a, "Auto-extract all series");
    assert_eq!(a.w().session.series_count(), 4);
    // each line has markers drawn on it: the measured points are kept, not the line between them
    for _ in 0..4 {
        let top = a.0.query_all_by_role_and_label(Role::Button, "Keep only the markers").map(|n| n.rect().center()).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
        a.press_at(top, 1);
    }
    assert_eq!(a.w().extraction.places.len(), 0, "nothing to check");
    picture(&mut a, "shot-hero");
}

#[test]
#[ignore = "takes the website's pictures"]
fn grouped() {
    let mut a = start("Bar", "bar-grouped-viability");
    detect(&mut a);
    name_the_categories(&mut a);
    auto_legend(&mut a);
    auto_extract(&mut a, "Auto-extract all series");
    assert_eq!(a.w().session.series_count(), 2);
    picture(&mut a, "shot-grouped");
}

#[test]
#[ignore = "takes the website's pictures"]
fn hatched() {
    let mut a = start("Bar", "bar-hatched-extraction-yield");
    detect(&mut a);
    name_the_categories(&mut a);
    auto_extract(&mut a, "Auto-extract all series");
    picture(&mut a, "shot-hatched");
}

#[test]
#[ignore = "takes the website's pictures"]
fn floating() {
    let mut a = start("Span chart", "bar-floating-temperature");
    detect(&mut a);
    name_the_categories(&mut a);
    auto_extract(&mut a, "Auto-extract all series");
    assert_eq!(a.w().session.get_tuple_rows(None).len(), 12);
    picture(&mut a, "shot-bar");
}

#[test]
#[ignore = "takes the website's pictures"]
fn histogram() {
    let mut a = start("Histogram", "histogram-pore-size");
    detect(&mut a);
    auto_extract(&mut a, "Auto-extract all series");
    assert_eq!(a.w().session.get_tuple_rows(None).len(), 10);
    picture(&mut a, "shot-histogram");
}

#[test]
#[ignore = "takes the website's pictures"]
fn heatmap() {
    let mut a = start("Heatmap", "heatmap-timecourse");
    detect(&mut a);
    auto_extract(&mut a, "Auto-extract all cells");
    assert_eq!(a.w().heatmap.cells.len(), 25);
    picture(&mut a, "shot-heatmap");
}

#[test]
#[ignore = "takes the website's pictures"]
fn scatter_with_a_fit() {
    let mut a = start("XY", "scatter-crosslink-modulus");
    detect(&mut a);
    auto_extract(&mut a, "Auto-extract all series");
    assert_eq!(a.w().session.get_data_points().len(), 26);
    a.press("Curve Fit");
    a.tick(Role::ComboBox, "Degree");
    a.press("2");
    a.press("Fit");
    finish(&mut a, "shot-scatter-fit");
}

#[test]
#[ignore = "takes the website's pictures"]
fn bands() {
    let mut a = start("XY", "band-stress-relaxation");
    detect(&mut a);
    auto_legend(&mut a);
    auto_extract(&mut a, "Auto-extract all series");
    a.press("Error bars (add to a traced series)");
    a.0.state_mut().w.error_bars.base_name = "95% CI".into();
    a.0.run_steps(3);
    a.press("Find error bars and bands");
    wait(&mut a, "the bands", |a| a.w().error_bars.found.is_some());
    println!("{:?}", a.w().error_bars.found);
    // at every time of the truth, the two edges at the recorded point nearest to it
    let t = truth("band-stress-relaxation");
    let (x1, x2) = (px(&t["calibration"]["anchors"]["x1"]).0, px(&t["calibration"]["anchors"]["x2"]).0);
    for (i, s) in t["series"].as_array().unwrap().iter().enumerate() {
        a.0.state_mut().w.session.set_active_dataset(i as i64);
        let rows = a.w().session.get_error_rows(i as i64, PrecisionMode::Full);
        // the line's own points come first, the ends of its error bars after them
        let at: Vec<f64> = a.w().session.get_data_points().iter().take(rows.len()).map(|p| (p.px - x1) / (x2 - x1) * 120.0).collect();
        let mut good = 0;
        for p in s["points"].as_array().unwrap() {
            let n = |k: &str| p[k].as_f64().unwrap();
            let near = (0..at.len()).min_by(|&a, &b| (at[a] - n("x")).abs().total_cmp(&(at[b] - n("x")).abs())).unwrap();
            let (up, down) = (rows[near][0], rows[near][1]);
            let ok = |got: Option<f64>, want: f64| got.is_some_and(|g| (g - want).abs() < 0.15);
            good += usize::from(ok(up, n("yUpper"))) + usize::from(ok(down, n("yLower")));
            if !ok(up, n("yUpper")) || !ok(down, n("yLower")) {
                println!("{} at {}: {up:?} {down:?} for {} {}", s["name"], n("x"), n("yUpper"), n("yLower"));
            }
        }
        println!("{}: {good} of 46", s["name"]);
        assert!(good >= 44, "{good}");
    }
    a.0.state_mut().w.session.set_active_dataset(0);
    finish(&mut a, "shot-bands");
}

#[test]
#[ignore = "takes the website's pictures"]
fn error_bars() {
    let mut a = start("XY", "errorbar-failure-time-asymmetric");
    detect(&mut a);
    auto_extract(&mut a, "Auto-extract all series");
    assert_eq!(a.w().session.get_data_points().len(), 7);
    a.press("Error bars (add to a traced series)");
    a.tick(Role::TextInput, "Name");
    a.press("95% CI  95% confidence interval");
    a.press("Find error bars and bands");
    wait(&mut a, "the error bars", |a| a.w().error_bars.found.is_some());
    picture(&mut a, "shot-errorbars");
}

#[test]
#[ignore = "takes the website's pictures"]
fn box_plot() {
    let mut a = start("Box Plot", "bar-box-plot-lap-shear");
    detect(&mut a);
    name_the_categories(&mut a);
    auto_legend(&mut a);
    auto_extract(&mut a, "Auto-extract all series");
    // four boxes of each, and their outliers beside them
    let boxes = a.w().session.get_tuple_rows(None);
    assert_eq!(boxes.len(), 4);
    picture(&mut a, "shot-boxplot");
}

#[test]
#[ignore = "takes the website's pictures"]
fn broken_axis() {
    let mut a = start("Bar", "bar-broken-leaching");
    detect(&mut a);
    assert_eq!(a.w().session.get_steps().len(), 7, "the break is seen");
    name_the_categories(&mut a);
    auto_extract(&mut a, "Auto-extract all series");
    assert_eq!(a.w().session.get_tuple_rows(None).len(), 5);
    picture(&mut a, "shot-broken");
}

#[test]
#[ignore = "takes the website's pictures"]
fn forest_plot() {
    let mut a = start("Forest plot", "forest-curing-additive");
    detect(&mut a);
    name_the_categories(&mut a);
    auto_extract(&mut a, "Auto-extract all series");
    let rows = a.w().session.get_resolved_error_bars(0);
    assert_eq!(rows.len(), truth("forest-curing-additive")["series"][0]["points"].as_array().unwrap().len());
    picture(&mut a, "shot-forest");
}

fn pie(sample: &str, name: &str) {
    let t = truth(sample);
    let mut a = start("Pie / Donut", sample);
    let anchors = &t["calibration"]["anchors"];
    let c = px(&anchors["centre"]);
    a.mark((c.0 - 320.0, c.1 - 285.0), (c.0 + 320.0, c.1 + 300.0));
    let total = t["total"].as_f64().unwrap();
    if total != 100.0 {
        a.tick(Role::TextInput, "Total");
        a.enter(&total.to_string());
    }
    for p in anchors["outline"].as_array().unwrap() {
        let Some(s) = a.w().session.get_current_step() else { break };
        a.step(&s.key, px(p), &[]);
    }
    a.calibrate();
    a.press("Data extraction");
    a.press("Place points");
    let slices = t["calibration"]["slices"].as_array().unwrap();
    // a slice begins where the one before it ends, but one pulled out is walked by itself, from its own tip
    let mut open = false;
    for s in slices {
        if s["exploded"] == true {
            a.press("Exploded slice");
            for k in ["apex", "startEdge", "endEdge"] {
                let p = px(&s[k]);
                a.click(p.0, p.1);
            }
            open = false;
            continue;
        }
        for k in if open { &["endEdge"][..] } else { &["startEdge", "endEdge"] } {
            let p = px(&s[*k]);
            a.click(p.0, p.1);
        }
        open = true;
    }
    let read: Vec<f64> = a.w().session.get_tuple_rows(None).iter().filter_map(|r| r.derived).collect();
    let want: Vec<f64> = t["series"][0]["points"].as_array().unwrap().iter().map(|p| p["value"].as_f64().unwrap()).collect();
    assert!(read.len() == want.len() && read.iter().zip(&want).all(|(r, w)| (r - w).abs() < 0.01 * total), "{read:?} {want:?}");
    for (i, p) in t["series"][0]["points"].as_array().unwrap().iter().enumerate() {
        // a third press in quick succession would be a triple click
        a.0.run_steps(30);
        let at = a.0.get_by_label(&format!("Category {}", i + 1)).rect().center();
        a.press_at(at, 2);
        a.enter(p["category"].as_str().unwrap());
    }
    picture(&mut a, name);
}

#[test]
#[ignore = "takes the website's pictures"]
fn pie_with_a_slice_pulled_out() {
    pie("pie-exploded-market-share", "shot-pie");
}

#[test]
#[ignore = "takes the website's pictures"]
fn donut() {
    pie("donut-donut-flavours", "shot-donut");
}

#[test]
#[ignore = "takes the website's pictures"]
fn spider() {
    let t = truth("spider-material-profile");
    let anchors = &t["calibration"]["anchors"];
    let mut a = start("Spider / Radar", "spider-material-profile");
    a.mark((253.0, 134.0), (647.0, 590.0));
    for _ in 0..3 {
        a.press("+ Add axis");
    }
    a.step("origin", px(&anchors["origin"]), &["0"]);
    for n in 1..=6 {
        let s = &anchors[format!("spoke{n}")];
        a.step(&format!("spoke{n}"), px(s), &[&s["value"].to_string(), s["name"].as_str().unwrap()]);
    }
    a.calibrate();
    auto_legend(&mut a);
    auto_extract(&mut a, "Auto-extract all series");
    assert_eq!(a.w().session.series_count(), 3);
    picture(&mut a, "shot-spider");
}

#[test]
#[ignore = "takes the website's pictures"]
fn bubble() {
    let mut a = start("Bubble", "bubble-catalyst-screening");
    detect(&mut a);
    auto_legend(&mut a);
    a.press("Mark size key");
    a.drag((750.0, 210.0), (882.0, 382.0));
    wait(&mut a, "the size key", |a| !a.w().extraction.busy() && a.w().session.get_size_key().len() == 3);
    assert!(a.w().session.get_size_key().iter().all(|k| k.value.is_some()), "{:?}", a.w().session.get_size_key());
    auto_extract(&mut a, "Auto-extract all series");
    picture(&mut a, "shot-bubble");
}

#[test]
#[ignore = "takes the website's pictures"]
fn mosaic() {
    let mut a = start("Mosaic", "mosaic-packaging-market");
    detect(&mut a);
    auto_legend(&mut a);
    auto_extract(&mut a, "Auto-extract all series");
    assert!(a.w().session.series_count() >= 3);
    picture(&mut a, "shot-mosaic");
}

#[test]
#[ignore = "takes the website's pictures"]
fn area() {
    let mut a = start("Area", "map-collection-sites");
    a.0.state_mut().w.session.set_option("units", "km");
    a.mark((40.0, 100.0), (960.0, 660.0));
    a.step("p1", (90.0, 730.0), &[]);
    a.step("p2", (290.0, 730.0), &["200"]);
    a.calibrate();
    a.press("Data extraction");
    a.press("Place points");
    a.press("Area");
    a.press("Fill a region");
    a.click(600.0, 400.0);
    assert!(a.w().session.measure_shape(0).is_some());
    picture(&mut a, "shot-area");
}

// The user guide's own pictures (`guide-*.png`, for plottracer-book); its others are the website's.

/// As `picture`, with the card that is open left open.
fn guide(a: &mut App, name: &str) {
    finish(a, name);
}

#[test]
#[ignore = "takes the user guide's pictures"]
fn guide_quick_start() {
    let mut a = start("XY", "xy-stress-strain");
    a.press("Automatic axis detection");
    wait(&mut a, "the axes", |a| !a.0.state().auto_axes.busy());
    assert_eq!(a.w().calib.refusal, None);
    guide(&mut a, "guide-qs-detected");
    a.calibrate();
    auto_extract(&mut a, "Auto-extract all series");
    assert_eq!(a.w().session.series_count(), 1);
    println!("GUIDE quick start: {} points", a.w().session.get_data_points().len());
    guide(&mut a, "guide-qs-extracted");
}

#[test]
#[ignore = "takes the user guide's pictures"]
fn guide_categories() {
    let mut a = start("Bar", "bar-grouped-viability");
    detect(&mut a);
    wait(&mut a, "the names", |a| a.has("Use them"));
    guide(&mut a, "guide-bar-categories");
}

#[test]
#[ignore = "takes the user guide's pictures"]
fn guide_one_ink() {
    let mut a = start("XY", "xy-dashed-release");
    detect(&mut a);
    auto_legend(&mut a);
    guide(&mut a, "guide-legend");
    auto_extract(&mut a, "Auto-extract all series");
    assert!(a.w().session.series_count() >= 4);
    println!("GUIDE one ink: {} series, {} places", a.w().session.series_count(), a.w().extraction.places.len());
    guide(&mut a, "guide-autoextract");
}
