//! The record laid back over the figure: what is drawn in a series' color and not recorded, and what is recorded where
//! nothing is drawn. For markers the marker model is asked too, which goes by shape where the reading went by color.
//! Cases: `docs/v3.7-check-cases.md`.

use crate::seen_markers::SeenMarker;
use plottracer_core::algorithms::color_filter::Rgb;
use plottracer_core::algorithms::find_lines::geom::js as v8;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::algorithms::find_lines::raster::label;

/// A series as it is recorded, in the picture's pixels.
pub struct Recorded {
    pub points: Vec<[f64; 2]>,
    /// A line that was followed, point to point: anything between two of them that is not drawn or not recorded counts.
    pub followed: bool,
}

pub struct Figure<'a> {
    pub rgba: &'a [u8],
    pub width: usize,
    pub height: usize,
    pub paper: Rgb,
    pub region: IBox,
    pub not_data: &'a [IBox],
    /// What the marker model saw; None where it could not be asked.
    pub markers: Option<&'a [SeenMarker]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Odd {
    /// Drawn in the series' color, and no series has it.
    NotRecorded,
    /// A marker of the series' color without a point.
    NoPoint,
    /// Points of a series of markers where no marker is.
    NoMarker,
    /// Points where nothing is drawn, in any color: another line may lie over this one.
    NotDrawn,
}

/// One place where the record and the figure disagree.
#[derive(Clone, Debug, PartialEq)]
pub struct Disagreement {
    pub series: usize,
    pub odd: Odd,
    pub at: [f64; 2],
    /// How many points or markers it is about; 1 for a stretch of a line.
    pub count: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SecondLook {
    pub odd: Vec<Disagreement>,
    /// Series whose points lie on no one color.
    pub unknown: Vec<usize>,
}

/// Two colors this near are one ink.
const SAME_INK: f64 = 60.0;
/// A pixel nearer the paper than this is paper.
const PAPER: f64 = 60.0;
/// So near the record, px, the ink is recorded.
const NEAR: f64 = 7.0;
/// A point has its ink within this, px.
const ON: i64 = 3;
/// What is missing is at least this part of the plot's longer side, and this many px.
const LONG: f64 = 0.04;
const LEAST: f64 = 15.0;
/// Pieces with no more than this between them, px, are one.
const APART: f64 = 15.0;
/// Straight level or upright runs this part of the plot's side are a grid line, an axis or a frame.
const RULED: f64 = 0.1;
/// A piece no thicker than this, px, that is level or upright is what another line left of a grid line, or an error bar.
const THIN: f64 = 4.0;
/// A marker the model is this sure of.
const SURE: f64 = 0.5;
/// A series is one of markers where the model sees one at this part of its points.
const MARKED: f64 = 0.6;

fn apart(a: Rgb, b: Rgb) -> f64 {
    v8::hypot(&[a[0] - b[0], a[1] - b[1], a[2] - b[2]])
}

struct Look<'a> {
    f: &'a Figure<'a>,
    series: &'a [Recorded],
    inks: Vec<Option<Rgb>>,
}

/// Every place where the record and the figure disagree, series by series.
pub fn second_look(f: &Figure, series: &[Recorded]) -> SecondLook {
    let inks: Vec<Option<Rgb>> = series.iter().map(|s| ink_under(f, s)).collect();
    let unknown = (0..series.len()).filter(|&i| !series[i].points.is_empty() && inks[i].is_none()).collect();
    let look = Look { f, series, inks };
    let mut odd = Vec::new();
    look.lines(&mut odd);
    look.markers(&mut odd);
    look.not_drawn(&mut odd);
    odd.sort_by(|a, b| a.series.cmp(&b.series).then(b.count.cmp(&a.count)));
    SecondLook { odd, unknown }
}

fn color_at(f: &Figure, x: i64, y: i64) -> Option<Rgb> {
    if x < 0 || y < 0 || x >= f.width as i64 || y >= f.height as i64 {
        return None;
    }
    let i = (y as usize * f.width + x as usize) * 4;
    Some([f.rgba[i] as f64, f.rgba[i + 1] as f64, f.rgba[i + 2] as f64])
}

