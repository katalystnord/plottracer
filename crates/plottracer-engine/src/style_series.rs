//! Rust port of `engine/styleSeries.ts`: which found lines make each legend entry's series, where the entries
//! share one ink.
//!
//! Lines go to entries by style (`assign_styles`); an entry's lines are then its series, joined end to end in order
//! along x. Two that run alongside each other are not one line in pieces: the longer is the entry's and the other
//! is left as a place to check.

use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::algorithms::line_style::{assign_styles, styles_distinct_default, LineStyle};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StyledLine {
    pub style: LineStyle,
    /// Its extent along x, image px.
    pub x_min: f64,
    pub x_max: f64,
}

/// Why a line was given to no entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftLine {
    /// No entry has its style.
    Unmatched { line: usize },
    /// It runs alongside `entry`'s line.
    Overlaps { line: usize, entry: usize },
}

impl LeftLine {
    pub fn line(&self) -> usize {
        match *self {
            LeftLine::Unmatched { line } | LeftLine::Overlaps { line, .. } => line,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StyleSeriesPlan {
    /// Per entry, its lines in order along x: the first is the series, the rest are joined onto it.
    pub per_entry: Vec<Vec<usize>>,
    /// Lines given to no entry, in line order.
    pub left: Vec<LeftLine>,
    /// Entries no line has the style of.
    pub empty: Vec<usize>,
    /// (entry, as): entries whose sample has the style of an earlier entry's, so what has that style is the
    /// earlier entry's.
    pub same_style_as: Vec<(usize, usize)>,
}

/// How far two pieces of one line may overlap along x where they meet, px: a join is end to end.
const END_TO_END: f64 = 4.0;

/// The pieces that make one line, in order along x, and those running alongside it. The longest first: a piece
/// alongside what there is already is not more of the same line.
fn end_to_end(extents: &[(f64, f64)], mut mine: Vec<usize>) -> (Vec<usize>, Vec<usize>) {
    js::sort_by(&mut mine, |&a, &b| (extents[b].1 - extents[b].0) - (extents[a].1 - extents[a].0));
    let (mut kept, mut alongside): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    for i in mine {
        let (x0, x1) = extents[i];
        let beside = kept.iter().any(|&k| js::min(x1, extents[k].1) - js::max(x0, extents[k].0) > END_TO_END);
        if beside { alongside.push(i) } else { kept.push(i) }
    }
    js::sort_by(&mut kept, |&a, &b| extents[a].0 - extents[b].0);
    (kept, alongside)
}

/// A piece at the end of a line this many times as long can be of something else.
const SPECK: f64 = 10.0;

/// The pieces, by their two ends, of the one line a legend entry with an ink of its own names, in order along x. A
/// piece that stands upright is none: in a gap of the line it is an error bar or a rule in the same ink. Nor is one
/// the line would leave its way for further, up and down, than the piece is long: that is of something else in this
/// ink; a speck at either end is that where it is further off than it is long. New in the Rust app.
pub fn pieces_of_one_line(pieces: &[[[f64; 2]; 2]]) -> Vec<usize> {
    let ends: Vec<[[f64; 2]; 2]> = pieces.iter().map(|&[a, b]| if a[0] <= b[0] { [a, b] } else { [b, a] }).collect();
    let extents: Vec<(f64, f64)> = ends.iter().map(|[a, b]| (a[0], b[0])).collect();
    let (mut line, _) = end_to_end(&extents, (0..ends.len()).filter(|&i| extents[i].1 - extents[i].0 > END_TO_END).collect());
    let step = |i: usize, j: usize| (ends[j][0][1] - ends[i][1][1]).abs();
    let detour = |w: &[usize]| step(w[0], w[1]) + step(w[1], w[2]) - step(w[0], w[2]) - (extents[w[1]].1 - extents[w[1]].0);
    loop {
        let worst = line.windows(3).enumerate().map(|(k, w)| (detour(w), k + 1)).filter(|d| d.0 > 0.0).max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, k)) = worst {
            line.remove(k);
            continue;
        }
        // and one at either end is none that is further from the line than it is long
        let long = |i: usize| (extents[i].1 - extents[i].0).hypot(ends[i][1][1] - ends[i][0][1]);
        let n = line.len();
        let far = [(0, 1), (n.wrapping_sub(1), n.wrapping_sub(2))].into_iter().filter(|_| n >= 2).find(|&(e, next)| {
            let i = line[e];
            long(i) * SPECK < extents[line[n - 1]].1 - extents[line[0]].0 && step(line[e.min(next)], line[e.max(next)]) > long(i)
        });
        let Some((e, _)) = far else { return line };
        line.remove(e);
    }
}

/// The plan, or None when fewer than two styles can be told apart among the entries (then the read is by color
/// alone, as before). An entry with the style of an earlier one takes no part, and the plan says whose it shares.
pub fn plan_style_series(lines: &[StyledLine], entries: &[Option<LineStyle>]) -> Option<StyleSeriesPlan> {
    let mut same_style_as: Vec<(usize, usize)> = Vec::new();
    let mut distinct: Vec<Option<LineStyle>> = Vec::with_capacity(entries.len());
    for (e, st) in entries.iter().enumerate() {
        let Some(st) = st else {
            distinct.push(None);
            continue;
        };
        let as_ = entries.iter().enumerate().position(|(k, o)| {
            k < e && o.is_some() && !same_style_as.iter().any(|x| x.0 == k) && !styles_distinct_default(&[o.unwrap(), *st])
        });
        match as_ {
            None => distinct.push(Some(*st)),
            Some(a) => {
                same_style_as.push((e, a));
                distinct.push(None);
            }
        }
    }
    if distinct.iter().filter(|e| e.is_some()).count() < 2 {
        return None;
    }
    let styles: Vec<LineStyle> = lines.iter().map(|l| l.style).collect();
    let given = assign_styles(&styles, &distinct);
    let mut per_entry: Vec<Vec<usize>> = vec![Vec::new(); entries.len()];
    let mut left: Vec<LeftLine> = given.iter().enumerate().filter(|(_, g)| g.is_none()).map(|(i, _)| LeftLine::Unmatched { line: i }).collect();
    for e in 0..entries.len() {
        let mine: Vec<usize> = given.iter().enumerate().filter(|(_, g)| **g == Some(e)).map(|(i, _)| i).collect();
        let extents: Vec<(f64, f64)> = lines.iter().map(|l| (l.x_min, l.x_max)).collect();
        let (kept, alongside) = end_to_end(&extents, mine);
        left.extend(alongside.into_iter().map(|line| LeftLine::Overlaps { line, entry: e }));
        per_entry[e] = kept;
    }
    js::sort_by(&mut left, |a, b| a.line() as f64 - b.line() as f64);
    let empty = (0..per_entry.len()).filter(|&e| per_entry[e].is_empty() && !same_style_as.iter().any(|x| x.0 == e)).collect();
    Some(StyleSeriesPlan { per_entry, left, empty, same_style_as })
}
