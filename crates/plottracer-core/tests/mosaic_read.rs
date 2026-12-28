//! A mosaic's tiles off its picture, however it is drawn.

use plottracer_core::algorithms::mosaic_read::{mosaic_colors, read_mosaic, MosaicTile};
use plottracer_core::algorithms::sample_pixel::PixelSource;

const COLORS: [[u8; 3]; 3] = [[31, 78, 121], [95, 180, 224], [224, 164, 88]];
const STRIPS: [(f64, [f64; 3]); 4] = [(0.34, [0.5, 0.3, 0.2]), (0.3, [0.44, 0.4, 0.16]), (0.24, [0.3, 0.45, 0.25]), (0.12, [0.7, 0.2, 0.1])];
const W: usize = 500;
const H: usize = 400;

struct Drawn {
    line: Option<(usize, [u8; 3])>,
    gap: usize,
    names: bool,
    lying: bool,
    noise: i32,
}

/// The chart in a frame of 20 pixels of paper, and its tiles as they are drawn.
fn draw(d: &Drawn) -> (Vec<u8>, usize, usize, Vec<MosaicTile>) {
    let (pw, ph) = (W + 40, H + 40);
    let mut px = vec![[255u8; 3]; pw * ph];
    let mut truth = Vec::new();
    let mut x = 20.0;
    for (share, parts) in STRIPS {
        let x1 = x + share * (W - 3 * d.gap) as f64;
        let mut y = 20.0 + H as f64;
        for (k, part) in parts.iter().enumerate() {
            let y0 = y - part * (H - 2 * d.gap) as f64;
            let (a, b, c, e) = (x.round() as usize, x1.round() as usize, y0.round() as usize, y.round() as usize);
            for py in c..e {
                for qx in a..b {
                    px[py * pw + qx] = COLORS[k];
                    if let Some((l, ink)) = d.line {
                        if qx - a < l || b - qx <= l || py - c < l || e - py <= l {
                            px[py * pw + qx] = ink;
                        }
                    }
                }
            }
            if d.names && e - c > 24 {
                // strokes a letter high, over most of a narrow tile's width
                let m = (c + e) / 2;
                for qx in (a + 6..(a + 50).min(b - 6)).filter(|q| q % 5 < 3) {
                    (m - 6..m + 6).for_each(|py| px[py * pw + qx] = [255; 3]);
                }
            }
            truth.push(MosaicTile { x0: a as f64, y0: c as f64, x1: b as f64, y1: e as f64, color: COLORS[k].map(f64::from) });
            y = y0 - d.gap as f64;
        }
        x = x1 + d.gap as f64;
    }
    let mut seed = 7u32;
    let mut rgba = Vec::new();
    let (w, h) = if d.lying { (ph, pw) } else { (pw, ph) };
    for i in 0..w * h {
        let p = if d.lying { px[(i % w) * pw + i / w] } else { px[i] };
        for c in p {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let n = if d.noise > 0 { (seed >> 16) as i32 % (2 * d.noise + 1) - d.noise } else { 0 };
            rgba.push((i32::from(c) + n).clamp(0, 255) as u8);
        }
        rgba.push(255);
    }
    if d.lying {
        truth.iter_mut().for_each(|t| *t = MosaicTile { x0: t.y0, x1: t.y1, y0: t.x0, y1: t.x1, ..*t });
    }
    (rgba, w, h, truth)
}

fn check(d: &Drawn, what: &str) {
    let (data, w, h, truth) = draw(d);
    // marked by hand: a few pixels outside the chart
    let got = read_mosaic(&PixelSource { data: &data, width: w, height: h }, (16.0, 17.0, w as f64 - 33.0, h as f64 - 34.0), [255.0; 3]);
    assert_eq!(got.len(), truth.len(), "{what}: {got:?}");
    for t in &truth {
        let near = |g: &&MosaicTile| [g.x0 - t.x0, g.x1 - t.x1, g.y0 - t.y0, g.y1 - t.y1].iter().all(|e| e.abs() <= 2.5);
        assert!(got.iter().any(|g| near(&g) && (0..3).all(|c| (g.color[c] - t.color[c]).abs() < 10.0)), "{what}: no {t:?} in {got:?}");
    }
    assert_eq!(mosaic_colors(&got).len(), 3, "{what}");
}

#[test]
fn however_the_tiles_are_set_apart() {
    let plain = || Drawn { line: None, gap: 0, names: false, lying: false, noise: 0 };
    check(&plain(), "no lines");
    check(&Drawn { line: Some((1, [255; 3])), ..plain() }, "white lines");
    check(&Drawn { line: Some((1, [0; 3])), ..plain() }, "black lines");
    check(&Drawn { gap: 9, ..plain() }, "gaps");
    check(&Drawn { gap: 9, line: Some((1, [0; 3])), ..plain() }, "gaps and black outlines");
}

#[test]
fn names_printed_in_them_are_not_tiles_and_noise_is_not_a_color() {
    for line in [None, Some((1, [255; 3]))] {
        check(&Drawn { line, gap: 0, names: true, lying: false, noise: 0 }, "names");
        check(&Drawn { line, gap: 0, names: true, lying: false, noise: 5 }, "names and noise");
    }
}

#[test]
fn a_mosaic_lying_down_has_its_strips_in_rows() {
    check(&Drawn { line: Some((1, [255; 3])), gap: 0, names: false, lying: true, noise: 0 }, "white lines");
    check(&Drawn { line: None, gap: 9, names: false, lying: true, noise: 0 }, "gaps");
}

#[test]
fn paper_alone_has_no_tiles() {
    let data = vec![255u8; 200 * 200 * 4];
    assert!(read_mosaic(&PixelSource { data: &data, width: 200, height: 200 }, (0.0, 0.0, 200.0, 200.0), [255.0; 3]).is_empty());
}

/// Nothing drawn between the columns, and each column cut a little lower than the one before.
#[test]
fn columns_whose_tiles_nearly_line_up_are_still_columns() {
    let blues = [[222u8, 235, 247], [158, 202, 225], [107, 174, 214], [33, 113, 181]];
    let (w, h) = (400usize, 300usize);
    for step in [10, 25] {
        let mut px = vec![255u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let c = x / 100;
                let tile = [60 + step * c, 130 + step * c, 210 + step * c].iter().filter(|&&q| y >= q).count();
                px[(y * w + x) * 4..][..3].copy_from_slice(&blues[tile]);
            }
        }
        let got = read_mosaic(&PixelSource { data: &px, width: w, height: h }, (0.0, 0.0, w as f64, h as f64), [255.0; 3]);
        assert_eq!(got.len(), 16, "{step} pixels lower each: {got:?}");
        assert!(got.iter().all(|t| (t.x1 - t.x0 - 100.0).abs() < 2.0), "{got:?}");
    }
}
