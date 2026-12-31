//! Which of two value axes a series is read on, where the figure says it by color: the numbers and the title beside an
//! axis are in the ink of its series. Cases: docs/v3.8-autotrace-cases.md. New in the Rust app.

use super::find_lines::ink::{Box, Rgb};
use super::line_style::paper_colour;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisSide {
    Left,
    Right,
}

/// For each color, the side whose axis is drawn in it; None where neither is, or both are.
pub fn axis_in_the_ink_of(rgba: &[u8], w: usize, h: usize, plot: Box, legend: Option<Box>, colors: &[Rgb]) -> Vec<Option<AxisSide>> {
    let paper = paper_colour(rgba, w, h);
    let reach = 0.25 * (plot.x1 - plot.x0);
    let (top, bottom) = ((plot.y0 - 6.0).max(0.0) as usize, ((plot.y1 + 6.0).max(0.0) as usize).min(h));
    let share = |from: f64, to: f64| -> Vec<f64> {
        let (mut of, mut all) = (vec![0usize; colors.len()], 0usize);
        for y in top..bottom {
            for x in from.max(0.0) as usize..(to.max(0.0) as usize).min(w) {
                if legend.is_some_and(|l| x as f64 >= l.x0 - 2.0 && x as f64 <= l.x1 + 2.0 && y as f64 >= l.y0 - 2.0 && y as f64 <= l.y1 + 2.0) {
                    continue;
                }
                let here: [f64; 3] = std::array::from_fn(|k| f64::from(rgba[(y * w + x) * 4 + k]) - paper[k]);
                if here.iter().fold(0.0f64, |m, v| m.max(v.abs())) < 60.0 {
                    continue;
                }
                all += 1;
                // small print is paler than its ink: what counts is that it lies between the ink and the paper
                let off = |c: &Rgb| {
                    let ink: [f64; 3] = std::array::from_fn(|k| c[k] - paper[k]);
                    let long = ink.iter().map(|v| v * v).sum::<f64>().max(1.0);
                    let t = (0..3).map(|k| ink[k] * here[k]).sum::<f64>() / long;
                    let away = (0..3).map(|k| (here[k] - t * ink[k]).powi(2)).sum::<f64>().sqrt();
                    if (0.3..1.2).contains(&t) { away / long.sqrt() } else { f64::INFINITY }
                };
                if let Some((i, d)) = colors.iter().map(off).enumerate().min_by(|a, b| a.1.total_cmp(&b.1)) {
                    of[i] += usize::from(d < 0.2);
                }
            }
        }
        of.into_iter().map(|n| if all < 30 { 0.0 } else { n as f64 / all as f64 }).collect()
    };
    let (left, right) = (share(plot.x0 - reach, plot.x0 - 2.0), share(plot.x1 + 3.0, plot.x1 + reach));
    left.into_iter()
        .zip(right)
        .map(|(l, r)| match (l, r) {
            _ if l >= 0.12 && 3.0 * r < l => Some(AxisSide::Left),
            _ if r >= 0.12 && 3.0 * l < r => Some(AxisSide::Right),
            _ => None,
        })
        .collect()
}
