//! `docs/v3.7-check-cases.md` on the screen: what is recorded, compared with the figure.
#[allow(dead_code)]
mod driver;
use driver::{repo, App};
use serde_json::Value;

const CHECK: &str = "Check against figure";
const AGREES: &str = "Checked against the figure: every point is on something drawn, and nothing drawn like it was left out.";

/// A line on a grid, calibrated as the card asks, with the first `most` of its points placed.
fn line(most: usize) -> (App, Vec<(f64, f64)>) {
    let all: Value = serde_json::from_str(&std::fs::read_to_string(repo().join("fixtures/bands/bands.json")).unwrap()).unwrap();
    let t = &all["crossing"];
    let mut a = App::opened("XY", &repo().join("fixtures/bands/crossing.png"));
    let at = |k: &str| driver::px(&t["calibration"]["anchors"][k]);
    let ((x0, y0), (x1, _), (_, y1)) = (at("x1"), at("x2"), at("y2"));
    a.mark((x0, y1), (x1, y0));
    a.walk_anchors(t);
    a.calibrate();
    let on: Vec<(f64, f64)> = t["series"]["B"]["line"].as_array().unwrap().iter().map(|p| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap())).collect();
    let w = &mut a.0.state_mut().w;
    w.session.rename_dataset(0, "B");
    for (x, y) in &on[..most] {
        w.session.add_data_point(*x, *y).unwrap();
    }
    w.commit();
    a.0.key_press(egui::Key::Num4);
    a.0.run_steps(4);
    (a, on)
}

fn check(a: &mut App) -> String {
    a.press(CHECK);
    for _ in 0..3000 {
        if !a.w().extraction.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        a.0.step();
    }
    a.0.run_steps(3);
    a.w().extraction.said.check.clone().unwrap_or_default()
}

fn places(a: &App) -> Vec<String> {
    a.w().extraction.places.iter().map(|p| a.w().place_text(p)).collect()
}

#[test]
fn the_part_of_a_line_without_points_is_listed_and_goes_once_it_has_them() {
    let (mut a, on) = line(20);
    let before = a.w().session.revision();
    let said = check(&mut a);
    a.shot("check-missing");
    assert_eq!(said, "Checked against the figure: they disagree at 1 place, listed under Places to check.");
    assert!(a.has(&said), "the card says it");
    assert_eq!(places(&a), ["B: the line is drawn here too, and no points are on it."]);
    let at = a.w().extraction.places[0].at;
    assert!(at[0] > on[20].0 && at[0] < on[40].0, "{at:?}");
    assert_eq!(a.w().session.revision(), before, "nothing is changed");

    // pressed again, its place is not there twice
    check(&mut a);
    assert_eq!(places(&a).len(), 1);

    for (x, y) in &on[20..] {
        a.0.state_mut().w.session.add_data_point(*x, *y).unwrap();
    }
    a.0.state_mut().w.commit();
    a.0.run_steps(3);
    assert!(!a.has(&said), "what was said is about points that are others now");
    assert_eq!(check(&mut a), AGREES);
    assert!(a.has(AGREES));
    assert!(places(&a).is_empty());
}

#[test]
fn without_points_the_button_is_gray_and_on_a_bar_chart_it_is_not_there() {
    let (a, _) = line(0);
    assert!(a.has(CHECK));
    assert!(a.w().check_greyed().is_some());
    let a = App::over("Bar", "bar-broken-leaching");
    assert!(!a.w().can_check());
}
