//! The points drawn beyond the whiskers of a box plot: one marker each, in line with its box.
//!
//! What stands there is told from the ground of its row and of its column, so that a line of the grid is none of it. A
//! marker looks the same in a mirror, which a letter or a P value over a box does not, and the markers of a figure are
//! alike in size. Where some lie over each other, the shape of one that stands alone says where each is.

use super::box_find::FoundBox;
use super::sample_pixel::PixelSource;

type Color = [f64; 3];

/// Two colors this far apart are two.
const OTHER: f64 = 40.0;

fn far(a: Color, b: Color) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

fn middle(mut all: Vec<Color>) -> Color {
    let m = all.len() / 2;
    [0, 1, 2].map(|c| all.select_nth_unstable_by(m, |a, b| a[c].total_cmp(&b[c])).1[c])
}

/// What stands together over or under a box, in pixels across it and along it.
struct Mark {
    of: usize,
    /// The first and last pixel, across and along.
    u: (i64, i64),
    v: (i64, i64),
    /// Where it touches the whisker's end: 1 after it, -1 before it, 0 where it stands clear.
    held: i64,
    ink: std::collections::HashSet<(i64, i64)>,
}

impl Mark {
    fn wide(&self) -> i64 {
        self.u.1 - self.u.0 + 1
    }
    fn high(&self) -> i64 {
        self.v.1 - self.v.0 + 1
    }
    fn middle(&self) -> (f64, f64) {
        ((self.u.0 + self.u.1 + 1) as f64 / 2.0, (self.v.0 + self.v.1 + 1) as f64 / 2.0)
    }
    /// Whether it is drawn as another is, one pixel off allowed.
    fn alike(&self, o: &Mark) -> bool {
        let covers = |a: &Mark, b: &Mark| {
            let (du, dv) = (b.u.0 - a.u.0, b.v.0 - a.v.0);
            let near = |u: i64, v: i64| [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| b.ink.contains(&(u + du + d.0, v + dv + d.1)));
            a.ink.iter().filter(|(u, v)| near(*u, *v)).count() * 10 >= a.ink.len() * 9
        };
        self.wide().abs_diff(o.wide()) <= 1 && self.high().abs_diff(o.high()) <= 1 && covers(self, o) && covers(o, self)
    }
    /// The share of it that is there in a mirror too, one pixel off allowed.
    fn mirrored(&self, upright: bool) -> f64 {
        let there = |u: i64, v: i64| (-1..=1).any(|d| self.ink.contains(&if upright { (u, v + d) } else { (u + d, v) }));
        let kept = self.ink.iter().filter(|(u, v)| if upright { there(*u, self.v.0 + self.v.1 - v) } else { there(self.u.0 + self.u.1 - u, *v) }).count();
        kept as f64 / self.ink.len() as f64
    }
}

