//! Finds the boxes of a box plot: for each its two edges, its median and the ends of its whiskers.
//!
//! A box is two level lines of one length, one over the other, whose ends are joined by upright ones. Whether it is
//! filled, and with what, does not matter. What lies in it is read from the color most of its width has at each height,
//! so a star or a dot for the mean does not count, and neither does a whisker. The whiskers are followed outward from
//! the middle of each edge, over the gaps of a dashed line, to the cap or to where the line stops.
//!
//! A mark is recorded in the middle of the line drawn for it, and only where one is drawn.

use super::sample_pixel::PixelSource;

type Color = [f64; 3];

/// A box and its whiskers, in image pixels. Marks go along the value axis in the picture's own direction (down, or to
/// the right for a box lying down): whisker end, edge, median, edge, whisker end.
#[derive(Debug, Clone, PartialEq)]
pub struct FoundBox {
    /// The box's two sides across the value axis.
    pub across: (f64, f64),
    pub marks: [Option<f64>; 5],
    pub fill: Color,
    /// The line it is drawn with; the fill's color where it has none.
    pub line: Color,
}

/// Two colors this far apart are two.
const OTHER: f64 = 24.0;
/// A box is at least this wide, px.
const NARROWEST: usize = 7;
/// A line across a box may be broken this far, px, where a whisker meets it.
const JOINT: usize = 6;
/// A box's outline and its median are at most this thick, as a share of its width, and never held to less than 4 px.
const THICKEST: f64 = 0.12;
/// A box's edges are at least this far apart, px: a cap has two sides too.
const FLATTEST: usize = 4;
/// A box flatter than this, px, has its lines read one by one.
const FLAT: usize = 20;

fn far(a: Color, b: Color) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The middle value of each channel.
fn middle(mut all: Vec<Color>) -> Color {
    let m = all.len() / 2;
    [0, 1, 2].map(|c| all.select_nth_unstable_by(m, |a, b| a[c].total_cmp(&b[c])).1[c])
}

/// The part of the picture that is read, as if the boxes stood upright: `u` across them, `v` along their values.
struct View<'a> {
    src: &'a PixelSource<'a>,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    turned: bool,
}

/// A level line, or the edge of a fill: where it begins and ends, and the rows it is seen on.
#[derive(Clone, Copy, Debug)]
struct Level {
    a: usize,
    b: usize,
    from: usize,
    to: usize,
    /// The rows of a notch, where a box's sides bend in to its median and out again.
    notch: Option<(usize, usize)>,
    /// Found at the second look.
    second: bool,
}

impl Level {
    fn like(&self, a: usize, b: usize) -> bool {
        let off = 3.max((b - a) / 16);
        self.a.abs_diff(a) <= off && self.b.abs_diff(b) <= off
    }
}

