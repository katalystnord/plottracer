//! Reads a mosaic (Marimekko) chart: the strips it is cut into, and the tiles in each strip.
//!
//! The strips come first. Where two of them meet, a long unbroken stretch of the picture changes color at once, a line
//! drawn between them or not; the strokes of a printed name are short. A strip then has one color at each height, the
//! middle one across it, so a name printed in a tile does not count, and a tile is a stretch of one color.

use super::sample_pixel::PixelSource;

/// A tile: its box on pixel edges, and its color.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MosaicTile {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub color: [f64; 3],
}

/// Two colors this near are one: a tile's own noise.
const SAME: f64 = 14.0;
/// Two colors this far apart are two.
pub const OTHER: f64 = 24.0;
/// Where strips meet, at least this share of their length changes color without a break.
const MEETING: f64 = 0.06;
/// A line drawn between two tiles is no wider than this share of the chart; half of it belongs to each.
const LINE: f64 = 0.012;
/// A strip narrower than this share of the chart is what is left between its frame and the marked area.
const SLIVER: f64 = 0.008;
/// Thinner than this many pixels nothing is a tile.
const THINNEST: usize = 3;

fn far(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The part of the picture that is read, as if the strips stood upright.
struct View<'a> {
    src: &'a PixelSource<'a>,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    turned: bool,
}

impl View<'_> {
    fn at(&self, x: usize, y: usize) -> [f64; 3] {
        let (px, py) = if self.turned { (self.x + y, self.y + x) } else { (self.x + x, self.y + y) };
        let i = (py * self.src.width + px) * 4;
        [f64::from(self.src.data[i]), f64::from(self.src.data[i + 1]), f64::from(self.src.data[i + 2])]
    }

    /// How much of the picture's height changes color across `x`: its longest stretch, all of it, and all where the tiles
    /// at either side nearly line up. There a short stretch has one tile above it and the next below; a letter has its
    /// own tile on all sides.
    fn change_at(&self, x: usize) -> (usize, usize, usize) {
        let (a, b) = (x.saturating_sub(2), (x + 1).min(self.w - 1));
        let (mut best, mut run, mut all, mut steps) = (0, 0, 0, 0);
        for y in 0..self.h {
            let (l, r) = (self.at(a, y), self.at(b, y));
            let changes = far(l, r) > OTHER;
            if !changes && run >= THINNEST && y > run + 2 && y + 1 < self.h {
                let (above, below) = (y - run - 2, y + 1);
                let one = |y: usize| far(self.at(a, y), self.at(b, y)) <= OTHER;
                if one(above) && one(below) && far(self.at(a, above), self.at(a, below)) > OTHER {
                    steps += run;
                }
            }
            run = if changes { run + 1 } else { 0 };
            best = best.max(run);
            all += usize::from(run > 0);
        }
        (best, all, steps)
    }

    /// Where the strips begin and end, and how many meet along the whole height.
    fn strips(&self) -> (Vec<(usize, usize)>, usize) {
        let need = ((MEETING * self.h as f64) as usize).max(8);
        let changes: Vec<(usize, usize, usize)> = (0..=self.w).map(|x| if x == 0 || x == self.w { (0, 0, 0) } else { self.change_at(x) }).collect();
        let mut cuts = vec![0];
        let mut whole = 0;
        let mut x = 1;
        while x < self.w {
            let meets = |c: &(usize, usize, usize)| c.0 >= need || c.2 >= need;
            if !meets(&changes[x]) {
                x += 1;
                continue;
            }
            let from = x;
            while x < self.w && meets(&changes[x]) {
                x += 1;
            }
            // the change is seen from a pixel or two off it on both sides: its middle is where it is
            cuts.push((from + x) / 2);
            let inside = from > self.w / 50 && x < self.w - self.w / 50;
            if inside && changes[from..x].iter().any(|&c| c.1 as f64 > 0.9 * self.h as f64) {
                whole += 1;
            }
        }
        cuts.push(self.w);
        // what is left beside the frame's own line is no strip
        let thinnest = THINNEST.max((SLIVER * self.w as f64) as usize);
        (cuts.windows(2).map(|c| (c[0], c[1])).filter(|c| c.1 - c.0 >= thinnest).collect(), whole)
    }

    /// The color across a strip at a height: the middle value of each channel, a margin left out.
    fn across(&self, strip: (usize, usize), y: usize) -> [f64; 3] {
        let edge = ((strip.1 - strip.0) / 8).max(1).min((strip.1 - strip.0 - 1) / 2);
        let mut all: Vec<[f64; 3]> = (strip.0 + edge..strip.1 - edge).map(|x| self.at(x, y)).collect();
        let mut middle = |c: usize| {
            let m = all.len() / 2;
            all.select_nth_unstable_by(m, |a, b| a[c].total_cmp(&b[c])).1[c]
        };
        [middle(0), middle(1), middle(2)]
    }

    /// The stretches of one color down a strip.
    fn stretches(&self, strip: (usize, usize)) -> Vec<(usize, usize, [f64; 3])> {
        let rows: Vec<[f64; 3]> = (0..self.h).map(|y| self.across(strip, y)).collect();
        let mut out: Vec<(usize, usize, [f64; 3])> = Vec::new();
        for (y, &c) in rows.iter().enumerate() {
            match out.last_mut() {
                Some(l) if far(l.2, c) <= SAME => l.1 = y + 1,
                _ => out.push((y, y + 1, c)),
            }
        }
        // a stretch begun on a blurred row takes that row's color: its middle row has its own
        for s in &mut out {
            s.2 = rows[(s.0 + s.1) / 2];
        }
        out.retain(|s| s.1 - s.0 >= THINNEST);
        // a name wider than half its tile cuts it: the same color goes on after letters, which leave some of it bare
        let name = (self.h as f64 * MEETING) as usize;
        let mut i = 1;
        while i + 1 < out.len() {
            let (before, letters, after) = (out[i - 1], out[i], out[i + 1]);
            if far(before.2, after.2) <= SAME && after.0 - before.1 <= name && self.bare(strip, (letters.0 + letters.1) / 2, before.2) {
                out[i - 1].1 = after.1;
                out.drain(i..i + 2);
            } else {
                i += 1;
            }
        }
        out
    }

    /// Whether a good part of the strip has this color at a height.
    fn bare(&self, strip: (usize, usize), y: usize, color: [f64; 3]) -> bool {
        let has = (strip.0..strip.1).filter(|&x| far(self.at(x, y), color) <= OTHER).count();
        has * 6 > strip.1 - strip.0
    }
}

