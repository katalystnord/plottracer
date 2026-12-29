//! A line that runs along the edge of the plot is read there too. Cases: docs/v3.8-autotrace-cases.md.
use plottracer_core::algorithms::find_lines::ink::Box;
use plottracer_core::algorithms::find_lines::lines::{find_lines, FindLinesOptions};

const W: usize = 300;
const H: usize = 200;
const PLOT: Box = Box { x0: 30.0, y0: 20.0, x1: 270.0, y1: 170.0 };

struct Picture(Vec<u8>);
impl Picture {
    fn new() -> Self {
        Picture(vec![255; W * H * 4])
    }
    fn dot(&mut self, x: usize, y: usize, c: [u8; 3]) {
        self.0[(y * W + x) * 4..][..3].copy_from_slice(&c);
    }
    fn frame(mut self, c: [u8; 3]) -> Self {
        for x in 30..=270 {
            self.dot(x, 20, c);
            self.dot(x, 170, c);
        }
        for y in 20..=170 {
            self.dot(30, y, c);
            self.dot(270, y, c);
        }
        self
    }
    /// Ticks outward and inward along the bottom.
    fn ticks(mut self, c: [u8; 3]) -> Self {
        for x in (30..=270).step_by(40) {
            for y in 166..=175 {
                self.dot(x, y, c);
            }
        }
        self
    }
    /// Two pixels thick: down to the bottom edge at two fifths of the way, and along it from there.
    fn falling(mut self, c: [u8; 3]) -> Self {
        for x in 34..266 {
            let y = if x < 130 { 40 + (x - 34) * 129 / 96 } else { 169 };
            for y in y..y + 2 {
                self.dot(x, y, c);
            }
        }
        self
    }
    fn longest(&self, ink: [f64; 3]) -> (f64, f64, usize) {
        let opts = FindLinesOptions { contour: false, masks: vec![], colours_are_levels: false, residual_tolerance: None, other_inks: vec![] };
        let found = find_lines(&self.0, W, H, ink, PLOT, &opts);
        let of = |l: &[[f64; 2]]| (l.iter().map(|p| p[0]).fold(f64::MAX, f64::min), l.iter().map(|p| p[0]).fold(f64::MIN, f64::max));
        let l = found.lines.iter().map(|l| of(&l.points)).max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0))).unwrap_or((0.0, 0.0));
        (l.0, l.1, found.lines.len())
    }
}

#[test]
fn a_red_line_along_a_black_axis_is_read_to_its_end() {
    let (from, to, n) = Picture::new().frame([0, 0, 0]).ticks([0, 0, 0]).falling([214, 39, 40]).longest([214.0, 39.0, 40.0]);
    assert!(from < 38.0 && to > 258.0 && n == 1, "one line from {from} to {to}, of {n}");
}

#[test]
fn a_line_along_the_edge_of_a_plot_without_a_frame_is_read_to_its_end() {
    let (from, to, n) = Picture::new().falling([0, 0, 0]).longest([0.0, 0.0, 0.0]);
    assert!(from < 38.0 && to > 258.0 && n == 1, "one line from {from} to {to}, of {n}");
}

#[test]
fn a_black_frame_is_no_part_of_a_black_line() {
    let (_, to, _) = Picture::new().frame([0, 0, 0]).ticks([0, 0, 0]).falling([0, 0, 0]).longest([0.0, 0.0, 0.0]);
    assert!(to < 140.0, "the frame was read to {to}");
}

#[test]
fn black_ticks_on_a_plot_without_a_frame_are_no_lines() {
    let mut p = Picture::new().ticks([0, 0, 0]);
    for x in 34..266 {
        p.dot(x, 60, [0, 0, 0]);
        p.dot(x, 61, [0, 0, 0]);
    }
    assert_eq!(p.longest([0.0, 0.0, 0.0]).2, 1);
}
