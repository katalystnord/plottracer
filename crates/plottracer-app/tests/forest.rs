//! Forest plots: categories down the side, a marker with an interval on each row. Cases: `docs/v3.6-forest-cases.md`.
#[allow(dead_code)]
mod driver;
#[allow(dead_code)]
mod web;
use driver::*;

const NAME: &str = "forest-curing-additive";

/// The example with its axes calibrated by its own anchors, as the card asks for them.
fn calibrated() -> App {
    let t = truth(NAME);
    let mut a = App::over("Forest plot", NAME);
    a.mark((136.0, 39.0), (885.0, 540.0));
    a.tick(egui::accesskit::Role::CheckBox, "Log scale (value)");
    a.walk_anchors(&t);
    a.calibrate();
    a.0.key_press(egui::Key::Num4);
    a.0.run_steps(3);
    a
}

fn wait(a: &mut App) {
    for _ in 0..3000 {
        if !a.w().extraction.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        a.0.step();
    }
    a.0.run_steps(3);
}

fn rows(a: &App) -> Vec<(f64, f64, f64)> {
    let s = &a.w().session;
    s.get_resolved_error_bars(0).iter().map(|b| (b.y_lower.unwrap(), b.y.unwrap(), b.y_upper.unwrap())).collect()
}

/// Cases 1, 2 and 4: every row by its marker and both ends of its interval.
#[test]
fn every_row_is_recorded_with_its_interval() {
    let mut a = calibrated();
    a.press("Auto-extract all series");
    wait(&mut a);
    a.shot("forest-read");
    let t = truth(NAME);
    let want = t["series"][0]["points"].as_array().unwrap();
    let got = rows(&a);
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        for (g, k) in [(g.0, "lower"), (g.1, "value"), (g.2, "upper")] {
            let w = w[k].as_f64().unwrap();
            assert!((g / w - 1.0).abs() < 0.015, "{k}: {g} is not {w}");
        }
    }
    // read again, nothing is there twice
    a.press("Auto-extract all series");
    wait(&mut a);
    assert_eq!(rows(&a).len(), want.len());
}

/// Case 3 and 4, by hand: a click on the marker, a drag to the end of its interval.
#[test]
fn a_row_is_placed_by_hand() {
    let mut a = calibrated();
    a.press("Place points");
    a.click(516.0, 71.0);
    close(a.reads(516.0, 71.0)[0], 0.72, 0.01);
    assert_eq!(a.w().session.category_band_at(516.0, 71.0), Some(0), "the first row is the one at the top");
    a.press("Error bars (add to a traced series)");
    a.0.state_mut().w.error_bars.base_name = "95% CI".into();
    a.drag((516.0, 71.0), (636.0, 71.0));
    let bar = a.w().session.get_resolved_error_bars(0)[0].clone();
    close(bar.y_upper.unwrap(), 1.08, 0.02);
    // the other end is a place to begin from, on the other side
    assert!(bar.y_lower.unwrap() < 0.72, "{bar:?}");
}

/// Case 8.
#[test]
fn a_project_opens_again_as_a_forest_plot() {
    let mut a = calibrated();
    a.press("Auto-extract all series");
    wait(&mut a);
    let was = rows(&a);
    let f = std::env::temp_dir().join(format!("plottracer-forest-{}.zip", std::process::id()));
    std::fs::write(&f, a.w().project_to_save().unwrap().bytes().unwrap()).unwrap();
    let mut b = plottracer_app::app::PlotTracerApp::default();
    b.open_path(&f);
    let _ = std::fs::remove_file(&f);
    assert_eq!((b.w.config_id.as_str(), &b.w.notice), ("forest", &None));
    let bars: Vec<_> = b.w.session.get_resolved_error_bars(0).iter().map(|b| (b.y_lower.unwrap(), b.y.unwrap(), b.y_upper.unwrap())).collect();
    assert_eq!(bars, was);
    assert!(b.w.session.is_rotated_bar());
}
