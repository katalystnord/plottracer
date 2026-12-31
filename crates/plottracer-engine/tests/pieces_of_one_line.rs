//! A legend entry's line, read in pieces, put together.

use plottracer_engine::line_edits::{join_along_x, LinePoint, LinePointRole};
use plottracer_engine::style_series::pieces_of_one_line;

#[test]
fn pieces_are_one_line_where_they_follow_each_other() {
    let (a, b, c) = ([[0.0, 100.0], [90.0, 80.0]], [[200.0, 60.0], [110.0, 75.0]], [[220.0, 55.0], [400.0, 10.0]]);
    assert_eq!(pieces_of_one_line(&[c, a, b]), [1, 2, 0], "in order along x, whichever way each was read");
    let bar = [[100.0, 20.0], [101.0, 140.0]];
    assert_eq!(pieces_of_one_line(&[a, bar, b, c]), [0, 2, 3], "an error bar in a gap is no piece");
    let beside = [[20.0, 300.0], [80.0, 300.0]];
    assert_eq!(pieces_of_one_line(&[a, beside, b, c]), [0, 2, 3], "one alongside is another line");
    let elsewhere = [[95.0, 300.0], [108.0, 300.0]];
    assert_eq!(pieces_of_one_line(&[a, elsewhere, b, c]), [0, 2, 3], "one the line would leave its way for");
    // a line that steps up and stays there leaves its way for nothing
    let up = [[405.0, 300.0], [500.0, 300.0]];
    assert_eq!(pieces_of_one_line(&[a, b, c, up]), [0, 1, 2, 3]);
    assert!(pieces_of_one_line(&[]).is_empty());
}

#[test]
fn a_join_along_x_draws_a_straight_step_and_says_so() {
    let line = |p: &[(f64, f64)]| -> Vec<LinePoint> { p.iter().map(|&(x, y)| LinePoint { x, y, role: None, meta: None }).collect() };
    // turning at its end, where the nearest ends would meet the wrong way round
    let left = line(&[(0.0, 0.0), (50.0, 90.0), (60.0, 20.0)]);
    let right = line(&[(200.0, 25.0), (100.0, 60.0)]);
    for joined in [join_along_x(&left, &right), join_along_x(&right, &left)] {
        let measured: Vec<(f64, f64)> = joined.iter().filter(|p| p.role.is_none()).map(|p| (p.x, p.y)).collect();
        assert_eq!(measured, [(0.0, 0.0), (50.0, 90.0), (60.0, 20.0), (100.0, 60.0), (200.0, 25.0)]);
        let step: Vec<&LinePoint> = joined.iter().filter(|p| p.role == Some(LinePointRole::Bridged)).collect();
        assert!(step.len() > 15 && step.iter().all(|p| (p.y - (p.x - 40.0)).abs() < 1e-9 && p.x > 60.0 && p.x < 100.0));
    }
    assert_eq!(join_along_x(&left, &[]).len(), 3);
}

#[test]
fn a_speck_far_above_the_end_of_the_line_is_no_part_of_it() {
    // the line, a letter up to the left of it and a tick down to the right
    let pieces = [[[100.0, 200.0], [300.0, 190.0]], [[320.0, 188.0], [500.0, 150.0]], [[60.0, 40.0], [70.0, 44.0]], [[520.0, 300.0], [526.0, 330.0]]];
    assert_eq!(pieces_of_one_line(&pieces), [0, 1]);
}

#[test]
fn a_steep_first_stretch_stays() {
    let pieces = [[[100.0, 100.0], [300.0, 90.0]], [[84.0, 220.0], [92.0, 118.0]]];
    assert_eq!(pieces_of_one_line(&pieces), [1, 0]);
}
