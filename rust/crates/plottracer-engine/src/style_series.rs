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
        // the longest first: a piece alongside what the entry already has is not more of the same line
        let mut mine: Vec<usize> = given.iter().enumerate().filter(|(_, g)| **g == Some(e)).map(|(i, _)| i).collect();
        js::sort_by(&mut mine, |&a, &b| (lines[b].x_max - lines[b].x_min) - (lines[a].x_max - lines[a].x_min));
        let mut kept: Vec<usize> = Vec::new();
        for i in mine {
            let l = &lines[i];
            let alongside = kept.iter().any(|&k| js::min(l.x_max, lines[k].x_max) - js::max(l.x_min, lines[k].x_min) > END_TO_END);
            if alongside {
                left.push(LeftLine::Overlaps { line: i, entry: e });
            } else {
                kept.push(i);
            }
        }
        js::sort_by(&mut kept, |&a, &b| lines[a].x_min - lines[b].x_min);
        per_entry[e] = kept;
    }
    js::sort_by(&mut left, |a, b| a.line() as f64 - b.line() as f64);
    let empty = (0..per_entry.len()).filter(|&e| per_entry[e].is_empty() && !same_style_as.iter().any(|x| x.0 == e)).collect();
    Some(StyleSeriesPlan { per_entry, left, empty, same_style_as })
}
