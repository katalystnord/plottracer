//! Which boxes stand as bars do. New in the Rust app.

use plottracer_core::algorithms::detected_bars::BarBox;
use plottracer_core::algorithms::segment_fill::Point2D;
use plottracer_core::algorithms::category_extent::CategoryAxis;
use plottracer_engine::bar_detect_run::standing_bars;

fn boxes(b: &[[f64; 4]]) -> Vec<BarBox> {
    b.iter().map(|b| BarBox { start: Point2D { x: b[0], y: b[1] }, end: Point2D { x: b[2], y: b[3] } }).collect()
}

/// The same boxes lying down, from a baseline at 0 on the left.
fn lying(b: &[[f64; 4]], baseline: f64) -> Vec<[f64; 4]> {
    b.iter().map(|b| [baseline - b[3], b[0], baseline - b[1], b[2]]).collect()
}

#[track_caller]
fn both_ways(b: &[[f64; 4]], want: &[bool]) {
    assert_eq!(standing_bars(&boxes(b), CategoryAxis::X, 500.0, 3.0), want);
    assert_eq!(standing_bars(&boxes(&lying(b, 500.0)), CategoryAxis::Y, 0.0, 3.0), want, "lying down");
}

#[test]
fn a_cap_a_bracket_and_the_paper_between_gridlines_stand_on_nothing() {
    let bar = [100.0, 200.0, 140.0, 498.0];
    both_ways(&[bar, [112.0, 180.0, 128.0, 200.0], [100.0, 150.0, 240.0, 156.0], [60.0, 300.0, 200.0, 350.0]], &[true, false, false, false]);
}

#[test]
fn a_stack_stands_on_its_lowest_bar_with_a_part_unread_or_overlapping() {
    both_ways(&[[100.0, 400.0, 140.0, 500.0], [101.0, 300.0, 140.0, 408.0], [100.0, 100.0, 139.0, 200.0]], &[true, true, true]);
}

#[test]
fn a_stack_is_on_one_side_of_the_baseline() {
    both_ways(&[[100.0, 400.0, 140.0, 500.0], [200.0, 500.0, 240.0, 560.0], [200.0, 560.0, 240.0, 600.0], [100.0, 560.0, 140.0, 600.0]], &[true, true, true, false]);
}

#[test]
fn a_bar_read_short_of_the_baseline_is_a_bar() {
    both_ways(&[[100.0, 200.0, 140.0, 500.0], [200.0, 300.0, 240.0, 480.0], [300.0, 300.0, 340.0, 390.0]], &[true, true, false]);
}

#[test]
fn where_nothing_reaches_the_baseline_nothing_is_judged() {
    both_ways(&[[100.0, 100.0, 140.0, 200.0], [200.0, 150.0, 240.0, 300.0]], &[true, true]);
}
