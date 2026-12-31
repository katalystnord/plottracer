//! The names along an axis, from the boxes of the labels beside it.
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::axis_detection::names_beside_axes;
use plottracer_engine::data_area::DataArea;
use plottracer_engine::label_calibration::{AxesFromLabels, AxisFromLabels};

/// How many names are found along X, and where the first and the last stand. The figure is 400 wide from x = 100.
fn along_x(labels: &[(f64, f64, f64)]) -> Option<(usize, f64, f64)> {
    let none = |axis| AxisFromLabels { axis, outcome: Err("names".into()), pairs: vec![], unused: vec![], past: None };
    let labels = labels.iter().map(|&(x0, x1, h)| IBox { x0, y0: 310.0, x1, y1: 310.0 + h }).collect();
    let read = AxesFromLabels { x: none('x'), y: none('y'), points: None, data_area: Some(DataArea { x: 100.0, y: 50.0, width: 400.0, height: 250.0 }), tick_labels: Some(labels), bars: vec![], key: None, right: None, by_bars: false };
    names_beside_axes(&read)[0].as_ref().map(|n| (n.count, n.first.0, n.last.0))
}

#[test]
fn slanted_names_that_reach_over_each_other_are_counted_each_and_stand_at_their_ends() {
    // each ends at its place, and the longer it is the further back it begins
    let long = [90.0, 40.0, 130.0, 60.0, 75.0];
    let boxes: Vec<_> = long.iter().enumerate().map(|(i, w)| (140.0 + 80.0 * i as f64 - w, 140.0 + 80.0 * i as f64, w * 0.8)).collect();
    assert_eq!(along_x(&boxes), Some((5, 140.0, 460.0)));
    // slanted the other way they begin at their places
    let boxes: Vec<_> = long.iter().enumerate().map(|(i, w)| (140.0 + 80.0 * i as f64, 140.0 + 80.0 * i as f64 + w, w * 0.8)).collect();
    assert_eq!(along_x(&boxes), Some((5, 140.0, 460.0)));
}

#[test]
fn level_names_stand_at_their_middles_and_words_far_from_even_are_joined() {
    let boxes: Vec<_> = [30.0, 60.0, 50.0, 70.0].iter().enumerate().map(|(i, w)| (150.0 + 100.0 * i as f64 - w / 2.0, 150.0 + 100.0 * i as f64 + w / 2.0, 12.0)).collect();
    assert_eq!(along_x(&boxes), Some((4, 150.0, 450.0)));
    // "Cell | line" in two boxes, and two names of one
    assert_eq!(along_x(&[(130.0, 148.0, 12.0), (152.0, 170.0, 12.0), (230.0, 270.0, 12.0), (330.0, 370.0, 12.0)]), Some((3, 150.0, 350.0)));
}

/// The same up the left side: rows of text 20 high.
fn up_y(at: &[f64], height: f64) -> Option<(usize, f64, f64)> {
    let none = |axis| AxisFromLabels { axis, outcome: Err("names".into()), pairs: vec![], unused: vec![], past: None };
    let labels = at.iter().enumerate().map(|(i, y)| IBox { x0: 20.0 + (i % 3) as f64, y0: y - height / 2.0, x1: 95.0, y1: y + height / 2.0 }).collect();
    let read = AxesFromLabels { x: none('x'), y: none('y'), points: None, data_area: Some(DataArea { x: 100.0, y: 0.0, width: 400.0, height: 300.0 }), tick_labels: Some(labels), bars: vec![], key: None, right: None, by_bars: false };
    names_beside_axes(&read)[1].as_ref().map(|n| (n.count, n.first.1, n.last.1))
}

#[test]
fn close_rows_are_not_joined_and_a_missed_one_is_counted() {
    let rows: Vec<f64> = (0..10).map(|i| 20.0 + 28.0 * i as f64).collect();
    // the first name is the lowest
    assert_eq!(up_y(&rows, 20.0), Some((10, 272.0, 20.0)));
    // one boxed twice
    assert_eq!(up_y(&[&rows[..], &[105.0]].concat(), 20.0), Some((10, 272.0, 20.0)));
    let missed: Vec<f64> = rows.iter().copied().filter(|y| *y != 104.0).collect();
    assert_eq!(up_y(&missed, 20.0), Some((10, 272.0, 20.0)));
}
