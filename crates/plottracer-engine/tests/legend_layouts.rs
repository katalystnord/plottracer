//! Where a legend's samples and names stand. Cases: docs/v3.8-autotrace-cases.md.

use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::data_area::DataArea;
use plottracer_engine::legend_read::{read_legend_from_pixels, whole_legend, LegendEntry, OcrWord};
use plottracer_engine::picture_axes::Detection;

const W: usize = 260;
const H: usize = 120;
const COLORS: [[u8; 3]; 3] = [[20, 20, 20], [200, 30, 30], [30, 60, 200]];

struct Legend {
    rgba: Vec<u8>,
    words: Vec<OcrWord>,
}

impl Legend {
    fn new() -> Self {
        Legend { rgba: vec![255; W * H * 4], words: Vec::new() }
    }
    fn fill(&mut self, b: IBox, c: [u8; 3]) {
        for y in b.y0 as usize..=b.y1 as usize {
            for x in b.x0 as usize..=b.x1 as usize {
                self.rgba[(y * W + x) * 4..][..3].copy_from_slice(&c);
            }
        }
    }
    /// A word 12 high, its letters as strokes in black.
    fn word(&mut self, text: &str, x0: f64, y0: f64) {
        let bbox = IBox { x0, y0, x1: x0 + 7.0 * text.len() as f64, y1: y0 + 12.0 };
        for k in 0..text.len() {
            let x = x0 + 7.0 * k as f64 + 1.0;
            self.fill(IBox { x0: x, y0: y0 + 1.0, x1: x + 2.0, y1: y0 + 11.0 }, [0, 0, 0]);
        }
        self.words.push(OcrWord { text: text.into(), bbox });
    }
    fn sample(&mut self, x: f64, y: f64, c: [u8; 3]) {
        self.fill(IBox { x0: x - 4.0, y0: y - 4.0, x1: x + 4.0, y1: y + 4.0 }, c);
    }
    fn read(&self) -> Vec<LegendEntry> {
        read_legend_from_pixels(&self.words, &self.rgba, W, H, &IBox { x0: 0.0, y0: 0.0, x1: W as f64 - 1.0, y1: H as f64 - 1.0 })
    }
}

fn close(e: &LegendEntry, c: [u8; 3]) -> bool {
    e.colour.is_some_and(|q| (0..3).all(|k| (q[k] - f64::from(c[k])).abs() < 20.0))
}

#[test]
fn a_name_with_a_wide_space_in_it_is_one_name() {
    let mut l = Legend::new();
    for (i, c) in COLORS.iter().enumerate() {
        let y = 10.0 + 30.0 * i as f64;
        l.sample(20.0, y + 6.0, *c);
        l.word(&format!("solver{i}"), 40.0, y);
        l.word("model", 40.0 + 49.0 + 15.0, y);
    }
    let got = l.read();
    assert_eq!(got.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["solver0 model", "solver1 model", "solver2 model"]);
    assert!(got.iter().zip(COLORS).all(|(e, c)| close(e, c)), "{got:?}");
}

#[test]
fn two_entries_on_one_row_stay_two() {
    let mut l = Legend::new();
    l.sample(20.0, 16.0, COLORS[1]);
    l.word("alpha", 40.0, 10.0);
    l.sample(90.0, 16.0, COLORS[2]);
    l.word("beta", 105.0, 10.0);
    let got = l.read();
    assert_eq!(got.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["alpha", "beta"]);
}

#[test]
fn samples_right_of_the_names_are_the_samples() {
    // names set to the left, and names set to the right
    for right in [false, true] {
        let mut l = Legend::new();
        for (i, (name, c)) in ["Bac", "Prochlo", "Synecho"].iter().zip(COLORS).enumerate() {
            let y = 10.0 + 30.0 * i as f64;
            l.word(name, if right { 100.0 - 7.0 * name.len() as f64 } else { 40.0 }, y);
            l.sample(if right { 118.0 } else { 107.0 }, y + 6.0, c);
        }
        let got = l.read();
        assert_eq!(got.len(), 3);
        assert!(got.iter().zip(COLORS).all(|(e, c)| close(e, c)), "{right} {got:?}");
    }
}

fn part(cls: &str, score: f64, b: [f64; 4]) -> Detection {
    Detection { cls: cls.into(), score, r#box: IBox { x0: b[0], y0: b[1], x1: b[2], y1: b[3] } }
}

fn area(b: [f64; 4]) -> DataArea {
    DataArea { x: b[0], y: b[1], width: b[2] - b[0], height: b[3] - b[1] }
}

/// Four names, 30 apart, each with its sample left or right of it.
fn four(right: bool) -> Vec<Detection> {
    (0..4)
        .flat_map(|i| {
            let y = 20.0 + 30.0 * f64::from(i);
            let s = if right { 210.0 } else { 70.0 };
            [part("legend_label", 0.9, [100.0, y, 200.0, y + 20.0]), part("legend_marker", 0.6, [s, y + 4.0, s + 20.0, y + 16.0])]
        })
        .collect()
}

#[test]
fn a_frame_that_leaves_out_samples_and_rows_grows_to_hold_them() {
    let got = whole_legend(&four(false), area([99.0, 80.0, 201.0, 130.0]));
    assert_eq!(got, area([70.0, 20.0, 201.0, 130.0]));
}

#[test]
fn a_frame_round_the_samples_alone_grows_to_the_names() {
    let got = whole_legend(&four(true), area([208.0, 18.0, 232.0, 132.0]));
    assert_eq!(got, area([100.0, 18.0, 232.0, 132.0]));
}

#[test]
fn a_whole_frame_and_what_stands_apart_from_it_stay_as_they_are() {
    let mut parts = four(false);
    let whole = area([60.0, 10.0, 210.0, 140.0]);
    assert_eq!(whole_legend(&parts, whole), whole);
    // the legend of a panel further down is another one
    parts.extend([part("legend_label", 0.9, [100.0, 400.0, 200.0, 420.0]), part("legend_marker", 0.6, [70.0, 404.0, 90.0, 416.0])]);
    assert_eq!(whole_legend(&parts, whole), whole);
    // nor does a name without a sample belong to it
    parts.push(part("legend_label", 0.9, [100.0, 145.0, 200.0, 165.0]));
    assert_eq!(whole_legend(&parts, whole), whole);
}

#[test]
fn names_alone_take_the_less_certain_frame_that_holds_them() {
    let names = area([100.0, 50.0, 200.0, 100.0]);
    let mut parts = vec![part("legend_label", 0.53, [100.0, 50.0, 200.0, 70.0]), part("legend_label", 0.51, [100.0, 80.0, 200.0, 100.0])];
    parts.push(part("legend_area", 0.3, [100.0, 10.0, 200.0, 75.0]));
    assert_eq!(whole_legend(&parts, names), names, "a frame that cuts a name is none");
    parts.push(part("legend_area", 0.24, [60.0, 15.0, 205.0, 110.0]));
    assert_eq!(whole_legend(&parts, names), area([60.0, 15.0, 205.0, 110.0]));
}
