//! The bubbles of a bubble chart. A bubble is its middle and how wide it is drawn; the size it stands for is read off the
//! figure's own size key. Cases: docs/v3.3-bubble-cases.md.

use plottracer_core::algorithms::color_bands::{band_at, band_holding, band_of_color, middle_of};
use plottracer_core::algorithms::color_bar::{color_at_position, color_distance, lookup_color, ColorBarSample};
use plottracer_core::algorithms::find_lines::ink::Rgb;
use plottracer_core::algorithms::color_scale::{position_at_value, value_at_position, ColorScale};
use plottracer_core::model::dataset::PixelMetadata;
use plottracer_core::model::plot_data_format::KeyBubble;
use serde_json::{json, Value};

const DIAMETER: &str = "diameter";
const COLOR: &str = "color";

/// The width a bubble was measured at, in pixels; None for a place clicked where no bubble was seen.
pub fn diameter_of(m: &PixelMetadata) -> Option<f64> {
    match m {
        PixelMetadata::Map(m) => m.get(DIAMETER).and_then(Value::as_f64).filter(|d| *d > 0.0),
        _ => None,
    }
}

/// The same point with another width.
pub fn with_diameter(m: &PixelMetadata, d: Option<f64>) -> PixelMetadata {
    let mut out = match m {
        PixelMetadata::Map(m) => m.clone(),
        _ => serde_json::Map::new(),
    };
    match d {
        Some(d) => out.insert(DIAMETER.into(), json!(d)),
        None => out.shift_remove(DIAMETER),
    };
    if out.is_empty() { PixelMetadata::default() } else { PixelMetadata::Map(out) }
}

/// The color a bubble was seen in; None for a place clicked where none was seen, and in a project from before 3.3.
pub fn color_of(m: &PixelMetadata) -> Option<[f64; 3]> {
    let PixelMetadata::Map(m) = m else { return None };
    let c = m.get(COLOR)?.as_array()?;
    let part = |i: usize| c.get(i)?.as_f64().filter(|v| (0.0..=255.0).contains(v));
    Some([part(0)?, part(1)?, part(2)?])
}

/// The same point in this color.
pub fn with_color(m: &PixelMetadata, c: [f64; 3]) -> PixelMetadata {
    let mut out = match m {
        PixelMetadata::Map(m) => m.clone(),
        _ => serde_json::Map::new(),
    };
    out.insert(COLOR.into(), json!(c));
    PixelMetadata::Map(out)
}

/// What a color key says of a color.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OnKey {
    /// A value, and how much it changes over half a pixel of the key: what its digits are worth.
    Value(f64, f64),
    /// The two ends of the band that has this color.
    Band(f64, f64),
}

/// The part of a key at each of its ends where a picture blurs its colors into what is round it.
const AT_END: f64 = 0.03;

/// The end of the key a color is just past: no further from its last color than the key itself changes near there.
fn at_the_end(samples: &[ColorBarSample], color: [f64; 3]) -> Option<f64> {
    let near = |end: f64| {
        let last = samples.iter().min_by(|a, b| (a.t - end).abs().total_cmp(&(b.t - end).abs()))?;
        let part = samples.iter().filter(|s| (s.t - end).abs() <= 2.0 * AT_END);
        let nearest = part.clone().map(|s| color_distance(s.rgb, color)).fold(f64::INFINITY, f64::min);
        let changes = part.map(|s| color_distance(s.rgb, last.rgb)).fold(0.0, f64::max);
        (nearest <= changes).then_some((nearest, end))
    };
    let best = [near(0.0), near(1.0)].into_iter().flatten().min_by(|a, b| a.0.total_cmp(&b.0))?;
    // the nearest color of the whole key is there
    samples.iter().all(|s| (s.t - best.1).abs() <= 2.0 * AT_END || color_distance(s.rgb, color) >= best.0).then_some(best.1)
}

/// None for a color that is not on the key, or is there more than once.
pub fn value_on_key(key: &ColorScale, color: [f64; 3]) -> Option<OnKey> {
    if let Some(edges) = &key.edges {
        let (low, high) = band_at(edges, middle_of(edges, band_of_color(edges, color)?))?.1;
        return Some(OnKey::Band(low, high));
    }
    let (t, past) = lookup_color(&key.strip.samples, color, 0.0).map(|t| (t, 0.0)).or_else(|| at_the_end(&key.strip.samples, color).map(|t| (t, AT_END)))?;
    let v = value_at_position(key, t)?;
    let half = past + 0.5 / (key.strip.to.x - key.strip.from.x).hypot(key.strip.to.y - key.strip.from.y);
    let off = value_at_position(key, if t > 0.5 { t - half } else { t + half }).map_or(0.0, |w| (w - v).abs());
    Some(OnKey::Value(v, off))
}