/// The points beyond each box's whiskers, in image pixels: for each box its own, in the order of the picture.
pub fn find_outliers(src: &PixelSource, area: (f64, f64, f64, f64), lying: bool, boxes: &[FoundBox]) -> Vec<Vec<(f64, f64)>> {
    let (across, along) = if lying { ((area.1, area.3), (area.0, area.2)) } else { ((area.0, area.2), (area.1, area.3)) };
    let most = if lying { (src.height, src.width) } else { (src.width, src.height) };
    let span = |s: (f64, f64), most: usize| ((s.0.max(0.0).round() as i64).min(most as i64), ((s.0 + s.1).max(0.0).round() as i64).min(most as i64));
    let ((u0, u1), (v0, v1)) = (span(across, most.0), span(along, most.1));
    let at = |u: i64, v: i64| -> Color {
        let (x, y) = if lying { (v, u) } else { (u, v) };
        let i = (y as usize * src.width + x as usize) * 4;
        [0, 1, 2].map(|k| f64::from(src.data[i + k]))
    };
    let mid = |b: &FoundBox| (b.across.0 + b.across.1) / 2.0;
    let wide = |b: &FoundBox| b.across.1 - b.across.0;
    let mut marks: Vec<Mark> = Vec::new();
    let mut beside: Vec<(usize, (i64, i64), (i64, i64))> = Vec::new();
    for (of, b) in boxes.iter().enumerate() {
        let ends = b.marks.iter().flatten().fold(None, |e: Option<(f64, f64)>, m| Some(e.map_or((*m, *m), |e| (e.0.min(*m), e.1.max(*m)))));
        let Some((first, last)) = ends else { continue };
        // as far as halfway to the next box
        let next = boxes.iter().map(|o| (mid(o) - mid(b)).abs()).filter(|d| *d > 0.3 * wide(b)).fold(f64::INFINITY, f64::min);
        let reach = (0.75 * wide(b)).max(9.0).min(next / 2.0);
        let (a, z) = (((mid(b) - reach) as i64).max(u0), ((mid(b) + reach) as i64).min(u1 - 1));
        if z - a < 4 {
            continue;
        }
        // past the cap, whose line is as thick as it is drawn: there is ink on both sides of the middle
        let past = |end: f64, out: i64| {
            let mut v = end.floor() as i64 + out;
            let (off, ground) = ((0.15 * wide(b)).max(3.0) as i64, (end as i64 + out * 14).clamp(v0, v1 - 1));
            let there = |v: i64, d: i64| far(at((mid(b) as i64 + d).clamp(u0, u1 - 1), v), at((mid(b) as i64 + d).clamp(u0, u1 - 1), ground)) > OTHER;
            let from = v;
            while v > v0 && v < v1 - 1 && (v - from).abs() < 6 && there(v, off) && there(v, -off) {
                v += out;
            }
            if (v - from).abs() < 6 { v } else { from }
        };
        let (low, high) = (past(first, -1), past(last, 1));
        let beyond: Vec<i64> = (v0..v1).filter(|v| *v <= low || *v >= high).collect();
        if beyond.is_empty() {
            continue;
        }
        let paper = middle(beyond.iter().flat_map(|&v| [at(a, v), at(z, v)]).collect());
        // a line of the grid may run through the middle of the boxes, dashed or not: what is much of a column is its ground
        let ground: Vec<Option<Color>> = (a..=z)
            .map(|u| {
                let other: Vec<Color> = beyond.iter().map(|&v| at(u, v)).filter(|c| far(*c, paper) > OTHER / 2.0).collect();
                let m = (!other.is_empty()).then(|| middle(other.clone()))?;
                (other.iter().filter(|c| far(**c, m) < OTHER / 2.0).count() * 3 > beyond.len()).then_some(m)
            })
            .collect();
        let mut ink: std::collections::HashSet<(i64, i64)> = Default::default();
        for &v in &beyond {
            // and one that crosses it shows on both sides of the marker
            let row = Some(at(a, v)).filter(|c| far(*c, at(z, v)) < OTHER / 2.0);
            for u in a..=z {
                let c = at(u, v);
                if [Some(paper), row, ground[(u - a) as usize]].iter().flatten().all(|g| far(c, *g) > OTHER) {
                    ink.insert((u, v));
                }
            }
        }
        let mut left: Vec<(i64, i64)> = ink.iter().copied().collect();
        left.sort_unstable();
        for start in left {
            if !ink.remove(&start) {
                continue;
            }
            let mut m = Mark { of, u: (start.0, start.0), v: (start.1, start.1), held: 0, ink: Default::default() };
            let mut open = vec![start];
            while let Some((u, v)) = open.pop() {
                m.ink.insert((u, v));
                m.u = (m.u.0.min(u), m.u.1.max(u));
                m.v = (m.v.0.min(v), m.v.1.max(v));
                for d in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                    let n = (u + d.0, v + d.1);
                    if ink.remove(&n) {
                        open.push(n);
                    }
                }
            }
            // it stands clear of the whisker's end, of the plot's edge and of what is beside it
            let clear = m.u.0 > a && m.u.1 < z && m.v.0 > v0 && m.v.1 < v1 - 1;
            m.held = if m.v.1 == low { 1 } else if m.v.0 == high { -1 } else { 0 };
            if m.ink.len() > 3 {
                beside.push((m.of, m.u, m.v));
            }
            if clear && m.wide() >= 3 && (m.middle().0 - mid(b)).abs() <= 1.6_f64.max(0.06 * wide(b)) && m.mirrored(false) > 0.8 {
                marks.push(m);
            }
        }
    }
    // one of several in a row, as a star of three, has some on both sides
    marks.retain(|m| {
        let on = |left: bool| {
            beside.iter().any(|(of, u, v)| {
                let gap = if left { m.u.0 - u.1 } else { u.0 - m.u.1 };
                *of == m.of && gap > 0 && gap <= m.wide() && v.0 <= m.middle().1 as i64 && v.1 >= m.middle().1 as i64
            })
        };
        !(on(true) && on(false))
    });
    // dots or dashes in even steps are a line's, not markers
    let mut line = vec![false; marks.len()];
    for of in 0..boxes.len() {
        let mut own: Vec<usize> = (0..marks.len()).filter(|&i| marks[i].of == of).collect();
        own.sort_by_key(|&i| marks[i].v.0);
        let step = |k: usize| marks[own[k + 1]].middle().1 - marks[own[k]].middle().1;
        let mut from = 0;
        for k in 1..own.len() {
            let even = k + 1 < own.len() && (step(k) - step(k - 1)).abs() <= 1.0 && step(k) <= 5.0 * marks[own[k]].high().max(3) as f64;
            if !even {
                if k - from >= 4 {
                    own[from..=k].iter().for_each(|&i| line[i] = true);
                }
                from = k;
            }
        }
    }
    let mut line = line.iter();
    marks.retain(|_| line.next() == Some(&false));
    // letters and stars that say what differs stand on one row over the boxes, or as far over each: marks in line, of a
    // shape that is nowhere else, are labels
    let end = |m: &Mark| boxes[m.of].marks.iter().flatten().fold(f64::INFINITY, |a, b| a.min(*b));
    let over = |m: &Mark| end(m) - m.middle().1;
    let in_line = |m: &Mark, o: &Mark| m.of != o.of && over(m) > 0.0 && over(o) > 0.0;
    let on_row = |m: &Mark, o: &Mark| in_line(m, o) && (m.middle().1 - o.middle().1).abs() <= 1.5;
    let as_far = |m: &Mark, o: &Mark| in_line(m, o) && (over(m) - over(o)).abs() <= 1.5;
    let label: Vec<bool> = marks
        .iter()
        .map(|m| {
            let with = |line: &dyn Fn(&Mark, &Mark) -> bool, least: usize| {
                marks.iter().filter(|o| line(m, o)).count() >= least && !marks.iter().any(|o| !std::ptr::eq(m, o) && !line(m, o) && m.alike(o))
            };
            with(&on_row, 1) || with(&as_far, 2)
        })
        .collect();
    let mut label = label.iter();
    marks.retain(|_| label.next() == Some(&false));
    // those that stand alone say how large a marker is
    let alone = |m: &&Mark| m.held == 0 && m.high() >= 3 && (m.high() - m.wide()).abs() <= 1.max(m.wide() / 5) && m.mirrored(true) > 0.6;
    let mut sizes: Vec<i64> = marks.iter().filter(alone).map(Mark::wide).collect();
    sizes.sort_unstable();
    let mut out = vec![Vec::new(); boxes.len()];
    let Some(&size) = sizes.get(sizes.len() / 2) else { return out };
    let near = |s: i64| (s - size).abs() <= 1.max(size / 4);
    let place = |m: &Mark, along: f64| if lying { (along, m.middle().0) } else { (m.middle().0, along) };
    let shape = marks.iter().filter(alone).filter(|m| m.wide() == size).min_by_key(|m| (m.high() - size).abs());
    // the series of a figure may each have a size of their own
    let kin = |m: &&Mark| near(m.wide()) || (alone(m) && m.wide() * 2 >= size && m.wide() <= 2 * size);
    for m in marks.iter().filter(kin) {
        // the cap hides some of one that touches it: its far side is seen
        if m.held != 0 && m.high() * 5 > size * 2 && m.high() <= size + 1 {
            let edge = if m.held > 0 { m.v.0 as f64 + size as f64 / 2.0 } else { m.v.1 as f64 + 1.0 - size as f64 / 2.0 };
            out[m.of].push(place(m, edge));
            continue;
        }
        if near(m.high()) || alone(&m) {
            out[m.of].push(place(m, m.middle().1));
            continue;
        }
        let Some(shape) = shape.filter(|_| m.high() > size) else { continue };
        // each place where the lone marker's shape lies wholly on the ink, the one that explains the most first
        let mut left = m.ink.clone();
        let (off, tall) = (m.u.0 + (m.wide() - shape.wide()) / 2 - shape.u.0, shape.high());
        while left.len() * 8 > shape.ink.len() {
            let best = (m.v.0 - 1..=m.v.1 + 2 - tall)
                .filter_map(|v| {
                    let put = |p: &(i64, i64)| (p.0 + off, p.1 - shape.v.0 + v);
                    let on = shape.ink.iter().filter(|p| m.ink.contains(&put(p))).count();
                    let new = shape.ink.iter().filter(|p| left.contains(&put(p))).count();
                    (on * 4 >= shape.ink.len() * 3 && new > 0).then_some((new, on, v))
                })
                .max();
            let Some((new, _, v)) = best else { break };
            if new * 8 < shape.ink.len() {
                break;
            }
            for p in &shape.ink {
                for d in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                    left.remove(&(p.0 + off + d.0, p.1 - shape.v.0 + v + d.1));
                }
            }
            out[m.of].push(place(m, v as f64 + tall as f64 / 2.0));
        }
    }
    let value = |p: &(f64, f64)| if lying { p.0 } else { p.1 };
    out.iter_mut().for_each(|o| o.sort_by(|a, b| value(a).total_cmp(&value(b))));
    out
}
