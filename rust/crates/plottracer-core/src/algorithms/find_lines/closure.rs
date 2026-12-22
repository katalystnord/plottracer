//! Rust port of `algorithms/findLines/closure.ts`: does a hand-captured line CLOSE in the ink? A hand-captured
//! contour line is closed by the same ink check as a found one.
//!
//! NOT A DISTANCE RULE: a traced loop's two ends land 9-14 px apart while a single traced dash's can be 3.6 px
//! apart, so how close the ends are cannot tell closed from open. What can: the points turn through one full loop,
//! AND the gap between the two ends is covered by the line's own ink.

use super::geom::{hermite_default, js, sub, unit, Pt};
use super::ink::{ink_coverage_of, Rgb};
use std::f64::consts::PI;

/// Signed turning summed at each vertex: right for sparse clicks, where `net_turn`'s 3 px resampling (made for
/// Find lines' pixel-dense lines) repeats points and measures nonsense.
fn vertex_turn(p: &[Pt]) -> f64 {
    let mut acc = 0.0;
    for i in 1..p.len().saturating_sub(1) {
        let a = js::atan2(p[i][1] - p[i - 1][1], p[i][0] - p[i - 1][0]);
        let b = js::atan2(p[i + 1][1] - p[i][1], p[i + 1][0] - p[i][0]);
        let mut d = b - a;
        while d > PI {
            d -= 2.0 * PI;
        }
        while d < -PI {
            d += 2.0 * PI;
        }
        acc += d;
    }
    acc
}

pub fn ink_closes_loop(rgba: &[u8], w: usize, h: usize, points: &[Pt], ink: Rgb, max_gap: f64) -> bool {
    if points.len() < 6 {
        return false;
    }
    let (a, b) = (points[points.len() - 1], points[0]);
    if a[0] == b[0] && a[1] == b[1] {
        return false; // already closed
    }
    // nearly a full turn without the gap (a loop clicked most of the way round), and not more than one (a spiral)
    let turn = vertex_turn(points).abs();
    if turn < 2.0 * PI - 1.6 || turn > 2.0 * PI + 0.8 {
        return false;
    }
    let gap = js::hypot2(b[0] - a[0], b[1] - a[1]);
    if gap > max_gap {
        return false;
    }
    if gap < 1.0 {
        return true;
    }
    // the gap is tested along the same fair curve Find lines bridges with: a loop's ink follows the curve, not the
    // straight chord between the ends
    let t_out = unit(sub(a, points[points.len() - 2]));
    let t_in = unit(sub(points[1], b));
    let mut path = vec![a];
    path.extend(hermite_default(a, t_out, b, t_in));
    path.push(b);
    // coverage in a window around that path only, with margin for the background estimate (a 9 px closing)
    let m = 14.0;
    let x0 = js::max(0.0, js::min_of(path.iter().map(|p| p[0])).floor() - m);
    let y0 = js::max(0.0, js::min_of(path.iter().map(|p| p[1])).floor() - m);
    let x1 = js::min(w as f64 - 1.0, js::max_of(path.iter().map(|p| p[0])).ceil() + m);
    let y1 = js::min(h as f64 - 1.0, js::max_of(path.iter().map(|p| p[1])).ceil() + m);
    let (x0u, y0u, x1u) = (x0 as usize, y0 as usize, x1 as usize);
    let (cw, ch) = ((x1 - x0 + 1.0) as usize, (y1 - y0 + 1.0) as usize);
    let mut crop = vec![0u8; cw * ch * 4];
    for y in 0..ch {
        let src = &rgba[((y0u + y) * w + x0u) * 4..((y0u + y) * w + x1u + 1) * 4];
        crop[y * cw * 4..y * cw * 4 + src.len()].copy_from_slice(src);
    }
    let cov = ink_coverage_of(&crop, cw, ch, ink);
    let on_ink = |x: f64, y: f64| -> bool {
        for dy in -2..=2 {
            for dx in -2..=2 {
                let xx = js::round(x) - x0 + dx as f64;
                let yy = js::round(y) - y0 + dy as f64;
                if xx < 0.0 || yy < 0.0 || xx >= cw as f64 || yy >= ch as f64 {
                    continue;
                }
                let i = yy as usize * cw + xx as usize;
                if cov.alpha[i] > 0.3 && cov.residual[i] < 70.0 && cov.contrast[i] > 40.0 {
                    return true;
                }
            }
        }
        false
    };
    let hit = path.iter().filter(|p| on_ink(p[0], p[1])).count();
    hit as f64 / path.len() as f64 >= 0.85
}