/// The color a value is drawn in; None for one the key does not reach.
pub fn color_on_key(key: &ColorScale, value: f64) -> Option<[f64; 3]> {
    if let Some(edges) = &key.edges {
        let (band, _) = band_at(edges, band_holding(edges, value)?)?;
        return Some(edges[band].rgb);
    }
    let t = position_at_value(key, value)?;
    let s = &key.strip.samples;
    // half a pixel past the ends is still the end: the labels there are printed at the very edge
    let slack = 1.0 / s.len().max(1) as f64;
    let (first, last) = (s.first()?.t, s.last()?.t);
    (t >= first - slack && t <= last + slack).then(|| color_at_position(s, t.clamp(first, last))).flatten()
}

/// What turns a width into a size: value = a + b d + c d².
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SizeScale {
    a: f64,
    b: f64,
    c: f64,
}

impl SizeScale {
    pub fn size(&self, d: f64) -> f64 {
        self.a + (self.b + self.c * d) * d
    }

    /// How wide a size is drawn; None where the key has no such size.
    pub fn diameter(&self, v: f64) -> Option<f64> {
        let (a, b, c) = (self.a - v, self.b, self.c);
        let roots = if c.abs() < 1e-15 {
            vec![-a / b]
        } else {
            let root = (b * b - 4.0 * a * c).sqrt();
            vec![(-b + root) / (2.0 * c), (-b - root) / (2.0 * c)]
        };
        // of two, the one where a wider circle is the larger
        roots.into_iter().filter(|d| d.is_finite() && *d > 0.0).max_by(|p, q| (self.b + 2.0 * c * p).total_cmp(&(self.b + 2.0 * c * q)))
    }

    /// The size with the digits half a pixel of width is worth.
    pub fn shown(&self, d: f64) -> f64 {
        plottracer_core::model::export_precision::round_to_resolution(self.size(d), self.half_pixel(d))
    }

    /// How much the size changes over half a pixel of width: what its digits are worth.
    pub fn half_pixel(&self, d: f64) -> f64 {
        ((self.b + 2.0 * self.c * d) * 0.5).abs()
    }
}

/// The scale the key's bubbles give. One says how much an area is worth. Two say where the areas begin as well, for a
/// figure whose smallest bubble is not nothing. Three or more say how the widths run, by area or not.
pub fn size_scale(key: &[KeyBubble]) -> Option<SizeScale> {
    let mut at: Vec<(f64, f64)> = key.iter().filter_map(|k| Some((k.diameter, k.value?))).filter(|k| k.0 > 0.0 && k.1.is_finite()).collect();
    at.sort_by(|p, q| p.0.total_cmp(&q.0));
    // two of one width are one
    at.dedup_by(|p, q| (p.0 - q.0).abs() < 0.5);
    match at[..] {
        [] => None,
        [(d, v)] => Some(SizeScale { a: 0.0, b: 0.0, c: v / (d * d) }),
        [(d, v), (e, w)] => {
            let c = (w - v) / (e * e - d * d);
            Some(SizeScale { a: v - c * d * d, b: 0.0, c })
        }
        _ => {
            // least squares, about the middle width in units of the widest, so that nothing is lost to large numbers
            let unit = at[at.len() - 1].0;
            let mut m = [[0.0; 4]; 3];
            for &(d, v) in &at {
                let t = d / unit;
                let p = [1.0, t, t * t];
                for i in 0..3 {
                    for j in 0..3 {
                        m[i][j] += p[i] * p[j];
                    }
                    m[i][3] += p[i] * v;
                }
            }
            for i in 0..3 {
                let best = (i..3).max_by(|&p, &q| m[p][i].abs().total_cmp(&m[q][i].abs()))?;
                m.swap(i, best);
                if m[i][i].abs() < 1e-12 {
                    return None;
                }
                for r in 0..3 {
                    if r != i {
                        let f = m[r][i] / m[i][i];
                        for k in i..4 {
                            m[r][k] -= f * m[i][k];
                        }
                    }
                }
            }
            Some(SizeScale { a: m[0][3] / m[0][0], b: m[1][3] / m[1][1] / unit, c: m[2][3] / m[2][2] / (unit * unit) })
        }
    }
}

/// Which entries of a legend are its size key: circles of one color, told apart by the number at each.
pub fn told_by_size(entries: &[crate::legend_read::LegendEntry]) -> Vec<bool> {
    let numbered = |e: &crate::legend_read::LegendEntry| e.name.split_whitespace().next().is_some_and(|t| number(t).is_some());
    let one = |a: &Option<Rgb>, b: &Option<Rgb>| matches!((a, b), (Some(a), Some(b)) if color_distance(*a, *b) <= crate::auto_extract::SAME_INK);
    let with = |i: usize, e: &crate::legend_read::LegendEntry| numbered(e) && entries.iter().enumerate().any(|(k, o)| k != i && numbered(o) && one(&e.colour, &o.colour));
    entries.iter().enumerate().map(|(i, e)| with(i, e)).collect()
}

/// A printed number: `1,200`, `5%`, `20k`.
fn number(t: &str) -> Option<f64> {
    let t = t.trim().trim_end_matches('%').replace('\u{2212}', "-");
    let (t, times) = match t.chars().last() {
        Some('k' | 'K') => (t[..t.len() - 1].to_string(), 1e3),
        Some('M') => (t[..t.len() - 1].to_string(), 1e6),
        _ => (t, 1.0),
    };
    // a comma before three digits parts thousands
    let parts: Vec<&str> = t.split(',').collect();
    let t = if parts.len() > 1 && parts[1..].iter().all(|p| p.len() == 3) { parts.concat() } else { t.replace(',', ".") };
    t.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v * times)
}

