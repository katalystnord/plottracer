//! The axes of a ternary diagram, from its pixels and the words on it: the triangle, what its corners stand for, and
//! whether it counts to 1 or to 100. Cases: docs/v3.8-autotrace-cases.md.

use crate::legend_read::OcrWord;
use crate::image_edit::CropRect;
use crate::ocr_region::OcrCrop;
use crate::spider_read::{middle, names_of};
use plottracer_core::algorithms::sample_pixel::PixelSource;
use plottracer_core::algorithms::triangle::find_triangle;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TernaryRead {
    /// Going round: the ends of the level side from left to right, then the tip.
    pub corners: [(f64, f64); 3],
    pub names: [Option<String>; 3],
    /// It counts to 100, or to 1; None where no numbers were read.
    pub hundred: Option<bool>,
    /// The numbers do not run from nothing to all of it: this is a part of a diagram.
    pub part: bool,
    /// Going round, the numbers along a side rise, or fall; None where that is not known.
    pub rises: Option<bool>,
    /// The sides are named, and nothing tells which corner each name is for.
    pub sides_named: bool,
}

/// A name stands this near its corner, in sides of the triangle.
const NAME_NEAR: f64 = 0.2;
/// The numbers of a side stand this near it, and its name.
const NUMBERS_NEAR: f64 = 0.16;
const TITLE_NEAR: f64 = 0.32;
/// A number stands this near the place it is for, as a share of the side.
const AT_ITS_PLACE: f64 = 0.12;

fn number_in(text: &str) -> Option<f64> {
    let t = text.trim().trim_end_matches('%').trim().replace(',', ".");
    let plain = !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    // a point lost in reading: "02" is 0.2
    let t = if plain && t.len() > 1 && t.starts_with('0') && !t.contains('.') { format!("0.{}", &t[1..]) } else { t };
    plain.then(|| t.parse().ok()).flatten().filter(|v| *v <= 100.0)
}

impl TernaryRead {
    fn side(&self) -> f64 {
        self.corners[1].0 - self.corners[0].0
    }

    /// Where a point stands on one side of the triangle: how far along it, going round, and how far outside, in sides.
    fn on_side(&self, i: usize, p: (f64, f64)) -> (f64, f64) {
        let (a, b, c) = (self.corners[i], self.corners[(i + 1) % 3], self.corners[(i + 2) % 3]);
        let long = (b.0 - a.0).hypot(b.1 - a.1);
        let u = ((b.0 - a.0) / long, (b.1 - a.1) / long);
        let out = |q: (f64, f64)| (q.0 - a.0) * u.1 - (q.1 - a.1) * u.0;
        let along = (p.0 - a.0) * u.0 + (p.1 - a.1) * u.1;
        (along / long, -out(p) * out(c).signum() / self.side())
    }

    /// Around each corner without a name: where to look for it again, as a small word is missed on a whole figure.
    pub fn around_unnamed(&self, width: usize, height: usize) -> Vec<CropRect> {
        let s = self.side();
        let down = if self.corners[2].1 < self.corners[0].1 { 1.0 } else { -1.0 };
        (0..3)
            .filter(|i| self.names[*i].is_none())
            .filter_map(|i| {
                let c = self.corners[i];
                let away = if i == 2 { -down } else { down };
                let (y0, y1) = (c.1 - 0.04 * s * away, c.1 + 0.24 * s * away);
                let (x0, x1) = ((c.0 - 0.34 * s).max(0.0), (c.0 + 0.34 * s).min(width as f64));
                let (y0, y1) = (y0.min(y1).max(0.0), y0.max(y1).min(height as f64));
                (y1 - y0 > 6.0 && x1 - x0 > 6.0).then_some(CropRect { x: x0.floor(), y: y0.floor(), width: (x1 - x0).floor(), height: (y1 - y0).floor() })
            })
            .collect()
    }

