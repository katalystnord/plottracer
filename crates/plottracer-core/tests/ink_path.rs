//! 3.8, docs/v3.8-broken-line-cases.md: between two pieces of a line its ink is followed.
use plottracer_core::algorithms::ink_path::{between, past, Between, Part};

const PLOT: Part = Part { x0: 0, y0: 0, x1: 200, y1: 100 };

/// A line two thick that swings down between x = 50 and 150.
fn swing(x: f64) -> f64 {
    30.0 + 40.0 * ((x - 50.0).clamp(0.0, 100.0) / 100.0 * std::f64::consts::PI).sin()
}

#[test]
fn a_line_drawn_between_two_pieces_is_followed() {
    let ink = |x: f64, y: f64| (swing(x) - y).abs() <= 2.0;
    let Between::Drawn(way) = between(&ink, PLOT, [50.0, 30.0], [150.0, 30.0]) else { panic!("not followed") };
    assert!(way.iter().all(|p| (swing(p[0]) - p[1]).abs() <= 2.5), "{way:?}");
    assert!(way.iter().any(|p| p[1] > 66.0), "to the bottom of it");
}

#[test]
fn a_break_of_a_few_pixels_does_not_stop_it() {
    let ink = |x: f64, y: f64| (swing(x) - y).abs() <= 2.0 && !(98.0..101.0).contains(&x);
    assert!(matches!(between(&ink, PLOT, [50.0, 30.0], [150.0, 30.0]), Between::Drawn(_)));
}

#[test]
fn where_nothing_is_drawn_or_only_dashes_there_is_a_gap() {
    assert_eq!(between(&|_, _| false, PLOT, [50.0, 30.0], [150.0, 30.0]), Between::Nothing);
    let dashes = |x: f64, y: f64| (y - 30.0).abs() <= 1.0 && x as usize / 10 % 2 == 0;
    assert_eq!(between(&dashes, PLOT, [49.0, 30.0], [161.0, 30.0]), Between::Nothing);
}

#[test]
fn ink_that_lies_elsewhere_keeps_the_pieces_apart() {
    let ink = |x: f64, y: f64| (60.0..140.0).contains(&x) && (y - 80.0).abs() <= 1.0;
    assert_eq!(between(&ink, PLOT, [50.0, 30.0], [150.0, 30.0]), Between::Elsewhere);
}

#[test]
fn a_line_goes_on_as_far_as_its_ink() {
    let ink = |x: f64, y: f64| x >= 20.0 && x < 180.0 && (swing(x) - y).abs() <= 2.0;
    let (left, right) = (past(&ink, PLOT, [90.0, swing(90.0)], true), past(&ink, PLOT, [110.0, swing(110.0)], false));
    assert_eq!((left.last().unwrap()[0], right.last().unwrap()[0]), (20.0, 179.0));
    assert!(left.iter().chain(&right).all(|p| (swing(p[0]) - p[1]).abs() <= 2.5));
    assert!(past(&ink, PLOT, [25.0, 30.0], true).is_empty(), "a few pixels are its own end");
}