/// Two neighbors with a drawn line between them meet in its middle.
fn close_up(edges: &mut [(f64, f64)], line: f64) {
    for i in 1..edges.len() {
        let gap = edges[i].0 - edges[i - 1].1;
        if gap > 0.0 && gap <= line {
            let middle = edges[i - 1].1 + gap / 2.0;
            edges[i - 1].1 = middle;
            edges[i].0 = middle;
        }
    }
}

/// Every tile inside the data area, in the order they stand. `paper` is what the figure is drawn on: no tile has it.
pub fn read_mosaic(src: &PixelSource, area: (f64, f64, f64, f64), paper: [f64; 3]) -> Vec<MosaicTile> {
    let side = |from: f64, to: f64, most: usize| {
        let a = from.max(0.0).round() as usize;
        let b = (to.max(0.0).round() as usize).min(most);
        (a, b.saturating_sub(a))
    };
    let ((x, w), (y, h)) = (side(area.0, area.0 + area.2, src.width), side(area.1, area.1 + area.3, src.height));
    if w < 4 * THINNEST || h < 4 * THINNEST {
        return Vec::new();
    }
    let upright = View { src, x, y, w, h, turned: false };
    let lying = View { src, x, y, w: h, h: w, turned: true };
    let (columns, rows) = (upright.strips(), lying.strips());
    // the strips go through from side to side; what they are cut into does not
    let (view, strips) = if rows.1 > columns.1 { (lying, rows.0) } else { (upright, columns.0) };
    let mut read: Vec<(usize, usize, Vec<(usize, usize, [f64; 3])>)> = Vec::new();
    for s in strips {
        let mut tiles = view.stretches(s);
        tiles.retain(|t| far(t.2, paper) > SAME);
        if !tiles.is_empty() {
            read.push((s.0, s.1, tiles));
        }
    }
    let mut across: Vec<(f64, f64)> = read.iter().map(|r| (r.0 as f64, r.1 as f64)).collect();
    close_up(&mut across, (LINE * view.w as f64).max(3.0));
    let mut out = Vec::new();
    for ((a, b), (_, _, tiles)) in across.into_iter().zip(&read) {
        let mut down: Vec<(f64, f64)> = tiles.iter().map(|t| (t.0 as f64, t.1 as f64)).collect();
        close_up(&mut down, (LINE * view.h as f64).max(3.0));
        for ((c, d), t) in down.into_iter().zip(tiles) {
            let (fx, fy) = (x as f64, y as f64);
            let (x0, x1, y0, y1) = if view.turned { (fx + c, fx + d, fy + a, fy + b) } else { (fx + a, fx + b, fy + c, fy + d) };
            out.push(MosaicTile { x0, y0, x1, y1, color: t.2 });
        }
    }
    out
}

/// The tiles' colors, each once, the one that covers most first.
pub fn mosaic_colors(tiles: &[MosaicTile]) -> Vec<[f64; 3]> {
    let mut found: Vec<([f64; 3], f64)> = Vec::new();
    for t in tiles {
        let covers = (t.x1 - t.x0) * (t.y1 - t.y0);
        match found.iter_mut().find(|f| far(f.0, t.color) <= OTHER) {
            Some(f) => f.1 += covers,
            None => found.push((t.color, covers)),
        }
    }
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    found.into_iter().map(|f| f.0).collect()
}