impl View<'_> {
    fn at(&self, u: usize, v: usize) -> Color {
        let (px, py) = if self.turned { (self.x + v, self.y + u) } else { (self.x + u, self.y + v) };
        let i = (py * self.src.width + px) * 4;
        [f64::from(self.src.data[i]), f64::from(self.src.data[i + 1]), f64::from(self.src.data[i + 2])]
    }

    /// Every level line, long enough to be a box's edge.
    fn levels(&self) -> Vec<Level> {
        let mut out: Vec<Level> = Vec::new();
        let mut open: Vec<usize> = Vec::new();
        for v in 1..self.h {
            let below = (v + 1).min(self.h - 1);
            let mut runs: Vec<(usize, usize)> = Vec::new();
            for u in 0..self.w {
                let up = self.at(u, v - 1);
                if far(up, self.at(u, v)) > OTHER || far(up, self.at(u, below)) > OTHER {
                    match runs.last_mut() {
                        Some(r) if u - r.1 <= JOINT => r.1 = u,
                        _ => runs.push((u, u)),
                    }
                }
            }
            runs.retain(|r| r.1 - r.0 + 1 >= NARROWEST);
            let mut now = Vec::new();
            for (a, b) in runs {
                match open.iter().copied().find(|&i| out[i].to + 1 == v && out[i].a.abs_diff(a) <= 2 && out[i].b.abs_diff(b) <= 2) {
                    Some(i) => {
                        out[i].to = v;
                        now.push(i);
                    }
                    None => {
                        out.push(Level { a, b, from: v, to: v, notch: None, second: false });
                        now.push(out.len() - 1);
                    }
                }
            }
            open = now;
        }
        out
    }

    /// The column a side near `u` stands in, seen from a level line outward: the next box's side may stand as near.
    fn column(&self, u: usize, start: usize, down: bool) -> usize {
        let count = |x: usize| {
            (2..12).filter_map(|k| if down { Some(start + k).filter(|&v| v < self.h) } else { start.checked_sub(k) }).take_while(|&v| self.side(x, v)).count()
        };
        let at = |d: isize| (u as isize + d).max(0) as usize;
        [0, -1, 1, -2, 2, -3, 3, -4, 4].map(at).into_iter().rev().max_by_key(|&x| count(x)).unwrap_or(u)
    }

    /// Whether the color changes across `u` at this height.
    fn side(&self, u: usize, v: usize) -> bool {
        (u.saturating_sub(1)..=u + 1).any(|x| x >= 1 && x + 1 < self.w && far(self.at(x - 1, v), self.at(x + 1, v)) > OTHER)
    }

    /// Whether the side near `u` keeps to one column all along the frame: those of a box do, and letters' do not.
    fn straight(&self, u: usize, f: &Level, close: bool) -> bool {
        let changes = |x: usize, v: usize| x >= 1 && x + 1 < self.w && far(self.at(x - 1, v), self.at(x + 1, v)) > OTHER;
        let (n0, n1) = f.notch.unwrap_or((1, 0));
        // the row over a box and the one under it are seen with its edges, and no side stands there
        let (from, to) = if close { (f.from + 1, f.to - 1) } else { (f.from, f.to) };
        let rows = to + 1 - from - (n1 + 1 - n0);
        (u.saturating_sub(3)..=u + 3).map(|x| (from..=to).filter(|&v| v < n0 || v > n1).filter(|&v| changes(x, v) || changes(x + 1, v)).count()).any(|n| n * 10 >= rows * 9 || (close && rows > FLATTEST && n + 1 >= rows))
    }

    /// Where the sides at `a` and `b` stand again after a notch that begins past `last`: between, both bend in alike.
    fn past_notch(&self, a: usize, b: usize, last: usize, down: bool) -> Option<usize> {
        let wide = b - a;
        let next = |v: usize| if down { Some(v + 1).filter(|&v| v < self.h) } else { v.checked_sub(1) };
        let changes = |u: usize, v: usize| u >= 1 && u + 1 < self.w && far(self.at(u - 1, v), self.at(u + 1, v)) > OTHER;
        let (mut v, mut deepest, mut rows, mut alike) = (last, 0, 0, 0);
        while rows < 3 * wide {
            v = next(v)?;
            let l = (0..=wide * 2 / 5).find(|&d| changes(a + d, v));
            let r = (0..=wide * 2 / 5).find(|&d| changes(b - d, v));
            rows += 1;
            if let (Some(l), Some(r)) = (l, r) {
                alike += usize::from(l.abs_diff(r) <= 3);
                let d = l.min(r);
                // out again, and the sides go on from here
                if deepest * 8 >= wide && deepest >= 3 && d <= 1 && self.side(a, v) && self.side(b, v) {
                    let mut on = v;
                    let stands = (0..FLATTEST).all(|_| next(on).is_some_and(|n| { on = n; self.side(a, n) && self.side(b, n) }));
                    return (stands && alike * 10 >= rows * 8).then_some(v);
                }
                deepest = deepest.max(d);
            }
        }
        None
    }

    /// The color most of a box's width has at a height.
    fn across(&self, a: usize, b: usize, v: usize) -> Color {
        let edge = ((b - a) / 7).max(1);
        middle((a + edge..=b - edge).map(|u| self.at(u, v)).collect())
    }

    /// A level line and its parts: boxes that touch share one, and an upright side meets it where one ends.
    fn parts(&self, l: &Level) -> Vec<Level> {
        let changes = |u: usize, v: usize| u >= 1 && u + 1 < self.w && far(self.at(u - 1, v), self.at(u + 1, v)) > OTHER;
        let upright = |u: usize| {
            let up = l.from >= 2 + FLATTEST && (2..2 + FLATTEST).all(|k| changes(u, l.from - k));
            let down = l.to + 2 + FLATTEST <= self.h && (2..2 + FLATTEST).all(|k| changes(u, l.to + k));
            // a corner: a side that goes both ways is crossed by a line of the grid
            up != down
        };
        let mut at: Vec<usize> = vec![l.a];
        let mut u = l.a + NARROWEST;
        while u + NARROWEST <= l.b {
            if upright(u) {
                let from = u;
                while u < l.b && upright(u) {
                    u += 1;
                }
                at.push((from + u - 1) / 2);
            }
            u += 1;
        }
        at.push(l.b);
        let mut out = vec![*l];
        for n in 1..=3 {
            out.extend(at.windows(n + 1).filter(|w| w[n] - w[0] + 1 >= NARROWEST && at.len() > n + 1).map(|w| Level { a: w[0], b: w[n], ..*l }));
        }
        out
    }

    /// The color near a box's two sides at a height.
    fn beside_middle(&self, a: usize, b: usize, v: usize) -> Color {
        let edge = ((b - a) / 7).max(2);
        let wide = ((b - a) / 5).max(1);
        middle((a + edge..=a + edge + wide).chain(b.saturating_sub(edge + wide)..=b - edge).map(|u| self.at(u, v)).collect())
    }

    /// The boxes' outer lines: where each begins and ends, across and along. From every level line its two sides are
    /// followed up and down to where they stop. An edge that lies on a line of the grid needs no line of its own that way.
    fn frames(&self, levels: &[Level]) -> Vec<Level> {
        let mut out: Vec<Level> = Vec::new();
        // a second look where the first found nothing: a flat box, and one whose whisker has a cap as wide as the box
        let parts: Vec<Level> = levels.iter().flat_map(|l| self.parts(l)).collect();
        let mut first = None;
        for (l, close) in parts.iter().map(|&l| (l, false)).chain(parts.iter().map(|&l| (l, true))) {
            if l.b - l.a > self.w * 9 / 10 || out.iter().any(|f| f.like(l.a, l.b) && f.from <= l.from + 2 && f.to + 2 >= l.to) {
                continue;
            }
            // what lies over or in a box that was found is no other
            let taken = |f: &Level| l.a.max(f.a) + 2 < l.b.min(f.b) && l.from <= f.to && l.to >= f.from && f.b - f.a < 2 * (l.b - l.a);
            if close && out[..*first.get_or_insert(out.len())].iter().any(taken) {
                continue;
            }
            let mut notch = None;
            let mut follow = |start: usize, down: bool| {
                let (a, b) = (self.column(l.a, start, down), self.column(l.b, start, down));
                let (mut v, mut last, mut missed) = (start, start, 0);
                // where the sides stood before the last gap in them, and how many rows they have stood since
                let mut before: Option<(usize, usize)> = None;
                while missed < 6 && if down { v + 1 < self.h } else { v > 0 } {
                    v = if down { v + 1 } else { v - 1 };
                    // past a gap the sides go on: what is only a few rows high there is a cap as wide as the box
                    let goes_on = |v: usize| (0..FLATTEST).filter_map(|k| if down { Some(v + k) } else { v.checked_sub(k) }).filter(|&v| v < self.h && self.side(a, v) && self.side(b, v)).count() == FLATTEST;
                    if self.side(a, v) && self.side(b, v) && (!close || missed < 2 || goes_on(v)) {
                        // and it was the cap this began at
                        if missed >= 3 && last.abs_diff(start) < 2 {
                            return last;
                        }
                        if missed >= 2 {
                            before = Some((last, 0));
                        }
                        before = before.map(|(at, n)| (at, n + 1));
                        (last, missed) = (v, 0);
                    } else {
                        missed += 1;
                    }
                    if missed == 6 && notch.is_none() && last.abs_diff(start) >= 3 {
                        if let Some(on) = self.past_notch(a, b, last, down) {
                            notch = Some((last.min(on) + 1, last.max(on) - 1));
                            (v, last, missed, before) = (on, on, 0, None);
                        }
                    }
                }
                // a few rows past a gap are a cap as wide as the box
                before.filter(|b| b.1 < FLATTEST).map_or(last, |b| b.0)
            };
            let (from, to) = (follow(l.from, false), follow(l.to, true));
            let f = Level { from, to, notch, second: close, ..l };
            if f.to >= f.from + FLATTEST && self.straight(l.a, &f, close) && self.straight(l.b, &f, close) {
                out.push(f);
            }
        }
        out
    }

    /// The two edges and the median of a box so flat that its lines all but touch: each a row that differs more from the
    /// ground than those over and under it. None where there are not three.
    fn flat_lines(&self, f: &Level, lo: usize, hi: usize) -> Option<(f64, f64, f64)> {
        let Level { a, b, from, to, .. } = *f;
        // close to the sides, where most caps do not reach
        let (edge, wide) = (((b - a) / 10).max(2), ((b - a) / 10).max(1));
        let rows: Vec<Color> = (lo..=hi).map(|v| middle((a + edge..=a + edge + wide).chain(b - edge - wide..=b - edge).map(|u| self.at(u, v)).collect())).collect();
        let (first, last) = (rows[0], rows[rows.len() - 1]);
        let ink: Vec<f64> = rows.iter().map(|&c| far(c, first).min(far(c, last))).collect();
        // (the line's strongest row, the weakest since it)
        let (mut peaks, mut top, mut low, mut up): (Vec<usize>, usize, usize, bool) = (Vec::new(), 0, 0, true);
        for i in 1..ink.len() {
            if up {
                if ink[i] > ink[top] {
                    top = i;
                } else if ink[i] < ink[top] - OTHER {
                    peaks.push(top);
                    (up, low) = (false, i);
                }
            } else if ink[i] < ink[low] {
                low = i;
            } else if ink[i] > ink[low] + OTHER {
                (up, top) = (true, i);
            }
        }
        peaks.retain(|&i| lo + i >= from && lo + i <= to);
        let [one, between @ .., other] = &peaks[..] else { return None };
        let median = between.iter().copied().max_by(|&x, &y| ink[x].total_cmp(&ink[y]))?;
        // a line two rows thick has its middle between them
        let middle = |i: usize| {
            let ground = ink[i.saturating_sub(2)..(i + 3).min(ink.len())].iter().copied().fold(f64::INFINITY, f64::min);
            let near = i.saturating_sub(1)..(i + 2).min(ink.len());
            let weight = |k: usize| (ink[k] - ground - (ink[i] - ground) / 2.0).max(0.0);
            lo as f64 + near.clone().map(|k| weight(k) * k as f64).sum::<f64>() / near.map(weight).sum::<f64>() + 0.5
        };
        Some((middle(*one), middle(median), middle(*other)))
    }

    /// One box read inside its frame, and whether a whisker leaves it.
    fn read(&self, f: &Level) -> Option<(FoundBox, i32)> {
        let (a, b) = (f.a, f.b);
        let thick = ((THICKEST * (b - a) as f64) as usize).max(4);
        let (lo, hi) = (f.from.saturating_sub(4), (f.to + 4).min(self.h - 1));
        let rows: Vec<Color> = (lo..=hi).map(|v| self.across(a, b, v)).collect();
        let n = rows.len();
        let (top, bottom) = (f.from - lo, f.to - lo);
        if bottom < top + 3 {
            return None;
        }
        let fill = middle(rows[top + 1..bottom].to_vec());
        // an edge: the line between what is outside and the fill, or where one passes into the other
        let edge = |start: usize, step: isize| -> (f64, usize, Color, f64) {
            let row = |i: isize| rows[(start as isize + step * i).clamp(0, n as isize - 1) as usize];
            let outside = row(-3);
            let from_both = |c: Color| far(c, fill).min(far(c, outside));
            let (mut weight, mut sum, mut end, mut ink, mut most) = (0.0, 0.0, 0, fill, OTHER);
            for i in -2..=thick as isize {
                let d = from_both(row(i));
                if d > OTHER / 2.0 {
                    weight += d;
                    sum += d * i as f64;
                    end = i;
                    if d > most {
                        (most, ink) = (d, row(i));
                    }
                } else if weight > 0.0 && most > OTHER {
                    break;
                }
            }
            let inner = |i: isize| (start as isize + step * i).clamp(0, n as isize - 1) as usize;
            let at = |i: f64| (lo + start) as f64 + step as f64 * i + 0.5;
            if most > OTHER {
                return (at(sum / weight), inner(end), ink, weight);
            }
            // no line: half way from one color to the other
            let i = (-2..=thick as isize).find(|&i| far(row(i), fill) < far(row(i), outside)).unwrap_or(0);
            (at(i as f64 - 0.5), inner(i), fill, 0.0)
        };
        let (edge_a, in_a, ink_a, weight_a) = edge(top, 1);
        let (edge_b, in_b, ink_b, weight_b) = edge(bottom, -1);
        // a flat box's lines all but touch: there each is told by its own darkest row
        let flat = if f.notch.is_none() && bottom - top < FLAT { self.flat_lines(f, lo, hi) } else { None };
        let (edge_a, edge_b) = flat.map_or((edge_a, edge_b), |l| (l.0, l.2));
        // a cap, or another line: nothing lies between its edges
        if edge_b - edge_a < FLATTEST as f64 {
            return None;
        }
        let line = if far(ink_a, fill) >= far(ink_b, fill) { ink_a } else { ink_b };
        // the lines between the edges: the strongest is the median; one that goes on outside the box is the grid's
        let lines_in = |seen: &[Color]| -> Vec<(f64, f64)> {
        let ground = middle(seen[top + 1..bottom].to_vec());
        let mut lines: Vec<(f64, f64)> = Vec::new();
        let mut i = in_a + 1;
        while i < in_b {
            let from = i;
            let (mut weight, mut sum) = (0.0, 0.0);
            while i < in_b && far(seen[i], ground) > OTHER / 2.0 {
                let d = far(seen[i], ground);
                weight += d;
                sum += d * i as f64;
                i += 1;
            }
            let most = (from..i).map(|k| far(seen[k], ground)).fold(0.0, f64::max);
            // its thickness where it is at least half as strong: a soft edge is not part of it
            if most > OTHER && (from..i).filter(|&k| far(seen[k], ground) > most / 2.0).count() <= 3 * thick {
                let v = lo + (sum / weight).round() as usize;
                let beside = |u: usize| (v.saturating_sub(4)..=(v + 4).min(self.h - 1)).map(|y| far(self.at(u, v), self.at(u, y))).fold(0.0, f64::max) > OTHER;
                let grid = a >= 6 && b + 6 < self.w && beside(a - 6) && beside(b + 6);
                lines.push((lo as f64 + sum / weight + 0.5, if grid { most / 4.0 } else { weight }));
            }
            i = i.max(from + 1);
        }
        lines
        };
        // near the sides first, where a mean's marker does not reach; a notched box's median is in the middle only
        let mut lines = if f.notch.is_some() { Vec::new() } else { lines_in(&(lo..=hi).map(|v| self.beside_middle(a, b, v)).collect::<Vec<_>>()) };
        if lines.is_empty() {
            lines = lines_in(&rows);
        }
        // no line, and two colors: the median is where one passes into the other
        let two = || {
            let (i, j) = (in_a + 2, in_b.saturating_sub(2));
            let (first, last) = (*rows.get(i)?, *rows.get(j)?);
            let turn = (i..j).find(|&k| far(rows[k], first) > far(rows[k], last))?;
            let plain = |r: std::ops::Range<usize>, c: Color| r.clone().filter(|&k| far(rows[k], c) < OTHER).count() * 10 >= r.len() * 9;
            (far(first, last) > OTHER && turn > i + 2 && turn + 2 < j && plain(i..turn - 1, first) && plain(turn + 1..j, last)).then(|| (lo + turn) as f64)
        };
        let median = flat.map(|l| l.1).or_else(two).or(lines.iter().copied().max_by(|x, y| x.1.total_cmp(&y.1)).map(|l| l.0)).or({
            // on an edge: there the line is heavier than the other edge's
            if weight_a > 1.5 * weight_b {
                Some(edge_a)
            } else if weight_b > 1.5 * weight_a {
                Some(edge_b)
            } else {
                None
            }
        });
        let (whisker_a, seen_a) = self.whisker(a, b, if flat.is_some() { edge_a as usize } else { f.from }, -1, edge_a);
        let (whisker_b, seen_b) = self.whisker(a, b, if flat.is_some() { edge_b as usize } else { f.to }, 1, edge_b);
        Some((FoundBox { across: (a as f64, b as f64 + 1.0), marks: [whisker_a, Some(edge_a), median, Some(edge_b), whisker_b], fill, line }, i32::from(seen_a) + i32::from(seen_b)))
    }

    /// Where the whisker that leaves an edge ends, and whether there is one. `out`: the direction away from the box.
    fn whisker(&self, a: usize, b: usize, edge: usize, out: isize, edge_at: f64) -> (Option<f64>, bool) {
        let mid = (a + b) / 2;
        let half = (b - a) / 2;
        // how far from the middle the ground beside a whisker is looked at: past a cap as wide as the box
        let aside = half + 4;
        // a line of the grid through the box's middle comes out at both ends of the plot
        let far_end = |v: usize| {
            let own = (mid.saturating_sub(3)..=(mid + 3).min(self.w - 1)).map(|u| self.at(u, v));
            let beside = self.at(mid.checked_sub(aside).unwrap_or(mid + aside).min(self.w - 1), v);
            own.max_by(|x, y| far(*x, beside).total_cmp(&far(*y, beside))).filter(|c| far(*c, beside) > OTHER / 2.0)
        };
        // past the ticks of the axes
        let reach = 40.min(self.h / 6).max(16);
        let ticks = reach / 4;
        let ends = |rows: std::ops::Range<usize>| -> Option<Color> {
            let n = rows.len();
            let seen: Vec<Color> = rows.filter_map(far_end).collect();
            (seen.len() * 4 >= n && seen.len() >= 3).then(|| middle(seen))
        };
        let (first_rows, last_rows) = (ticks..reach.min(self.h), self.h.saturating_sub(reach)..self.h.saturating_sub(ticks));
        let at_ends = (ends(first_rows.clone()), ends(last_rows.clone()));
        // the whisker's own color: the strongest near the box, which a fainter line of the grid along it has not
        let stem_color = (2..14).filter_map(|i| {
            let v = edge as isize + out * i;
            (v >= 0 && (v as usize) < self.h).then_some(v as usize)
        }).flat_map(|v| (mid.saturating_sub(3)..=(mid + 3).min(self.w - 1)).map(move |u| (u, v))).map(|(u, v)| {
            let beside = self.at(mid.checked_sub(aside).unwrap_or(mid + aside).min(self.w - 1), v);
            let own = self.at(u, v);
            (far(own, beside), own)
        }).max_by(|x, y| x.0.total_cmp(&y.0)).map(|c| c.1);
        let grid = match (at_ends, stem_color) {
            // the whisker itself may reach one end of the plot: the line of the grid is what the other end shows
            ((Some(p), Some(q)), Some(s)) => {
                let (line, other) = if far(p, s) > far(q, s) { (p, q) } else { (q, p) };
                (far(line, s) > OTHER * 1.5 && (far(p, q) < OTHER * 2.0 || far(other, s) < far(line, s))).then_some(line)
            }
            _ => None,
        };
        // a dotted line of the grid in the whisker's own color: its longest dot. A whisker drawn solid ends where they begin
        let dots = match (at_ends, stem_color) {
            ((Some(p), Some(q)), Some(s)) if grid.is_none() && far(p, s).min(far(q, s)) < OTHER * 2.0 => {
                let longest = |rows: std::ops::Range<usize>| {
                    let mut run = 0;
                    rows.map(|v| { run = if far_end(v).is_some() { run + 1 } else { 0 }; run }).max().unwrap_or(0)
                };
                Some(longest(first_rows).min(longest(last_rows)))
            }
            _ => None,
        };
        // a row outward: how wide the ink through the middle is, and its middle
        let row = |i: usize| -> Option<(usize, usize)> {
            let v = edge as isize + out * i as isize;
            if v < 0 || v as usize >= self.h {
                return None;
            }
            let v = v as usize;
            let mut ground = [mid.checked_sub(aside), Some(mid + aside).filter(|&u| u < self.w)].into_iter().flatten().map(|u| self.at(u, v)).collect::<Vec<_>>();
            ground.extend(grid);
            let ink = |u: usize| {
                let c = self.at(u, v);
                ground.iter().all(|&g| far(c, g) > OTHER * 1.5 && (grid.is_none() || stem_color.is_none_or(|s| far(c, s) < 1.5 * far(c, g))))
            };
            let near = (0..=3.min(half / 2)).flat_map(|d| [mid - d, mid + d]).find(|&u| u < self.w && ink(u));
            let Some(c) = near else { return Some((0, mid)) };
            let (mut l, mut r) = (c, c);
            while l > 0 && c - l <= aside && ink(l - 1) {
                l -= 1;
            }
            while r + 1 < self.w && r - c <= aside && ink(r + 1) {
                r += 1;
            }
            Some((r - l + 1, (l + r) / 2))
        };
        let stem = 6.max((b - a) / 10);
        let cap = (stem + 2).max((b - a) / 5);
        // past the edge's own line
        let mut i = 1;
        while i <= 6 && row(i).is_some_and(|r| r.0 > stem) {
            i += 1;
        }
        let first = i;
        let (mut last, mut gap, mut longest_gap, mut inked) = (None, 0, 3, 0);
        let (mut run, mut dash) = (0, 0);
        while let Some((w, _)) = row(i) {
            if w == 0 {
                gap += 1;
                if gap == 2 && dots.is_some_and(|d| dash > 3 * d) {
                    break;
                }
                if gap > longest_gap * 2 + 2 || (last.is_none() && gap > 8) {
                    // a dashed line with wide gaps: the next dash is as long as those before it
                    let narrow = |k: usize| row(k).is_some_and(|r| r.0 > 0 && r.0 <= stem);
                    let next = (i..i + (3 * dash).min(24)).find(|&k| narrow(k));
                    match next {
                        Some(k) if dash >= 4 && (k..k + dash / 2 + 1).all(narrow) => {
                            longest_gap = longest_gap.max((k - i + gap) / 2);
                            i = k;
                            continue;
                        }
                        _ => break,
                    }
                }
                run = 0;
            } else if w <= stem {
                if last.is_some() && gap > 0 {
                    longest_gap = longest_gap.max(gap.min(8));
                }
                gap = 0;
                inked += 1;
                run += 1;
                dash = dash.max(run);
                last = Some(i);
            } else {
                // wide: a cap where it is thin, else something else that stands there
                let from = i;
                while row(i).is_some_and(|r| r.0 > stem) && i - from <= stem + 1 {
                    i += 1;
                }
                let (widest, at) = (from..i).filter_map(row).max_by_key(|r| r.0).unwrap_or((0, mid));
                // a dash of a line across the plot reaches further to one side
                let centered = at.abs_diff(mid) <= 2.max(widest / 6);
                if i - from <= stem && widest >= cap && centered && (last.is_some() || from == first) {
                    let at = edge as f64 + out as f64 * (from + i - 1) as f64 / 2.0 + 0.5;
                    return (Some(at), true);
                }
                // a marker on the whisker: it goes on behind it
                let mut j = i;
                while j - from <= b - a && row(j).is_some_and(|r| r.0 > stem) {
                    j += 1;
                }
                let on = |k: usize| row(k).is_some_and(|r| r.0 > 0 && r.0 <= stem);
                if inked >= 6 && (j..j + 12).filter(|&k| on(k)).count() >= 9 {
                    (i, gap) = (j, 0);
                    continue;
                }
                break;
            }
            i += 1;
        }
        match last {
            Some(l) if inked >= 2 => (Some(edge as f64 + out as f64 * (l as f64 + 0.5) + 0.5), true),
            // nothing leaves the box: that is where its whisker ends
            _ => (Some(edge_at), false),
        }
    }
}