    /// The names that stand at the corners, each at one.
    pub fn name_corners(&mut self, words: &[OcrWord]) {
        let near = NAME_NEAR * self.side();
        let tip_up = self.corners[2].1 < self.corners[0].1;
        for (b, name) in names_of(words) {
            let m = middle(&b);
            let away = |c: (f64, f64)| (b.x0 - c.0).max(c.0 - b.x1).max(0.0).hypot((b.y0 - c.1).max(c.1 - b.y1).max(0.0));
            let i = (0..3).min_by(|x, y| away(self.corners[*x]).total_cmp(&away(self.corners[*y]))).unwrap_or(0);
            let c = self.corners[i];
            let high = b.y1 - b.y0;
            // past its corner, and not beside a side: that is where a side's own name begins
            let below = |y: f64| if tip_up { y } else { -y };
            let past = if i == 2 { below(m.1) < below(c.1) + 0.5 * high } else { below(m.1) > below(c.1) - 0.5 * high || (i == 0 && b.x1 < c.0) || (i == 1 && b.x0 > c.0) };
            if past && away(c) < near && !self.names[i].as_ref().is_some_and(|n| n.len() >= name.len()) {
                self.names[i] = Some(name);
            }
        }
    }

    /// The numbers along the sides: whether they count to 100, and which way they rise.
    fn count(&mut self, numbers: &[(usize, f64, f64)]) {
        if numbers.is_empty() {
            return;
        }
        // one misread number does not say what they count to: most of them do
        let fit = |full: f64| numbers.iter().filter(|(_, t, v)| (v / full - t).abs().min((v / full - 1.0 + t).abs()) <= AT_ITS_PLACE).count();
        let above = numbers.iter().filter(|n| n.2 > 1.5).count() * 2 > numbers.len();
        let hundred = if fit(100.0) == fit(1.0) { above } else { fit(100.0) > fit(1.0) };
        let full = if hundred { 100.0 } else { 1.0 };
        self.hundred = Some(hundred);
        self.part = numbers.len() >= 4 && fit(full) * 2 < numbers.len();
        // halfway along a side both are the same
        let says: Vec<bool> = numbers
            .iter()
            .filter(|(_, t, v)| (t - 0.5).abs() > 0.08 && (v / full - t).abs().min((v / full - 1.0 + t).abs()) <= AT_ITS_PLACE)
            .map(|(_, t, v)| (v / full - t).abs() < (v / full - 1.0 + t).abs())
            .collect();
        let up = says.iter().filter(|s| **s).count();
        let most = up.max(says.len() - up);
        self.rises = (most >= 2 && most * 4 >= says.len() * 3).then_some(up * 2 > says.len());
    }

    /// Numbers of the figure's words, by the side they stand along.
    fn numbers(&self, words: &[OcrWord]) -> Vec<(usize, f64, f64)> {
        words
            .iter()
            .filter_map(|w| {
                let v = number_in(&w.text)?;
                let i = (0..3).find(|i| {
                    let (t, out) = self.on_side(*i, middle(&w.bbox));
                    (0.07..=0.93).contains(&t) && (0.0..=NUMBERS_NEAR).contains(&out)
                })?;
                Some((i, self.on_side(i, middle(&w.bbox)).0, v))
            })
            .collect()
    }

    /// What stands along each side, turned level, as its name may be written along it. None where the corners are named.
    pub fn strips(&self, src: &PixelSource) -> Vec<Strip> {
        if self.names.iter().flatten().count() >= 2 {
            return Vec::new();
        }
        (0..3).map(|i| self.strip(src, i)).collect()
    }

