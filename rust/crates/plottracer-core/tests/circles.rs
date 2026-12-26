//! Bubbles found by their edges, however they are drawn.

use plottracer_core::algorithms::circles::{find_circles, Circle};
use plottracer_core::algorithms::sample_pixel::PixelSource;

const W: usize = 600;
const H: usize = 450;

struct Page(Vec<[f64; 3]>);

impl Page {
    fn new() -> Self {
        Page(vec![[255.0; 3]; W * H])
    }

    /// A disc with a smooth edge, `alpha` of it covering what is under it, and an outline a pixel wide where asked.
    fn disc(&mut self, x: f64, y: f64, r: f64, color: [f64; 3], alpha: f64, line: Option<[f64; 3]>) {
        for py in 0..H {
            for px in 0..W {
                let d = (px as f64 + 0.5 - x).hypot(py as f64 + 0.5 - y);
                let p = &mut self.0[py * W + px];
                let cover = (r - d + 0.5).clamp(0.0, 1.0) * alpha;
                (0..3).for_each(|c| p[c] += (color[c] - p[c]) * cover);
                if let Some(l) = line {
                    let on = (1.0 - (d - r).abs()).clamp(0.0, 1.0);
                    (0..3).for_each(|c| p[c] += (l[c] - p[c]) * on);
                }
            }
        }
    }

    fn found(&self, radii: (f64, f64)) -> Vec<Circle> {
        let data: Vec<u8> = self.0.iter().flat_map(|p| [p[0].round() as u8, p[1].round() as u8, p[2].round() as u8, 255]).collect();
        find_circles(&PixelSource { data: &data, width: W, height: H }, (0.0, 0.0, W as f64, H as f64), radii)
    }
}

fn check(got: &[Circle], want: &[(f64, f64, f64)], what: &str) {
    for w in want {
        let near = got.iter().any(|g| (g.x - w.0).hypot(g.y - w.1) < 1.0 && (g.r - w.2).abs() < 1.0);
        assert!(near, "{what}: no {w:?} in {got:?}");
    }
    assert_eq!(got.len(), want.len(), "{what}: {got:?}");
}

const BLUE: [f64; 3] = [31.0, 119.0, 180.0];
const RED: [f64; 3] = [214.0, 39.0, 40.0];

#[test]
fn bubbles_apart_have_their_middles_and_sizes() {
    let at = [(80.0, 90.0, 6.3), (200.0, 100.0, 15.5), (330.5, 120.2, 28.0), (480.0, 200.0, 60.0), (120.0, 300.0, 41.7), (300.0, 350.0, 9.0)];
    for (line, alpha, what) in [(None, 1.0, "filled"), (Some([255.0; 3]), 0.6, "a white outline"), (Some([0.0; 3]), 0.5, "a black outline"), (Some(BLUE), 0.0, "an outline alone")] {
        let mut p = Page::new();
        at.iter().for_each(|c| p.disc(c.0, c.1, c.2, BLUE, alpha, line));
        check(&p.found((4.0, 90.0)), &at, what);
    }
}

#[test]
fn bubbles_over_each_other_are_each_found() {
    let at = [(200.0, 200.0, 50.0), (260.0, 220.0, 40.0), (230.0, 160.0, 25.0), (215.0, 205.0, 12.0), (420.0, 250.0, 70.0), (470.0, 190.0, 30.0)];
    for alpha in [0.5, 0.7] {
        let mut p = Page::new();
        at.iter().enumerate().for_each(|(i, c)| p.disc(c.0, c.1, c.2, if i % 2 == 0 { BLUE } else { RED }, alpha, None));
        check(&p.found((4.0, 90.0)), &at, "see-through");
    }
    let mut p = Page::new();
    let solid = [(200.0, 200.0, 50.0), (270.0, 220.0, 40.0), (420.0, 250.0, 70.0), (490.0, 190.0, 30.0)];
    solid.iter().enumerate().for_each(|(i, c)| p.disc(c.0, c.1, c.2, if i % 2 == 0 { BLUE } else { RED }, 1.0, Some([255.0; 3])));
    check(&p.found((4.0, 90.0)), &solid, "solid, one partly behind another");
}

#[test]
fn a_frame_a_grid_and_a_line_are_no_bubbles() {
    let mut p = Page::new();
    for k in 0..6 {
        for i in 0..W {
            p.0[(40 + 70 * k) * W + i] = [120.0; 3];
        }
        for j in 0..H {
            p.0[j * W + 50 + 90 * k] = [120.0; 3];
        }
    }
    for i in 0..W {
        let y = 220.0 + 90.0 * (i as f64 / 60.0).sin();
        for d in 0..3 {
            p.0[(y as usize + d) * W + i] = RED;
        }
    }
    assert_eq!(p.found((4.0, 90.0)), []);
    let at = [(300.0, 215.0, 33.0)];
    p.disc(300.0, 215.0, 33.0, BLUE, 0.6, None);
    check(&p.found((4.0, 90.0)), &at, "a bubble on them");
}

#[test]
fn the_fill_is_the_bubble_s_and_not_its_name_s() {
    let mut p = Page::new();
    p.disc(200.0, 200.0, 40.0, BLUE, 1.0, None);
    for y in 194..206 {
        for x in (170..230).filter(|x| x % 4 < 2) {
            p.0[y * W + x] = [255.0; 3];
        }
    }
    let got = p.found((4.0, 90.0));
    check(&got, &[(200.0, 200.0, 40.0)], "with a name");
    assert!((0..3).all(|k| (got[0].color[k] - BLUE[k]).abs() < 4.0), "{got:?}");
}