/// Every box inside the area (x, y, width, height), in the order they stand. `lying`: their values run across.
pub fn find_boxes(src: &PixelSource, area: (f64, f64, f64, f64), lying: bool) -> Vec<FoundBox> {
    let side = |from: f64, length: f64, most: usize| {
        let a = (from.max(0.0).round() as usize).min(most);
        let b = ((from + length).max(0.0).round() as usize).min(most);
        (a, b.saturating_sub(a))
    };
    let ((x, w), (y, h)) = (side(area.0, area.2, src.width), side(area.1, area.3, src.height));
    let view = if lying { View { src, x, y, w: h, h: w, turned: true } } else { View { src, x, y, w, h, turned: false } };
    if view.w < NARROWEST + 2 || view.h < 6 {
        return Vec::new();
    }
    let levels = view.levels();
    let frames = view.frames(&levels);
    let mut read: Vec<(FoundBox, i32)> = frames.iter().filter_map(|f| view.read(f)).collect();
    let second: Vec<FoundBox> = frames.iter().filter(|f| f.second).filter_map(|f| view.read(f)).map(|b| b.0).collect();
    // the boxes of a figure are much alike in width, and a star or a cross beside them is no box: the usual width is the
    // one that stands in the most columns, a wide one before a narrow one
    let wide = |b: &FoundBox| b.across.1 - b.across.0;
    // A box ends at its corners; where the lines go on past them they are the grid's, with a box on either side.
    let gone = |b: &FoundBox| {
        let (l, r) = (b.across.0 as usize, b.across.1 as usize);
        let line = |k: usize| {
            let v = (b.marks[k].unwrap_or(0.0).max(4.0) as usize).min(view.h.saturating_sub(5));
            let ink = |u: usize| (v - 1..=v + 1).any(|y| far(view.at(u, y), view.at(u, v - 4)) > OTHER && far(view.at(u, y), view.at(u, v + 4)) > OTHER);
            l >= 6 && r + 6 < view.w && (ink(l - 6) || ink(l - 5)) && (ink(r + 5) || ink(r + 6))
        };
        i32::from(line(1)) + i32::from(line(3))
    };
    let goes_on = |b: &FoundBox| gone(b) == 2;
    let with_whisker: Vec<&(FoundBox, i32)> = read.iter().filter(|b| b.1 > 0 && !goes_on(&b.0)).collect();
    let columns = |w: f64| {
        let mut at: Vec<(f64, i32)> = with_whisker.iter().filter(|b| (wide(&b.0) / w - 1.0).abs() < 0.15).map(|b| ((b.0.across.0 + b.0.across.1) / 2.0, b.1)).collect();
        at.sort_by(|a, b| a.0.total_cmp(&b.0));
        at.dedup_by(|a, b| {
            let one = (a.0 - b.0).abs() < 0.5 * w;
            b.1 = if one { b.1.max(a.1) } else { b.1 };
            one
        });
        // one whisker may be a side of the next box, or a line of the grid; two are a box's
        at.iter().map(|c| if c.1 == 2 { 1.0 } else { 0.25 }).sum::<f64>() * w.powf(0.25)
    };
    let sure: Vec<&FoundBox> = with_whisker.iter().map(|b| &b.0).collect();
    let Some(usual) = sure.iter().map(|b| (columns(wide(b)), wide(b))).max_by(|a, b| a.0.total_cmp(&b.0)).map(|w| w.1) else { return Vec::new() };
    let mut near: Vec<f64> = sure.iter().map(|b| wide(b)).filter(|w| (w / usual - 1.0).abs() < 0.15).collect();
    near.sort_by(f64::total_cmp);
    let usual = near[near.len() / 2];
    // one that no whisker leaves is a box where it is as wide as the others
    let alike = |w: f64| (w / usual - 1.0).abs() < 0.15;
    // and so is one found at the second look, whiskers or none: parts of boxes that overlap are narrower
    read.retain(|b| alike(wide(&b.0)) || !second.contains(&b.0));
    // but not where its side is that of a box with whiskers: that is the space between two, closed by lines of the grid
    let sides: Vec<(f64, f64)> = read.iter().filter(|b| b.1 == 2 && alike(wide(&b.0))).map(|b| b.0.across).collect();
    let between = |b: &FoundBox| sides.iter().any(|o| (o.1 - b.across.0).abs() <= 4.0 || (o.0 - b.across.1).abs() <= 4.0);
    read.retain(|(b, whisker)| wide(b) > 0.45 * usual && wide(b) < 4.0 * usual && (*whisker > 0 || (b.marks[2].is_some() && alike(wide(b)) && !between(b))));
    let whiskers: Vec<(FoundBox, i32)> = read.clone();
    let short = |b: &FoundBox| 2 - whiskers.iter().find(|w| w.0 == *b).map_or(0, |w| w.1);
    let mut found: Vec<FoundBox> = read.into_iter().map(|b| b.0).collect();
    // what holds a whole box is no box: two that touch, or a frame around one
    let holds = |o: &FoundBox, b: &FoundBox| {
        let (e, f) = (|b: &FoundBox| (b.marks[1].unwrap_or(0.0), b.marks[3].unwrap_or(0.0)), 3.0);
        wide(b) < 0.75 * wide(o) && b.across.0 >= o.across.0 - f && b.across.1 <= o.across.1 + f && e(b).0 >= e(o).0 - f && e(b).1 <= e(o).1 + f
    };
    let whole: Vec<bool> = found.iter().map(|o| !found.iter().any(|b| holds(o, b))).collect();
    let mut keep = whole.iter();
    found.retain(|_| keep.next() == Some(&true));
    // one box stands in a column: what is narrower over or under it are its outliers
    let outlier = |b: &FoundBox, o: &FoundBox| {
        let mid = |b: &FoundBox| (b.across.0 + b.across.1) / 2.0;
        wide(b) < 0.8 * wide(o) && wide(o) < 1.5 * usual && (mid(b) - mid(o)).abs() < 0.2 * wide(o)
    };
    let beside: Vec<bool> = found.iter().map(|b| !found.iter().any(|o| outlier(b, o))).collect();
    let mut keep = beside.iter();
    found.retain(|_| keep.next() == Some(&true));
    // one box seen twice, by its line's outer and inner side: the larger is the whole of it. But what is much wider than
    // the others comes after them: lines of the grid between two boxes make a frame too
    let size = |b: &FoundBox| (b.across.1 - b.across.0) * (b.marks[3].unwrap_or(0.0) - b.marks[1].unwrap_or(0.0));
    // And a column has one box: the likeliest is taken, and the rest are its outliers, a letter over it, a cap.
    let odd = |b: &FoundBox| if alike(wide(b)) { 0 } else if wide(b) > 0.6 * usual && wide(b) < 1.5 * usual { 1 } else { 2 };
    let mut ranked: Vec<(i32, i32, f64, FoundBox)> = found.into_iter().map(|b| (2 * odd(&b) + i32::from(short(&b) == 2), gone(&b) + short(&b), size(&b), b)).collect();
    ranked.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(b.2.total_cmp(&a.2)));
    let found: Vec<FoundBox> = ranked.into_iter().map(|r| r.3).collect();
    let mut out: Vec<FoundBox> = Vec::new();
    for b in found {
        let over = |o: &FoundBox| {
            let across = b.across.1.min(o.across.1) - b.across.0.max(o.across.0);
            across > 0.3 * wide(&b).min(wide(o))
        };
        if !out.iter().any(over) {
            out.push(b);
        }
    }
    // all five values alike: a line as wide as the boxes, where no box stands
    if out.len() >= 2 {
        for l in levels.iter().filter(|l| alike((l.b + 1 - l.a) as f64) && l.to - l.from < 8.max((usual * 0.15) as usize)) {
            let (a, b) = (l.a as f64, l.b as f64 + 1.0);
            let taken = out.iter().any(|o| b.min(o.across.1) - a.max(o.across.0) > 0.2 * (b - a));
            let turns = [l.a, l.b].into_iter().any(|u| {
                let up = l.from >= 6 && (3..6).all(|k| view.side(u, l.from - k));
                let down = l.to + 6 < view.h && (3..6).all(|k| view.side(u, l.to + k));
                up || down
            });
            if taken || turns {
                continue;
            }
            // a changed row is seen from both its sides: the line itself is between
            let at = (l.from + l.to) as f64 / 2.0 + 0.5;
            let line = view.across(l.a, l.b, (l.from + l.to) / 2);
            out.push(FoundBox { across: (a, b), marks: [Some(at); 5], fill: line, line });
        }
    }
    let (dx, dy) = if lying { (y as f64, x as f64) } else { (x as f64, y as f64) };
    for b in &mut out {
        b.across = (b.across.0 + dx, b.across.1 + dx);
        b.marks = b.marks.map(|m| m.map(|m| m + dy));
    }
    out.sort_by(|a, b| a.across.0.total_cmp(&b.across.0));
    out
}