/// The one color most of a series' points lie on: the darkest near each, and of those the one between.
fn ink_under(f: &Figure, s: &Recorded) -> Option<Rgb> {
    let near = |p: &[f64; 2]| -> Option<Rgb> {
        let (x, y) = (p[0].floor() as i64, p[1].floor() as i64);
        (-ON..=ON).flat_map(|b| (-ON..=ON).map(move |a| (a, b))).filter_map(|(a, b)| color_at(f, x + a, y + b)).filter(|c| apart(*c, f.paper) > PAPER).max_by(|a, b| apart(*a, f.paper).total_cmp(&apart(*b, f.paper)))
    };
    let on: Vec<Rgb> = s.points.iter().filter_map(near).collect();
    if on.is_empty() || on.len() * 2 < s.points.len() {
        return None;
    }
    let ink: Rgb = [0, 1, 2].map(|i| {
        let mut v: Vec<f64> = on.iter().map(|c| c[i]).collect();
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    });
    (on.iter().filter(|c| apart(**c, ink) < SAME_INK).count() * 2 >= on.len()).then_some(ink)
}

impl Look<'_> {
    fn in_data(&self, x: f64, y: f64, by: f64) -> bool {
        let r = &self.f.region;
        x >= r.x0 + by && x <= r.x1 - by && y >= r.y0 + by && y <= r.y1 - by && !self.f.not_data.iter().any(|b| x >= b.x0 - by && x <= b.x1 + by && y >= b.y0 - by && y <= b.y1 + by)
    }

    fn has_ink(&self, p: [f64; 2], ink: Rgb, r: i64) -> bool {
        let (x, y) = (p[0].floor() as i64, p[1].floor() as i64);
        (-r..=r).any(|b| (-r..=r).any(|a| color_at(self.f, x + a, y + b).is_some_and(|c| apart(c, ink) < 1.5 * SAME_INK)))
    }

    /// Whether anything is drawn at a point.
    fn is_drawn(&self, p: [f64; 2]) -> bool {
        let (x, y) = (p[0].floor() as i64, p[1].floor() as i64);
        (-ON..=ON).any(|b| (-ON..=ON).any(|a| color_at(self.f, x + a, y + b).is_some_and(|c| apart(c, self.f.paper) > PAPER / 2.0)))
    }

    /// The px that are near what is recorded: along a followed line, round every point, and the box between two points of a
    /// line sampled by hand, where the line is drawn between them.
    fn recorded(&self) -> Vec<bool> {
        let (w, h) = (self.f.width, self.f.height);
        let mut near = vec![false; w * h];
        let mut fill = |x0: f64, y0: f64, x1: f64, y1: f64| {
            let to = |v: f64, most: usize| v.max(0.0).min(most as f64) as usize;
            for y in to(y0.floor(), h)..to(y1.floor() + 1.0, h) {
                near[y * w + to(x0.floor(), w)..y * w + to(x1.floor() + 1.0, w)].fill(true);
            }
        };
        for (s, ink) in self.series.iter().zip(&self.inks) {
            for p in &s.points {
                fill(p[0] - NEAR, p[1] - NEAR, p[0] + NEAR, p[1] + NEAR);
            }
            let mut order: Vec<[f64; 2]> = s.points.clone();
            if !s.followed {
                // a point beside the line does not take part in it
                order.retain(|p| ink.is_none_or(|ink| self.has_ink(*p, ink, ON)));
                order.sort_by(|a, b| a[0].total_cmp(&b[0]));
            }
            for p in order.windows(2) {
                let (dx, dy) = (p[1][0] - p[0][0], p[1][1] - p[0][1]);
                let n = v8::hypot(&[dx, dy]).ceil().max(1.0);
                let on = |t: f64| [p[0][0] + dx * t, p[0][1] + dy * t];
                if s.followed {
                    (1..n as usize).step_by(2).map(|k| on(k as f64 / n)).for_each(|q| fill(q[0] - NEAR, q[1] - NEAR, q[0] + NEAR, q[1] + NEAR));
                } else if ink.is_some_and(|ink| (1..8).filter(|&k| self.has_ink(on(k as f64 / 8.0), ink, 2 * ON)).count() >= 4) {
                    fill(p[0][0].min(p[1][0]) - NEAR, p[0][1].min(p[1][1]) - NEAR, p[0][0].max(p[1][0]) + NEAR, p[0][1].max(p[1][1]) + NEAR);
                }
            }
        }
        near
    }

    /// The part of a series' points the model sees a marker at.
    fn marked(&self, s: &Recorded) -> f64 {
        let Some(seen) = self.f.markers.filter(|_| !s.points.is_empty()) else { return 0.0 };
        s.points.iter().filter(|p| marker_at(seen, **p, 0.3).is_some()).count() as f64 / s.points.len() as f64
    }

    /// Whether a series is markers by themselves: not followed as a line, and the model sees markers at its points.
    fn is_markers(&self, i: usize) -> bool {
        !self.series[i].followed && self.marked(&self.series[i]) >= MARKED
    }

    /// Stretches in a line's color that no series has.
    fn lines(&self, odd: &mut Vec<Disagreement>) {
        let near = self.recorded();
        let (w, h) = (self.f.width, self.f.height);
        let (rw, rh) = (self.f.region.x1 - self.f.region.x0, self.f.region.y1 - self.f.region.y0);
        let least = LEAST.max(LONG * rw.max(rh));
        let mut asked: Vec<Rgb> = Vec::new();
        for (i, ink) in self.inks.iter().enumerate() {
            let Some(ink) = ink.filter(|_| !self.is_markers(i)) else { continue };
            if asked.iter().any(|a| apart(*a, ink) < SAME_INK) {
                continue;
            }
            asked.push(ink);
            let mut mask: Vec<u8> = (0..w * h)
                .map(|at| {
                    let (x, y) = (at % w, at / w);
                    let c = [self.f.rgba[at * 4] as f64, self.f.rgba[at * 4 + 1] as f64, self.f.rgba[at * 4 + 2] as f64];
                    let own = apart(c, ink);
                    (!near[at] && own < SAME_INK && self.in_data(x as f64 + 0.5, y as f64 + 0.5, 3.0) && !self.inks.iter().flatten().any(|o| apart(c, *o) < own)) as u8
                })
                .collect();
            without_ruled(&mut mask, w, h, [least.max(RULED * rw) as usize, least.max(RULED * rh) as usize]);
            let (labels, count) = label(&mask, w, h, true);
            let mut pieces: Vec<Vec<usize>> = vec![Vec::new(); count + 1];
            labels.iter().enumerate().filter(|(at, _)| mask[*at] == 1).for_each(|(at, &l)| pieces[l as usize].push(at));
            let mut found: Vec<([f64; 4], Vec<usize>)> = Vec::new();
            for p in pieces.into_iter().filter(|p| !p.is_empty()) {
                let (mut x, mut y) = ((w, 0), (h, 0));
                for &at in &p {
                    x = (x.0.min(at % w), x.1.max(at % w));
                    y = (y.0.min(at / w), y.1.max(at / w));
                }
                let (wide, tall) = ((x.1 - x.0 + 1) as f64, (y.1 - y.0 + 1) as f64);
                if wide.max(tall) < least || wide.min(tall) <= THIN || is_error_bar(&p, w, x) {
                    continue;
                }
                found.push(([x.0 as f64, x.1 as f64, y.0 as f64, y.1 as f64], p));
            }
            // the pieces of one line, that markers or other lines part, are one place
            let mut k = 0;
            while k < found.len() {
                let near = |a: &[f64; 4], b: &[f64; 4]| a[0] - APART <= b[1] && b[0] - APART <= a[1] && a[2] - APART <= b[3] && b[2] - APART <= a[3];
                match (k + 1..found.len()).find(|&m| near(&found[k].0, &found[m].0)) {
                    Some(m) => {
                        let (b, p) = found.swap_remove(m);
                        let a = &mut found[k];
                        a.0 = [a.0[0].min(b[0]), a.0[1].max(b[1]), a.0[2].min(b[2]), a.0[3].max(b[3])];
                        a.1.extend(p);
                        // it reaches further now
                        k = 0;
                    }
                    None => k += 1,
                }
            }
            for (b, p) in found {
                // the px of it nearest its middle
                let (mx, my) = ((b[0] + b[1]) / 2.0, (b[2] + b[3]) / 2.0);
                let Some(&at) = p.iter().min_by(|a, b| v8::hypot(&[(**a % w) as f64 - mx, (**a / w) as f64 - my]).total_cmp(&v8::hypot(&[(**b % w) as f64 - mx, (**b / w) as f64 - my]))) else { continue };
                odd.push(Disagreement { series: i, odd: Odd::NotRecorded, at: [(at % w) as f64 + 0.5, (at / w) as f64 + 0.5], count: 1 });
            }
        }
    }

    /// Markers without a point, and points of a series of markers without a marker.
    fn markers(&self, odd: &mut Vec<Disagreement>) {
        let Some(seen) = self.f.markers else { return };
        let of: Vec<usize> = (0..self.series.len()).filter(|&i| self.inks[i].is_some() && self.is_markers(i)).collect();
        if of.is_empty() {
            return;
        }
        for m in seen.iter().filter(|m| m.score >= SURE && self.in_data(m.x, m.y, 0.0)) {
            let has = |p: &[f64; 2]| v8::hypot(&[p[0] - m.x, p[1] - m.y]) <= (m.width / 2.0).max(4.0);
            if self.series.iter().any(|s| s.points.iter().any(has)) {
                continue;
            }
            let ink = |i: &&usize| self.inks[**i].is_some_and(|ink| self.has_ink([m.x, m.y], ink, (m.width / 2.0).ceil() as i64));
            if let Some(&i) = of.iter().find(ink) {
                odd.push(Disagreement { series: i, odd: Odd::NoPoint, at: [m.x, m.y], count: 1 });
            }
        }
        for &i in &of {
            let off: Vec<[f64; 2]> = self.series[i].points.iter().copied().filter(|p| marker_at(seen, *p, 0.15).is_none()).collect();
            if let Some(&at) = off.first() {
                odd.push(Disagreement { series: i, odd: Odd::NoMarker, at, count: off.len() });
            }
        }
    }

    /// Points where nothing in their series' color is drawn, those next to each other as one place.
    fn not_drawn(&self, odd: &mut Vec<Disagreement>) {
        let least = LEAST.max(LONG * (self.f.region.x1 - self.f.region.x0));
        for (i, s) in self.series.iter().enumerate() {
            if self.inks[i].is_none() || self.is_markers(i) {
                continue;
            }
            let bare: Vec<bool> = s.points.iter().map(|p| !self.is_drawn(*p)).collect();
            let mut from = 0;
            while from < bare.len() {
                if !bare[from] {
                    from += 1;
                    continue;
                }
                let to = (from..bare.len()).take_while(|&k| bare[k]).last().unwrap_or(from);
                let long = v8::hypot(&[s.points[to][0] - s.points[from][0], s.points[to][1] - s.points[from][1]]);
                // a followed line goes over its own gaps, as a dashed one has
                if !s.followed || long >= least {
                    odd.push(Disagreement { series: i, odd: Odd::NotDrawn, at: s.points[(from + to) / 2], count: to - from + 1 });
                }
                from = to + 1;
            }
        }
    }
}

