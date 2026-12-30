//! The gridlines of a plot: thin, level or upright, across most of it, of one color and evenly spaced. Taken out of a
//! picture before its series are looked for, as in the color of a dark series they read as more lines of it.
//! Cases: docs/v3.8-autotrace-cases.md.

/// Whole pixels: from, and past the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlotGrid {
    /// Rows and columns, the middle of each gridline.
    pub level: Vec<usize>,
    pub upright: Vec<usize>,
}

/// This far from the paper is ink, by the channel that differs most.
const INK: f64 = 14.0;
/// Two gridlines' colors are no further apart.
const ONE_COLOR: f64 = 40.0;
/// And the same color is this near.
const SAME: f64 = 10.0;
/// A gridline is at most this thick.
const THICK: usize = 3;
/// Its dashes are at most this far apart.
const DASH: usize = 12;
/// It crosses this much of the plot, where nothing else is drawn over it.
const ACROSS: f64 = 0.7;
/// The space between two is even to this many pixels.
const EVEN: f64 = 2.0;

fn far(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f64::max)
}

/// Whether a color is a line's own or one between it and the paper, as its edges are.
fn mixed(c: [f64; 3], line: [f64; 3], paper: [f64; 3]) -> bool {
    let (d, e): ([f64; 3], [f64; 3]) = (std::array::from_fn(|k| line[k] - paper[k]), std::array::from_fn(|k| c[k] - paper[k]));
    let t = ((0..3).map(|k| d[k] * e[k]).sum::<f64>() / d.iter().map(|q| q * q).sum::<f64>().max(1e-9)).clamp(0.0, 1.4);
    far(e, std::array::from_fn(|k| t * d[k])) <= 22.0
}

struct Plot<'a> {
    rgba: &'a [u8],
    width: usize,
    paper: [f64; 3],
    /// Along the lines looked for, and across them.
    along: (usize, usize),
    across: (usize, usize),
    level: bool,
    /// Every line across the plot is a rule, whatever its color and place.
    every: bool,
}

impl Plot<'_> {
    fn index(&self, a: usize, c: usize) -> usize {
        (if self.level { c * self.width + a } else { a * self.width + c }) * 4
    }
    fn at(&self, a: usize, c: usize) -> [f64; 3] {
        let i = self.index(a, c);
        std::array::from_fn(|k| f64::from(self.rgba[i + k]))
    }
    fn ink(&self, a: usize, c: usize) -> bool {
        far(self.at(a, c), self.paper) > INK
    }

    /// What a line along `c` is drawn on there: paper, or the band whose color is on both sides of it.
    fn beside(&self, a: usize, c: usize) -> Option<[f64; 3]> {
        let (p, q) = (c - THICK, c + THICK);
        if !self.ink(a, p) && !self.ink(a, q) {
            return Some(self.paper);
        }
        // a band goes on there; the two edges of a marker do not
        let on = self.at(a, p);
        let out = [c.saturating_sub(2 * THICK).max(self.across.0), (c + 2 * THICK).min(self.across.1 - 1)];
        let same = |c: usize| far(self.at(a, c), on) <= INK;
        (same(q) && (same(out[0]) || same(out[1]))).then_some(on)
    }

    /// The color of the thin line along `c`, where there is one across the plot.
    fn line_at(&self, c: usize) -> Option<[f64; 3]> {
        let (from, to) = self.along;
        if c < self.across.0 + THICK + 1 || c + THICK + 1 >= self.across.1 {
            return None;
        }
        let (mut covered, mut open, mut last) = (0usize, 0usize, None::<usize>);
        // its color on paper, and on a band as it would be on paper
        let (mut colors, mut on_bands): (Vec<[f64; 3]>, Vec<[f64; 3]>) = Default::default();
        let mut seen = 0usize;
        for a in from..to {
            // what it is drawn on is close on both sides, paper or a band; where something else is drawn over it, nothing
            // can be said
            let Some(on) = self.beside(a, c).filter(|on| far(*on, self.paper) <= INK || far(self.at(a, c), *on) > INK) else {
                last = last.map(|_| a);
                continue;
            };
            open += 1;
            if far(self.at(a, c), on) > INK {
                covered += last.map_or(1, |l| if a - l <= DASH { a - l } else { 1 }).min(open);
                last = Some(a);
                seen += 1;
                let v = self.at(a, c);
                if on == self.paper {
                    colors.push(v);
                } else {
                    on_bands.push(std::array::from_fn(|k| (self.paper[k] + v[k] - on[k]).clamp(0.0, 255.0)));
                }
            }
        }
        let long = to - from;
        if open * 2 < long || (covered.min(open) as f64) < ACROSS * open as f64 || seen * 5 < open {
            return None;
        }
        if colors.len() * 5 < seen {
            colors = on_bands;
        }
        // dots and thin lines fade into the paper, so each short stretch gives its strongest color. The line's is the
        // middle one of those: an error bar on a gridline is stronger still, and stands on less than half of it
        let strength = |p: &[f64; 3]| far(*p, self.paper);
        let mut strongest: Vec<[f64; 3]> = colors.chunks(DASH).filter_map(|c| c.iter().copied().max_by(|p, q| strength(p).total_cmp(&strength(q)))).collect();
        strongest.sort_by(|p, q| strength(p).total_cmp(&strength(q)));
        let color = strongest[strongest.len() / 2];
        (colors.iter().filter(|p| mixed(**p, color, self.paper)).count() * 10 >= colors.len() * 5).then_some(color)
    }

    fn lines(&self) -> Vec<usize> {
        // the rows of one line, by their strongest
        let mut found: Vec<(usize, [f64; 3])> = Vec::new();
        for c in self.across.0..self.across.1 {
            let Some(color) = self.line_at(c) else { continue };
            match found.last_mut() {
                Some(l) if c - l.0 < THICK => {
                    if far(color, self.paper) > far(l.1, self.paper) {
                        *l = (c, color);
                    }
                }
                _ => found.push((c, color)),
            }
        }
        if self.every {
            return found.iter().map(|f| f.0).collect();
        }
        // the color most of them have: a level series is of another, or stands at no even space
        let of = |c: [f64; 3]| found.iter().filter(|f| far(f.1, c) <= ONE_COLOR).map(|f| f.0).collect::<Vec<_>>();
        let Some(grid) = found.iter().map(|f| of(f.1)).max_by_key(Vec::len) else { return Vec::new() };
        let even = even_ones(&grid, self.across);
        if even.len() >= 2 { even } else if grid.len() >= 5 { grid } else { Vec::new() }
    }
}