/// The circles of a key: they stand in a column or a row, or one inside the other, lined up by their middles or by a side.
/// What does not line up with the largest is something else, such as a round digit.
fn in_line(circles: &[(f64, f64, f64)]) -> Vec<(f64, f64, f64)> {
    let Some(largest) = circles.iter().max_by(|a, b| a.2.total_cmp(&b.2)) else { return Vec::new() };
    let lines: [fn(&(f64, f64, f64)) -> f64; 6] = [|c| c.0, |c| c.1, |c| c.0 - c.2, |c| c.0 + c.2, |c| c.1 + c.2, |c| c.1 - c.2];
    let on = |at: fn(&(f64, f64, f64)) -> f64| circles.iter().filter(|c| (at(c) - at(largest)).abs() < 2.0).copied().collect::<Vec<_>>();
    // of two as long, the first: the middles
    lines.into_iter().map(on).rev().max_by_key(Vec::len).unwrap_or_default()
}

/// Which number belongs to each circle, by their places in `circles` and `numbers` (x, y, height).
fn numbers_at(circles: &[(f64, f64, f64)], numbers: &[(f64, f64, f64)]) -> Vec<Option<usize>> {
    let mut out = vec![None; circles.len()];
    let Some(largest) = circles.iter().max_by(|a, b| a.2.total_cmp(&b.2)) else { return out };
    // one in the other, resting on one side: each number is level with the far side of its circle, or led there by a line
    let nested = circles.len() > 1 && circles.iter().all(|c| (c.0 - largest.0).hypot(c.1 - largest.1) < largest.2);
    if nested {
        let up = circles.iter().all(|c| (c.1 + c.2 - largest.1 - largest.2).abs() < 2.0);
        let far = |c: &(f64, f64, f64)| if up { c.1 - c.2 } else { c.1 + c.2 };
        if circles.len() == numbers.len() {
            let sorted = |mut of: Vec<usize>, y: &dyn Fn(usize) -> f64| {
                of.sort_by(|&a, &b| y(a).total_cmp(&y(b)));
                of
            };
            let c = sorted((0..circles.len()).collect(), &|i| far(&circles[i]));
            let n = sorted((0..numbers.len()).collect(), &|i| numbers[i].1);
            c.into_iter().zip(n).for_each(|(c, n)| out[c] = Some(n));
            return out;
        }
        for (k, n) in numbers.iter().enumerate() {
            let near = (0..circles.len()).min_by(|&p, &q| (far(&circles[p]) - n.1).abs().total_cmp(&(far(&circles[q]) - n.1).abs()));
            if let Some(i) = near.filter(|&i| (far(&circles[i]) - n.1).abs() < 0.7 * n.2) {
                out[i] = Some(k);
            }
        }
        return out;
    }
    // one key in a column has its numbers beside it, one in a row under it: what is level or plumb with it is nearer
    let off = |c: usize, n: usize| {
        let (dx, dy) = ((numbers[n].0 - circles[c].0).abs(), (numbers[n].1 - circles[c].1).abs());
        dx.max(dy) + 3.0 * dx.min(dy)
    };
    // a number is that of the circle it stands at, never of the next one, whose own was not read
    for n in 0..numbers.len() {
        let Some(c) = (0..circles.len()).min_by(|&p, &q| off(p, n).total_cmp(&off(q, n))) else { continue };
        if out[c].is_none_or(|o| off(c, n) < off(c, o)) {
            out[c] = Some(n);
        }
    }
    out
}

/// The size key read off the picture: circles, and the number printed at each. A bubble whose number is not found has
/// none. `words`: each with its box, x0, y0, x1, y1.
pub fn read_size_key(circles: &[(f64, f64, f64)], words: &[(String, [f64; 4])]) -> Vec<KeyBubble> {
    let circles = in_line(circles);
    let numbers: Vec<(f64, f64, f64, f64)> = words.iter().filter_map(|(t, b)| Some((number(t)?, (b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0, b[3] - b[1]))).collect();
    let at = numbers_at(&circles, &numbers.iter().map(|n| (n.1, n.2, n.3)).collect::<Vec<_>>());
    let mut out: Vec<KeyBubble> = circles.iter().zip(at).map(|(&(x, y, r), n)| KeyBubble { x, y, diameter: 2.0 * r, value: n.map(|k| numbers[k].0) }).collect();
    out.sort_by(|a, b| a.diameter.total_cmp(&b.diameter));
    // larger bubbles stand for more: numbers that do not say so were misread, and are left to be typed
    let said: Vec<(f64, f64)> = out.iter().filter_map(|k| Some((k.diameter, k.value?))).collect();
    if !said.windows(2).all(|w| w[0].1 < w[1].1 || (w[0].0 - w[1].0).abs() < 1.0) {
        out.iter_mut().for_each(|k| k.value = None);
    }
    out
}