/// Whether most of a piece stands in a few columns: an upright stem with its caps.
fn is_error_bar(piece: &[usize], w: usize, x: (usize, usize)) -> bool {
    let mut columns = vec![0usize; x.1 - x.0 + 1];
    piece.iter().for_each(|at| columns[at % w - x.0] += 1);
    let stem = columns.windows((THIN as usize).min(columns.len())).map(|c| c.iter().sum::<usize>()).max().unwrap_or(0);
    stem * 10 >= piece.len() * 6
}

/// Takes out the long straight runs, level and upright, that are at least this long.
fn without_ruled(mask: &mut [u8], w: usize, h: usize, long: [usize; 2]) {
    let mut out = Vec::new();
    let mut runs = |n: usize, m: usize, least: usize, at: &dyn Fn(usize, usize) -> usize| {
        for a in 0..n {
            let mut from = 0;
            for b in 0..=m {
                if b < m && mask[at(a, b)] == 1 {
                    continue;
                }
                if b - from >= least {
                    out.extend((from..b).map(|b| at(a, b)));
                }
                from = b + 1;
            }
        }
    };
    runs(h, w, long[0], &|y, x| y * w + x);
    runs(w, h, long[1], &|x, y| y * w + x);
    out.into_iter().for_each(|i| mask[i] = 0);
}

/// The marker a point is on, of those the model is at least this sure of.
fn marker_at(seen: &[SeenMarker], p: [f64; 2], sure: f64) -> Option<&SeenMarker> {
    seen.iter().filter(|m| m.score >= sure).find(|m| v8::hypot(&[p[0] - m.x, p[1] - m.y]) <= (m.width / 2.0).max(4.0))
}
