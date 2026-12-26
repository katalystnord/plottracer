//! The size of a bubble: what a key makes of a width. Cases: docs/v3.3-bubble-cases.md.

use plottracer_core::model::plot_data_format::KeyBubble;
use plottracer_engine::bubbles::{read_size_key, size_scale};

fn key(of: &[(f64, f64)]) -> Vec<KeyBubble> {
    of.iter().map(|&(diameter, v)| KeyBubble { x: 0.0, y: 0.0, diameter, value: Some(v) }).collect()
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a}, {b} wanted");
}

#[test]
fn one_circle_says_what_an_area_is_worth() {
    let s = size_scale(&key(&[(20.0, 100.0)])).unwrap();
    near(s.size(40.0), 400.0);
    near(s.diameter(400.0).unwrap(), 40.0);
    assert!(size_scale(&[]).is_none());
}

#[test]
fn two_circles_say_where_the_areas_begin() {
    // value = 50 + d² / 10
    let s = size_scale(&key(&[(10.0, 60.0), (30.0, 140.0)])).unwrap();
    near(s.size(20.0), 90.0);
    near(s.diameter(90.0).unwrap(), 20.0);
}

#[test]
fn three_circles_tell_sizes_by_area_from_sizes_by_width() {
    let area = size_scale(&key(&[(10.0, 100.0), (20.0, 400.0), (30.0, 900.0)])).unwrap();
    near(area.size(25.0), 625.0);
    let width = size_scale(&key(&[(10.0, 5.0), (20.0, 10.0), (30.0, 15.0)])).unwrap();
    near(width.size(25.0), 12.5);
    near(width.diameter(12.5).unwrap(), 25.0);
}

#[test]
fn a_key_circle_without_a_value_says_nothing() {
    let mut k = key(&[(20.0, 100.0), (30.0, 1.0)]);
    k[1].value = None;
    near(size_scale(&k).unwrap().size(40.0), 400.0);
}

#[test]
fn a_key_takes_the_numbers_beside_its_circles() {
    let word = |t: &str, x: f64, y: f64| (t.to_string(), [x - 15.0, y - 6.0, x + 15.0, y + 6.0]);
    let circles = [(50.0, 20.0, 5.0), (50.0, 50.0, 10.0), (50.0, 100.0, 20.0)];
    let beside = [word("Surface", 60.0, 0.0), word("1,000", 90.0, 21.0), word("4k", 90.0, 50.0), word("16000", 90.0, 99.0)];
    let v = |k: Vec<KeyBubble>| k.iter().map(|k| k.value).collect::<Vec<_>>();
    assert_eq!(v(read_size_key(&circles, &beside)), [Some(1000.0), Some(4000.0), Some(16000.0)]);
    // a round digit is no circle of the key
    let digits = [circles[0], circles[1], circles[2], (85.0, 99.0, 4.0), (95.0, 99.0, 4.0)];
    assert_eq!(read_size_key(&digits, &beside).len(), 3);
    // in a row, with the numbers under them
    let row = [(20.0, 20.0, 5.0), (60.0, 20.0, 10.0), (120.0, 20.0, 20.0)];
    let under = [word("1", 20.0, 50.0), word("2.5", 60.0, 50.0), word("5", 120.0, 50.0)];
    assert_eq!(v(read_size_key(&row, &under)), [Some(1.0), Some(2.5), Some(5.0)]);
    // a larger circle for a smaller number was misread: the circles stay, the numbers are typed
    let wrong = [word("9", 90.0, 21.0), word("4", 90.0, 50.0), word("16", 90.0, 99.0)];
    assert_eq!(v(read_size_key(&circles, &wrong)), [None, None, None]);
}
