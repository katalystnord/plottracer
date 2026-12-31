//! The categories of a bar chart, from the names printed along it and from the bars themselves.

use plottracer_core::algorithms::find_lines::{from_drawing::PlacedDrawing, ink::Box as IBox};
use plottracer_engine::axis_detection::{bar_calibration_from_labels, DetectedCategories};
use plottracer_engine::data_area::DataArea;
use plottracer_engine::drawing_placement::PlacedText;
use plottracer_engine::label_calibration::read_axes_from_labels;

const FRAME: DataArea = DataArea { x: 100.0, y: 20.0, width: 400.0, height: 300.0 };

fn b(v: [i32; 4]) -> IBox {
    IBox { x0: v[0] as f64, y0: v[1] as f64, x1: v[2] as f64, y1: v[3] as f64 }
}

fn found(labels: &[[i32; 4]], bars: &[[i32; 4]], lying: bool) -> Option<DetectedCategories> {
    let none: [PlacedText; 0] = [];
    let mut read = read_axes_from_labels(&PlacedDrawing { shapes: Vec::new(), text: Vec::new(), px_per_pt: 1.2 }, &none, 600.0, 400.0);
    read.bars = bars.iter().map(|v| b(*v)).collect();
    let labels: Vec<IBox> = labels.iter().map(|v| b(*v)).collect();
    bar_calibration_from_labels(&read, &labels, Some(&FRAME), lying)?.categories
}

fn at(c: &DetectedCategories) -> (usize, [f64; 2], [f64; 2]) {
    (c.count, [c.first.0.round(), c.first.1.round()], [c.last.0.round(), c.last.1.round()])
}

#[test]
fn slanted_names_whose_boxes_lie_over_each_other_are_a_category_each() {
    // each name ends under its own category, 60 px apart, and is longer than that
    let names: Vec<[i32; 4]> = (0..6).map(|k| [150 + 60 * k - [40, 75, 90, 62, 70, 81][k as usize], 326, 154 + 60 * k, 400]).collect();
    let c = found(&names, &[], false).expect("categories");
    assert_eq!(at(&c), (6, [154.0, 320.0], [454.0, 320.0]));
    assert!(c.names.is_some());
}

#[test]
fn slanted_names_stay_apart_where_joining_them_would_come_out_even() {
    // three clumps of two and three names, their middles 200 px apart
    let names = [[40, 326, 101, 380], [95, 326, 201, 400], [250, 326, 302, 380], [290, 326, 403, 410], [440, 326, 504, 385]];
    let c = found(&names, &[], false).expect("categories");
    assert_eq!(c.count, 5, "{c:?}");
    // and two of them are always even
    let names = [[60, 326, 121, 380], [115, 326, 201, 400], [195, 326, 281, 380], [330, 326, 361, 410], [355, 326, 441, 385]];
    assert_eq!(found(&names, &[], false).expect("categories").count, 5);
}

#[test]
fn the_box_round_the_names_leaves_out_the_number_beside_it() {
    // the 0 of the value axis stands level with the axis line, just over the first name
    let names = [[66, 332, 121, 380], [115, 332, 201, 400], [195, 332, 281, 380], [280, 332, 361, 410]];
    let zero = [[80, 313, 90, 327]];
    let all: Vec<[i32; 4]> = names.iter().chain(&zero).copied().collect();
    let box_of = |labels: &[[i32; 4]]| found(labels, &[], false).unwrap().names.unwrap();
    assert!(box_of(&names).y < 325.0, "the margin reaches there");
    assert_eq!(box_of(&all).y, 327.0);
}

#[test]
fn close_rows_of_a_lying_chart_are_a_category_each() {
    let names: Vec<[i32; 4]> = (0..12).map(|k| [20 + 3 * k, 30 + 16 * k, 95, 44 + 16 * k]).collect();
    let c = found(&names, &[], true).expect("categories");
    assert_eq!(c.count, 12);
    assert!(c.first.1 > c.last.1, "the first is the lowest");
}

#[test]
fn the_words_of_one_name_stay_one_category() {
    // "Day 1", "Day 2", "Day 3", "Day 4": a drawing gives each word a box of its own
    let words: Vec<[i32; 4]> = (0..4).flat_map(|k| [[130 + 90 * k, 326, 154 + 90 * k, 338], [158 + 90 * k, 326, 165 + 90 * k, 338]]).collect();
    assert_eq!(found(&words, &[], false).expect("categories").count, 4);
}

#[test]
fn where_no_name_was_found_the_bars_say_where_the_categories_are() {
    let bars: Vec<[i32; 4]> = (0..4).map(|k| [130 + 100 * k, 200 - 30 * k, 170 + 100 * k, 320]).collect();
    let c = found(&[], &bars, false).expect("categories");
    assert_eq!(at(&c), (4, [150.0, 320.0], [450.0, 320.0]));
    assert!(c.names.is_none(), "there are none to read");
}

#[test]
fn bars_side_by_side_are_one_category_and_so_is_a_pile() {
    // three groups of two, touching
    let pairs: Vec<[i32; 4]> = (0..3).flat_map(|k| [[120 + 130 * k, 200, 160 + 130 * k, 320], [161 + 130 * k, 100, 201 + 130 * k, 320]]).collect();
    assert_eq!(at(&found(&[], &pairs, false).expect("categories")), (3, [161.0, 320.0], [421.0, 320.0]));
    // three columns of two parts
    let piles: Vec<[i32; 4]> = (0..3).flat_map(|k| [[120 + 130 * k, 200, 160 + 130 * k, 320], [120 + 130 * k, 100, 160 + 130 * k, 199]]).collect();
    assert_eq!(found(&[], &piles, false).expect("categories").count, 3);
}

#[test]
fn bars_that_stand_unevenly_say_nothing() {
    let bars = [[120, 200, 140, 320], [180, 200, 200, 320], [350, 200, 370, 320], [440, 200, 460, 320]];
    assert_eq!(found(&[], &bars, false), None);
}

#[test]
fn names_between_the_bars_and_the_edge_of_the_area_are_found_by_the_bars_foot() {
    // the detector took the row of letters into the plot area
    let bars: Vec<[i32; 4]> = (0..5).map(|k| [120 + 80 * k, 150, 150 + 80 * k, 296]).collect();
    let names: Vec<[i32; 4]> = (0..5).map(|k| [130 + 80 * k, 304, 140 + 80 * k, 314]).collect();
    let c = found(&names, &bars, false).expect("categories");
    assert!(c.count == 5 && c.names.is_some(), "{c:?}");
}
