//! The markers on a figure, by a small network of our own (`models/marker-model/MODEL-CARD.md`). It takes the picture
//! at its own size and answers at half of it: for each place whether a marker's middle is there, where exactly, how
//! wide the marker is, and which shape and fill it has.

use crate::picture::Picture;
use crate::runtime::{Model, Stop};
use plottracer_core::algorithms::find_lines::geom::js::exp;
use plottracer_engine::seen_markers::{SeenMarker, FAMILIES, FILLS};

/// The network halves its picture four times.
const STEP: usize = 16;
/// A larger picture is looked at smaller: on it the markers are large too.
const LONGEST: usize = 1600;
/// Less sure than this is nothing at all; how sure is sure enough is for who asks.
const LEAST: f64 = 0.15;
/// More than any figure has: noise read as markers must not take the time of the rest.
const MOST: usize = 5000;
const PLANES: usize = 4 + FAMILIES + FILLS;

struct Input {
    data: Vec<f32>,
    width: usize,
    height: usize,
    /// From the picture's pixels to the input's.
    scale: f64,
}

/// RGB in 0..1, white where the picture has ended. Smaller by whole-area means where the picture is too large.
fn to_input(img: &Picture) -> Input {
    let px = img.as_canvas();
    let scale = (LONGEST as f64 / img.width.max(img.height) as f64).min(1.0);
    let (w, h) = (((img.width as f64 * scale) as usize).max(1), ((img.height as f64 * scale) as usize).max(1));
    let (width, height) = (w.next_multiple_of(STEP), h.next_multiple_of(STEP));
    let mut data = vec![1f32; 3 * width * height];
    let span = |i: usize, n: usize| {
        let a = ((i as f64 / scale) as usize).min(n - 1);
        (a, (((i + 1) as f64 / scale).ceil() as usize).clamp(a + 1, n))
    };
    for y in 0..h {
        let (y0, y1) = if scale < 1.0 { span(y, img.height) } else { (y, y + 1) };
        for x in 0..w {
            let (x0, x1) = if scale < 1.0 { span(x, img.width) } else { (x, x + 1) };
            let mut sum = [0u32; 3];
            for yy in y0..y1 {
                for xx in x0..x1 {
                    for (c, s) in sum.iter_mut().enumerate() {
                        *s += px[(yy * img.width + xx) * 4 + c] as u32;
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as f32 * 255.0;
            for (c, s) in sum.iter().enumerate() {
                data[c * width * height + y * width + x] = *s as f32 / n;
            }
        }
    }
    Input { data, width, height, scale }
}

fn shares<const N: usize>(at: impl Fn(usize) -> f64) -> [f64; N] {
    let most = (0..N).map(&at).fold(f64::MIN, f64::max);
    let e: [f64; N] = std::array::from_fn(|i| exp(at(i) - most));
    let sum: f64 = e.iter().sum();
    e.map(|v| v / sum)
}

/// Each peak of the first plane, surest first, without those that stand in a surer one.
fn markers(out: &[f32], w: usize, h: usize, scale: f64) -> Vec<SeenMarker> {
    let at = |p: usize, i: usize| out[p * w * h + i] as f64;
    let mut found = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let score = 1.0 / (1.0 + exp(-at(0, i)));
            let around = (y.saturating_sub(1)..(y + 2).min(h)).flat_map(|b| (x.saturating_sub(1)..(x + 2).min(w)).map(move |a| b * w + a));
            if score < LEAST || around.into_iter().any(|j| out[j] > out[i]) {
                continue;
            }
            found.push(SeenMarker {
                x: (x as f64 + at(1, i)) * 2.0 / scale,
                y: (y as f64 + at(2, i)) * 2.0 / scale,
                width: exp(at(3, i)).min(200.0) / scale,
                score,
                shape: shares(|k| at(4 + k, i)),
                fill: shares(|k| at(4 + FAMILIES + k, i)),
            });
        }
    }
    found.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<SeenMarker> = Vec::new();
    for m in found {
        if kept.iter().all(|k| (m.x - k.x).hypot(m.y - k.y) > 0.3 * m.width.min(k.width).max(4.0 / scale)) {
            kept.push(m);
            if kept.len() == MOST {
                break;
            }
        }
    }
    kept
}

pub fn see(model: &mut Model, img: &Picture, stop: &Stop) -> Result<Vec<SeenMarker>, String> {
    let input = to_input(img);
    let (w, h) = (input.width / 2, input.height / 2);
    let out = model.run([1, 3, input.height, input.width], input.data, stop)?;
    let planes = out.first().filter(|o| o.data.len() == PLANES * w * h).ok_or("the marker reader answered in a shape it should not")?;
    Ok(markers(&planes.data, w, h, input.scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_picture_is_looked_at_smaller_and_its_edge_is_paper() {
        let rgba = vec![0u8, 0, 0, 255].repeat(3200 * 100);
        let i = to_input(&Picture::new(&rgba, 3200, 100).unwrap());
        assert_eq!((i.width, i.height, i.scale), (1600, 64, 0.5));
        assert_eq!((i.data[0], i.data[49 * 1600], i.data[50 * 1600]), (0.0, 0.0, 1.0));
    }

    #[test]
    fn a_marker_is_told_once_in_the_pictures_own_pixels() {
        let (w, h) = (20, 10);
        let mut o = vec![0f32; PLANES * w * h];
        o[..w * h].fill(-9.0);
        (o[3 * w + 5], o[3 * w + 6], o[8 * w + 15]) = (3.0, 2.0, 1.0);
        for i in 0..w * h {
            (o[w * h + i], o[2 * w * h + i], o[3 * w * h + i]) = (0.5, 0.25, 8f32.ln());
            o[(4 + 2) * w * h + i] = 9.0;
        }
        let m = markers(&o, w, h, 0.5);
        assert_eq!(m.iter().map(|m| (m.x, m.y)).collect::<Vec<_>>(), [(22.0, 13.0), (62.0, 33.0)]);
        assert!((m[0].width - 16.0).abs() < 1e-3 && m[0].shape[2] > 0.99);
    }

    #[test]
    fn a_dense_scatter_keeps_all_its_markers() {
        let (w, h) = (160, 160);
        let mut o = vec![0f32; PLANES * w * h];
        o[..w * h].fill(-9.0);
        for i in 0..1600 {
            o[(4 * (i / 40) + 2) * w + 4 * (i % 40) + 2] = 2.0;
        }
        (3 * w * h..4 * w * h).for_each(|i| o[i] = 6f32.ln());
        assert_eq!(markers(&o, w, h, 1.0).len(), 1600);
    }
}