    fn strip(&self, src: &PixelSource, i: usize) -> Strip {
        let (a, b) = (self.corners[i], self.corners[(i + 1) % 3]);
        let forward = b.0 > a.0;
        let (from, to) = if forward { (a, b) } else { (b, a) };
        let long = (to.0 - from.0).hypot(to.1 - from.1);
        let u = ((to.0 - from.0) / long, (to.1 - from.1) / long);
        // what is written along it has this side up
        let up = (u.1, -u.0);
        let c = self.corners[(i + 2) % 3];
        let inside = (c.0 - from.0) * up.0 + (c.1 - from.1) * up.1 > 0.0;
        let deep = TITLE_NEAR * self.side();
        let (width, height) = (long as usize, deep as usize);
        let mut data = vec![255u8; width * height * 4];
        for y in 0..height {
            // rows run from the top of the writing down
            let above = if inside { -2.0 - y as f64 } else { (height - y) as f64 + 1.0 };
            for x in 0..width {
                let (px, py) = (from.0 + x as f64 * u.0 + above * up.0, from.1 + x as f64 * u.1 + above * up.1);
                if px < 0.0 || py < 0.0 || px >= src.width as f64 - 1.0 || py >= src.height as f64 - 1.0 {
                    continue;
                }
                let (i, j) = (px as usize, py as usize);
                let (p, q) = (px - i as f64, py - j as f64);
                let at = |i: usize, j: usize, k: usize| f64::from(src.data[(j * src.width + i) * 4 + k]);
                for k in 0..3 {
                    data[(y * width + x) * 4 + k] = ((at(i, j, k) * (1.0 - p) + at(i + 1, j, k) * p) * (1.0 - q) + (at(i, j + 1, k) * (1.0 - p) + at(i + 1, j + 1, k) * p) * q).round() as u8;
                }
            }
        }
        Strip { side: i, forward, inside, crop: OcrCrop { data, width, height } }
    }

    /// Name the corners by what is written along the sides.
    pub fn name_by_sides(&mut self, words: &[OcrWord], read: &[(Strip, Vec<OcrWord>)]) {
        let mut numbers = self.numbers(words);
        let mut titles: [Option<String>; 3] = [None, None, None];
        for (strip, words) in read {
            let (w, h) = (strip.crop.width as f64, strip.crop.height as f64);
            let along = |x: f64| if strip.forward { x / w } else { 1.0 - x / w };
            for word in words {
                let m = middle(&word.bbox);
                let out = if strip.inside { m.1 } else { h - m.1 };
                if let Some(v) = number_in(&word.text).filter(|_| out < h * NUMBERS_NEAR / TITLE_NEAR && (0.07..=0.93).contains(&along(m.0))) {
                    numbers.push((strip.side, along(m.0), v));
                }
            }
            titles[strip.side] = names_of(words)
                .into_iter()
                .filter(|(b, name)| (0.2..=0.8).contains(&along(middle(b).0)) && name.chars().filter(|c| c.is_alphabetic()).count() >= 3 && b.x1 - b.x0 > 1.5 * (b.y1 - b.y0))
                .max_by_key(|(_, name)| name.chars().filter(|c| c.is_alphabetic()).count())
                .map(|(_, name)| name);
        }
        self.count(&numbers);
        let named = titles.iter().filter(|t| t.is_some()).count();
        if named < 2 || self.names.iter().filter(|n| n.is_some()).count() >= named {
            return;
        }
        let Some(rises) = self.rises else {
            self.sides_named = true;
            return;
        };
        self.names = [None, None, None];
        for (i, title) in titles.into_iter().enumerate() {
            self.names[if rises { (i + 1) % 3 } else { i }] = title;
        }
    }
}

/// One side's surroundings, turned level.
pub struct Strip {
    side: usize,
    /// Its left end is where the side begins, going round.
    forward: bool,
    /// The triangle is above it.
    inside: bool,
    pub crop: OcrCrop,
}

/// The triangle, the names at its corners and the numbers along its sides; None where no triangle is drawn.
pub fn read_ternary(src: &PixelSource, words: &[OcrWord]) -> Option<TernaryRead> {
    let t = find_triangle(src)?;
    let mut out = TernaryRead { corners: [t.left, t.right, t.tip], names: [None, None, None], hundred: None, part: false, rises: None, sides_named: false };
    out.name_corners(words);
    let numbers = out.numbers(words);
    out.count(&numbers);
    Some(out)
}
