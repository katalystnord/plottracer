//! The center and the turns of a spider's grid. Cases: docs/v3.8-autotrace-cases.md.

use plottracer_core::algorithms::sample_pixel::PixelSource;
use plottracer_core::algorithms::spider_grid::SpiderGrid;
use std::f64::consts::{PI, TAU};

const W: usize = 420;
const H: usize = 360;

struct Picture(Vec<u8>);

impl Picture {
    fn new() -> Self {
        Picture(vec![255; W * H * 4])
    }
    fn line(&mut self, a: (f64, f64), b: (f64, f64), c: [u8; 3]) {
        // soft edges, as a chart is drawn: hard ones have the turns of the pixels themselves
        let len = (b.0 - a.0).hypot(b.1 - a.1).max(1e-9);
        let (ux, uy) = ((b.0 - a.0) / len, (b.1 - a.1) / len);
        for y in (a.1.min(b.1) - 2.0) as usize..=(a.1.max(b.1) + 2.0) as usize {
            for x in (a.0.min(b.0) - 2.0) as usize..=(a.0.max(b.0) + 2.0) as usize {
                let (dx, dy) = (x as f64 - a.0, y as f64 - a.1);
                let t = (dx * ux + dy * uy).clamp(0.0, len);
                let on = (1.5 - (dx - t * ux).hypot(dy - t * uy)).clamp(0.0, 1.0);
                for k in 0..3 {
                    let v = &mut self.0[(y * W + x) * 4 + k];
                    *v = (*v).min((255.0 - on * f64::from(255 - c[k])) as u8);
                }
            }
        }
    }
    /// A ring through the axes at these distances, one for each.
    fn ring(&mut self, at: (f64, f64), r: &[f64], c: [u8; 3]) {
        let p = |i: usize| {
            let turn = TAU * i as f64 / r.len() as f64 - PI / 2.0;
            (at.0 + r[i % r.len()] * turn.cos(), at.1 + r[i % r.len()] * turn.sin())
        };
        (0..r.len()).for_each(|i| self.line(p(i), p(i + 1), c));
    }
    fn grid(&self) -> SpiderGrid {
        SpiderGrid::of(&PixelSource { data: &self.0, width: W, height: H })
    }
}

const GRAY: [u8; 3] = [200, 200, 200];
const BLUE: [u8; 3] = [30, 80, 200];

/// The number of axes that repeats best, and the center.
fn best(g: &SpiderGrid) -> (usize, f64, f64) {
    let (_, n, x, y) = g.centers().into_iter().take(40).flat_map(|(x, y)| {
        let a = g.around(x, y);
        (3..=30).map(move |n| (a.repeats(n), n, x, y)).collect::<Vec<_>>()
    }).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    let (x, y) = g.sharpened(n, x, y);
    (n, x, y)
}

#[test]
fn rings_with_corners_and_no_axes_drawn_give_center_and_number() {
    for n in [3usize, 5, 6, 8] {
        let at = (190.0, 170.0);
        let mut p = Picture::new();
        (1..=5).for_each(|k| p.ring(at, &vec![26.0 * k as f64; n], GRAY));
        // a series, which has no turns
        p.ring(at, &(0..n).map(|i| 30.0 + 17.0 * ((i * 3) % n) as f64 % 90.0).collect::<Vec<_>>(), BLUE);
        let g = p.grid();
        let (found, x, y) = best(&g);
        // six axes are three, twice; the names tell them apart
        assert!(n % found == 0, "{n}: {found}");
        assert!(g.around(at.0, at.1).repeats(n) > 8.0);
        assert!((x - at.0).hypot(y - at.1) < 1.5, "{n}: {x} {y}");
    }
}

#[test]
fn round_rings_say_nothing_of_the_number_and_drawn_axes_do() {
    let at = (210.0, 180.0);
    let mut p = Picture::new();
    (1..=5).for_each(|k| p.ring(at, &[28.0 * k as f64; 180], GRAY));
    let g = p.grid();
    let a = g.around(at.0, at.1);
    assert!((3..=30).all(|n| a.repeats(n) < 9.0), "{:?}", (3..=30).map(|n| a.repeats(n)).collect::<Vec<_>>());
    // and the rings are what says where the center is
    let (x, y) = g.sharpened(3, at.0 + 4.0, at.1 - 3.0);
    assert!((x - at.0).hypot(y - at.1) < 1.0, "{x} {y}");
    for i in 0..7 {
        let t = TAU * i as f64 / 7.0;
        p.line(at, (at.0 + 140.0 * t.cos(), at.1 + 140.0 * t.sin()), GRAY);
    }
    assert_eq!(best(&p.grid()).0, 7);
}

#[test]
fn the_rings_stand_at_their_distance_along_the_axes() {
    let at = (190.0, 170.0);
    let mut p = Picture::new();
    [60.0, 120.0].iter().for_each(|r| p.ring(at, &[*r; 5], GRAY));
    let g = p.grid();
    let r = g.rings(at.0, at.1, Some((5, 0.0)));
    assert!(r[60] > 0.6 && r[120] > 0.6 && r[90] < 0.1, "{} {} {}", r[60], r[120], r[90]);
    assert!(g.rings(at.0, at.1, None)[60] < 0.3);
}

#[test]
#[ignore = "a clock"]
fn how_long() {
    let mut p = Picture::new();
    (1..=5).for_each(|k| p.ring((190.0, 170.0), &[26.0 * k as f64; 6], GRAY));
    let t = std::time::Instant::now();
    let g = p.grid();
    let c = g.centers();
    println!("centers {:?}", t.elapsed());
    let t = std::time::Instant::now();
    c.iter().for_each(|(x, y)| { g.around(*x, *y); });
    println!("around, {} {:?}", c.len(), t.elapsed());
    let (a, t) = (g.around(190.0, 170.0), std::time::Instant::now());
    (3..=30).for_each(|n| { a.repeats(n); });
    println!("repeats {:?}", t.elapsed());
}