/// Those that stand at whole steps from each other; two of them at whole steps from the plot's ends as well.
fn even_ones(at: &[usize], ends: (usize, usize)) -> Vec<usize> {
    let mut best: Vec<usize> = Vec::new();
    for (i, &a) in at.iter().enumerate() {
        for &b in &at[i + 1..] {
            let step = (b - a) as f64;
            if step < 8.0 {
                continue;
            }
            let whole = |v: usize| {
                let n = (v as f64 - a as f64) / step;
                (n - n.round()).abs() * step <= EVEN
            };
            let of: Vec<usize> = at.iter().copied().filter(|v| whole(*v)).collect();
            let framed = whole(ends.0) || whole(ends.1) || whole(ends.1.saturating_sub(1));
            // a grid goes through the whole plot: two lines at two of ten such places are limits drawn on it
            let inside = |v: f64| v >= ends.0 as f64 + step / 4.0 && v < ends.1 as f64 - step / 4.0;
            let places = (-99..=99).filter(|n| inside(a as f64 + f64::from(*n) * step)).count();
            let filled = if of.len() == 2 { places <= 3 } else { of.len() * 2 >= places };
            if of.len() > best.len() && filled && (of.len() >= 3 || framed) {
                best = of;
            }
        }
    }
    best
}

/// The gridlines inside `area`. On a scatter plot no series is a level or an upright line, so `every` one across the plot
/// is a rule: the zero lines, a limit.
pub fn find_plot_grid(rgba: &[u8], width: usize, height: usize, paper: [f64; 3], area: Area, every: bool) -> PlotGrid {
    let area = Area { x1: area.x1.min(width), y1: area.y1.min(height), ..area };
    if area.x1 < area.x0 + 40 || area.y1 < area.y0 + 40 {
        return PlotGrid::default();
    }
    let (x, y) = ((area.x0, area.x1), (area.y0, area.y1));
    PlotGrid {
        level: Plot { rgba, width, paper, along: x, across: y, level: true, every }.lines(),
        upright: Plot { rgba, width, paper, along: y, across: x, level: false, every }.lines(),
    }
}

/// The picture with the gridlines taken out, and what crosses them left.
pub fn without_plot_grid(rgba: &[u8], width: usize, height: usize, paper: [f64; 3], area: Area, grid: &PlotGrid) -> Vec<u8> {
    let mut out = rgba.to_vec();
    let area = Area { x1: area.x1.min(width), y1: area.y1.min(height), ..area };
    let (x, y) = ((area.x0, area.x1), (area.y0, area.y1));
    for (level, lines, along, across) in [(true, &grid.level, x, y), (false, &grid.upright, y, x)] {
        // what the first way left where two gridlines cross goes the second
        let before = out.clone();
        let (p, whole) = (Plot { rgba: &before, width, paper, along, across, level, every: false }, Plot { rgba, width, paper, along, across, level, every: false });
        for &c in lines {
            let Some(color) = whole.line_at(c) else { continue };
            for a in along.0..along.1 {
                let on = if p.ink(a, c - THICK) && p.ink(a, c + THICK) { p.beside(a, c) } else { Some(paper) };
                // along the edge of a band the sides differ, and what has the grid's color between them is the grid
                let (one, other) = (p.at(a, c - THICK), p.at(a, c + THICK));
                let at_edge = far(p.at(a, c), color) <= SAME && far(one, color) > ONE_COLOR && far(other, color) > ONE_COLOR;
                let Some(on) = on.or(at_edge.then_some(one)) else { continue };
                // drawn under a band, or over it
                let line = if on == paper { color } else { std::array::from_fn(|k| (color[k] - paper[k] + on[k]).clamp(0.0, 255.0)) };
                for q in c + 1 - THICK..c + THICK {
                    // on a band, where colors are closer, something stronger than the gridline is drawn over it
                    if (mixed(p.at(a, q), line, on) || mixed(p.at(a, q), color, on)) && (on == paper || far(p.at(a, q), on) <= far(line, on) + INK) {
                        let i = p.index(a, q);
                        (0..3).for_each(|k| out[i + k] = on[k] as u8);
                    }
                }
            }
        }
    }
    out
}
