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

/// Published charts print the size key in the legend's own box, under the colors.
#[test]
fn a_legends_circles_of_one_color_with_a_number_each_are_the_size_key() {
    use plottracer_core::algorithms::find_lines::ink::Box as IBox;
    use plottracer_engine::legend_read::LegendEntry;
    let zero = IBox { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 };
    let e = |name: &str, c: [f64; 3]| LegendEntry { name: name.into(), colour: Some(c), sample: None, text_box: zero, sample_box: None };
    let black = [0.0; 3];
    let legend = [e("0", [230.0, 120.0, 110.0]), e("A", [0.0, 160.0, 80.0]), e("0.1", black), e("50 papers", [8.0; 3]), e("1,200", black), e("Control", black)];
    assert_eq!(plottracer_engine::bubbles::told_by_size(&legend), [false, false, true, true, true, false]);
}

/// A picture blurs a key's last colors into its frame: the bubble drawn in the end's own color is found all the same.
#[test]
fn a_color_just_past_the_end_of_the_key_is_worth_the_end() {
    use plottracer_core::algorithms::color_bar::{ColorBarSample, ColorBarStrip, Point2D};
    use plottracer_core::algorithms::color_scale::{ColorScale, ColorScaleTick};
    use plottracer_engine::bubbles::{value_on_key, OnKey};
    let at = |x: f64| Point2D { x, y: 0.0 };
    // from red to green, its first 13 levels lost
    let samples = (0..=200).map(|i| i as f64 / 200.0).map(|t| ColorBarSample { t, rgb: [255.0 * (1.0 - t), 13.0 + 242.0 * t, 0.0], noise: 0.0 }).collect();
    let key = ColorScale { strip: ColorBarStrip { samples, from: at(0.0), to: at(200.0), thickness: 9.0 }, ticks: [ColorScaleTick { point: at(0.0), value: 0.0 }, ColorScaleTick { point: at(200.0), value: 10.0 }], log: false, edges: None };
    let Some(OnKey::Value(v, off)) = value_on_key(&key, [255.0, 0.0, 0.0]) else { panic!("no value") };
    assert!(v == 0.0 && off > 0.2 && off < 0.5, "{v} give or take {off}");
    let Some(OnKey::Value(v, off)) = value_on_key(&key, [127.5, 134.0, 0.0]) else { panic!("no value") };
    assert!((v - 5.0).abs() < 0.05 && off < 0.05, "{v} give or take {off}");
    for none in [[128.0, 128.0, 128.0], [255.0, 0.0, 90.0], [255.0; 3], [0.0; 3]] {
        assert_eq!(value_on_key(&key, none), None, "{none:?}");
    }
}

/// Circles of 10, 20 and 30 pixels printed 10, 40 and 90, the first number not read.
#[test]
fn a_key_circle_whose_number_is_unread_does_not_take_its_neighbors() {
    let word = |t: &str, x: f64, y: f64| (t.to_string(), [x - 8.0, y - 6.0, x + 8.0, y + 6.0]);
    let v = |c: &[(f64, f64, f64)], w: &[(String, [f64; 4])]| read_size_key(c, w).iter().map(|k| k.value).collect::<Vec<_>>();
    let column = [(20.0, 20.0, 5.0), (20.0, 45.0, 10.0), (20.0, 80.0, 15.0)];
    assert_eq!(v(&column, &[word("40", 60.0, 45.0), word("90", 60.0, 80.0)]), [None, Some(40.0), Some(90.0)]);
    assert_eq!(v(&column, &[word("10", 60.0, 20.0), word("90", 60.0, 80.0)]), [Some(10.0), None, Some(90.0)]);
    let row = [(20.0, 20.0, 5.0), (60.0, 20.0, 10.0), (120.0, 20.0, 20.0)];
    assert_eq!(v(&row, &[word("2", 60.0, 50.0), word("5", 120.0, 50.0)]), [None, Some(2.0), Some(5.0)]);
    // one inside the other, each number level with the top of its circle
    let nested = [(50.0, 90.0, 10.0), (50.0, 80.0, 20.0), (50.0, 60.0, 40.0)];
    let at_top = [word("10", 120.0, 80.0), word("40", 120.0, 60.0), word("160", 120.0, 20.0)];
    assert_eq!(v(&nested, &at_top), [Some(10.0), Some(40.0), Some(160.0)]);
    assert_eq!(v(&nested, &at_top[1..]), [None, Some(40.0), Some(160.0)]);
}
