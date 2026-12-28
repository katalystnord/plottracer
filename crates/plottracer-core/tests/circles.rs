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

/// As in a chart of agreement: the largest bubbles lie under their neighbors, which hide much of their edge.
#[test]
fn a_large_bubble_under_its_neighbors_is_found() {
    let mut p = Page::new();
    let all = [(300.0, 225.0, 95.0, BLUE), (420.0, 225.0, 80.0, RED), (300.0, 350.0, 70.0, [250.0, 180.0, 70.0])];
    for &(x, y, r, c) in &all {
        p.disc(x, y, r, c, 0.92, None);
    }
    check(&p.found((4.0, 112.0)), &all.map(|(x, y, r, _)| (x, y, r)), "in a heap");
}

/// A figure stretched a little one way has bubbles that are not quite round, which shows on large ones.
#[test]
fn a_large_faint_bubble_a_little_out_of_round_is_found() {
    let mut p = Page::new();
    for y in 0..H {
        for x in 0..W {
            let d = ((x as f64 + 0.5 - 300.0) / 1.028).hypot(y as f64 + 0.5 - 225.0);
            let cover = (150.0 - d + 0.5).clamp(0.0, 1.0);
            let to = [214.0, 228.0, 240.0];
            let at = &mut p.0[y * W + x];
            (0..3).for_each(|c| at[c] += (to[c] - at[c]) * cover);
        }
    }
    let got = p.found((4.0, 200.0));
    assert_eq!(got.len(), 1, "{got:?}");
    assert!((got[0].x - 300.0).hypot(got[0].y - 225.0) < 2.0 && (got[0].r - 152.0).abs() < 2.5, "{got:?}");
}

/// Lines of print have edges everywhere, so that a large circle laid through them meets one at most of its steps.
#[test]
fn print_is_no_large_bubble() {
    let mut p = Page::new();
    let mut n = 7u64;
    let mut next = |k: u64| {
        n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (n >> 33) % k
    };
    for line in 0..18 {
        for letter in 0..60 {
            let (x, y) = (60 + letter * 8, 60 + line * 18);
            for _ in 0..3 {
                let (dx, dy, down) = (next(6) as usize, next(9) as usize, next(2) == 0);
                for i in 0..if down { 10 - dy } else { 6 - dx } {
                    let (px, py) = if down { (x + dx, y + dy + i) } else { (x + dx + i, y + dy) };
                    p.0[py * W + px] = [20.0; 3];
                }
            }
        }
    }
    let got = p.found((20.0, 200.0));
    assert!(got.is_empty(), "{got:?}");
}

/// A large picture with a light grid: every middle once looked at all of the grid, and the window stood still for it.
#[test]
fn a_large_figure_with_a_grid_is_searched_in_seconds() {
    let (w, h, p) = (1600usize, 1200usize, 133usize);
    let mut data = vec![255u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let (cx, cy) = ((x / p * p + p / 2) as f64, (y / p * p + p / 2) as f64);
            let r = p as f64 * (0.15 + 0.06 * ((x / p * 7 + y / p * 3) % 5) as f64);
            let cover = 0.8 * (r - (x as f64 + 0.5 - cx).hypot(y as f64 + 0.5 - cy) + 0.5).clamp(0.0, 1.0);
            let paper = if x % 47 == 0 || y % 47 == 0 { 215.0 } else { 255.0 };
            for (c, ink) in [60.0, 120.0, 200.0].into_iter().enumerate() {
                data[(y * w + x) * 4 + c] = (paper + (ink - paper) * cover) as u8;
            }
        }
    }
    let start = std::time::Instant::now();
    let found = find_circles(&PixelSource { data: &data, width: w, height: h }, (0.0, 0.0, w as f64, h as f64), (3.5, 600.0));
    assert_eq!(found.len(), 12 * 9);
    // 1 s here, and 6 s before: room for a slower machine
    assert!(start.elapsed().as_secs_f64() < 5.0, "{:?}", start.elapsed());
}
