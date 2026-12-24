//! Labels printed as powers of ten, told apart by where their ink stands. The digits are drawn as blocks: only their
//! places matter here, the reading is the models' (`plottracer-app/tests/auto_axes.rs`).

use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::drawing_placement::PlacedText;
use plottracer_engine::picture_axes::Picture;
use plottracer_engine::printed_power::{power_crops, power_text, powers_in_line};

const W: usize = 60;
const H: usize = 30;

fn print(ground: u8, blocks: &[[usize; 4]]) -> Vec<u8> {
    let mut d = [ground, ground, ground, 255].repeat(W * H);
    for &[x0, y0, x1, y1] in blocks {
        for y in y0..y1 {
            for x in x0..x1 {
                d[(y * W + x) * 4..][..3].fill(255 - ground);
            }
        }
    }
    d
}

fn parts(d: &[u8]) -> Option<((usize, usize), (usize, usize))> {
    let label = IBox { x0: 2.0, y0: 2.0, x1: 58.0, y1: 28.0 };
    power_crops(Picture { data: d, width: W, height: H }, &label).map(|(a, b)| ((a.width - 8, a.height - 8), (b.width - 8, b.height - 8)))
}

#[test]
fn a_raised_end_is_a_part_of_its_own_and_a_level_one_is_not() {
    let (one, nought) = ([10, 10, 14, 22], [16, 10, 24, 22]);
    let power = [26, 6, 30, 14];
    let (minus, digit) = ([26, 10, 30, 11], [32, 6, 36, 14]);
    for ground in [255, 0] {
        assert_eq!(parts(&print(ground, &[one, nought, power])), Some(((14, 12), (4, 8))));
        assert_eq!(parts(&print(ground, &[one, nought, minus, digit])), Some(((14, 12), (10, 8))));
        // 102; 10 with something far to the right of it; a lone digit with a power
        assert_eq!(parts(&print(ground, &[one, nought, [26, 10, 34, 22]])), None);
        assert_eq!(parts(&print(ground, &[one, nought, [40, 6, 44, 14]])), None);
        assert_eq!(parts(&print(ground, &[one, [16, 6, 20, 14]])), None);
    }
}

#[test]
fn a_tick_mark_beside_a_ten_is_no_exponent() {
    let (one, nought) = ([10, 10, 14, 22], [16, 10, 24, 22]);
    for ground in [255, 0] {
        for thick in [1, 2, 3] {
            assert_eq!(parts(&print(ground, &[one, nought, [26, 13, 36, 13 + thick]])), None, "{thick} px");
        }
    }
}

#[test]
fn only_a_ten_with_a_whole_number_is_a_power() {
    assert_eq!(power_text("10", "\u{2212}3").as_deref(), Some("10^-3"));
    assert_eq!(power_text("1 0", "+4").as_deref(), Some("10^4"));
    assert_eq!(power_text("18", "4"), None);
    assert_eq!(power_text("10", "th"), None);
    assert_eq!(power_text("10", "400"), None);
}

#[test]
fn a_missed_power_follows_the_ones_in_line_with_it() {
    let at = |s: &str, x: f64, y: f64| PlacedText { str: s.into(), r#box: IBox { x0: x, y0: y, x1: x + 20.0, y1: y + 12.0 }, size: 12.0, confidence: Some(90.0), alternatives: None };
    let up = vec![at("10^3", 5.0, 10.0), at("104", 5.0, 60.0), at("100", 200.0, 300.0), at("1000", 5.0, 90.0)];
    let read: Vec<String> = powers_in_line(up).into_iter().map(|t| t.str).collect();
    assert_eq!(read, ["10^3", "10^4", "100", "1000"]);
    let plain: Vec<String> = powers_in_line(vec![at("102", 5.0, 10.0), at("104", 5.0, 60.0)]).into_iter().map(|t| t.str).collect();
    assert_eq!(plain, ["102", "104"]);
}
