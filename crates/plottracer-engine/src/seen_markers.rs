//! Which markers make each legend entry's series where the entries share one ink, from the markers a model sees. The
//! sibling of `marker_series`, which measures shapes and needs each marker to stand by itself: here a marker may be
//! on a line, on an error bar or half under another.

use plottracer_core::algorithms::find_lines::geom::js as v8;
use crate::marker_series::{Doubtful, MarkerSeriesPlan};
use plottracer_core::algorithms::color_filter::Rgb;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::algorithms::segment_fill::Point2D;
use serde::{Deserialize, Serialize};

pub const FAMILIES: usize = 11;
pub const FILLS: usize = 3;

/// A marker the model sees: its middle and width in the picture's pixels, and how likely it is each shape (circle,
/// square, triangle up and down, diamond, triangle left and right, plus, cross, star, asterisk) and each fill (full,
/// open, half or gray).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeenMarker {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub score: f64,
    pub shape: [f64; FAMILIES],
    pub fill: [f64; FILLS],
}

/// How sure the model must be of a marker in the plot, and of one in a legend's sample.
const SURE: f64 = 0.3;
const SURE_SAMPLE: f64 = 0.5;
/// Two samples this much alike are one marker.
const ALIKE: f64 = 0.5;
/// A marker whose second entry is this near its first is a place to check.
const DOUBT: f64 = 0.35;

fn apart(a: Rgb, b: Rgb) -> f64 {
    v8::hypot(&[a[0] - b[0], a[1] - b[1], a[2] - b[2]])
}

/// How unlike two markers are, 0 for the same: the chance that they are of one shape and of one fill, and their widths.
fn unlike(a: &SeenMarker, b: &SeenMarker) -> f64 {
    let same = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    -(same(&a.shape, &b.shape) + 0.02).ln() - 0.7 * (same(&a.fill, &b.fill) + 0.05).ln() + (a.width.max(1.0) / b.width.max(1.0)).ln().abs()
}

/// The marker's ink: of the pixels it covers, the one furthest from the paper.
fn ink_of(m: &SeenMarker, rgba: &[u8], width: usize, height: usize, paper: Rgb) -> Rgb {
    let r = m.width / 2.0;
    let side = |v: f64, n: usize| (v.max(0.0) as usize).min(n.saturating_sub(1));
    let mut best = (paper, -1.0);
    for y in side(m.y - r, height)..=side(m.y + r, height) {
        for x in side(m.x - r, width)..=side(m.x + r, width) {
            let i = (y * width + x) * 4;
            let c = [rgba[i] as f64, rgba[i + 1] as f64, rgba[i + 2] as f64];
            let d = apart(c, paper);
            if d > best.1 {
                best = (c, d);
            }
        }
    }
    best.0
}

/// Where the markers are looked for, and what the legend shows.
pub struct Shared<'a> {
    pub rgba: &'a [u8],
    pub width: usize,
    pub height: usize,
    pub paper: Rgb,
    pub region: IBox,
    /// What is no data: the legend and the masked areas.
    pub not_data: &'a [IBox],
    /// The ink the entries share, and those of the others in the legend.
    pub ink: Rgb,
    pub other_inks: &'a [Rgb],
    /// Each entry's sample in the legend.
    pub samples: &'a [Option<IBox>],
}

/// Each seen marker to the entry whose legend marker it is most like. None where the legend does not show a marker of
/// its own for every entry: then its lines are not told apart by markers.
pub fn share_seen_markers(seen: &[SeenMarker], s: &Shared) -> Option<MarkerSeriesPlan> {
    let within = |m: &SeenMarker, b: &IBox, by: f64| m.x >= b.x0 - by && m.x <= b.x1 + by && m.y >= b.y0 - by && m.y <= b.y1 + by;
    let samples: Vec<&SeenMarker> = s
        .samples
        .iter()
        .map(|b| {
            let b = b.as_ref()?;
            seen.iter().filter(|m| m.score >= SURE_SAMPLE && within(m, b, 3.0)).max_by(|a, b| a.score.total_cmp(&b.score))
        })
        .collect::<Option<_>>()?;
    let alike = |i: usize, j: usize| {
        let (a, b) = (samples[i], samples[j]);
        let own = (unlike(a, a) + unlike(b, b)) / 2.0;
        unlike(a, b) - own < ALIKE
    };
    if samples.len() < 2 || (0..samples.len()).any(|i| (0..i).any(|j| alike(i, j))) {
        return None;
    }
    let mut per_entry = vec![Vec::new(); samples.len()];
    let mut near: Vec<Vec<(f64, usize, Point2D)>> = vec![Vec::new(); samples.len()];
    for m in seen.iter().filter(|m| m.score >= SURE && within(m, &s.region, m.width / 2.0) && !s.not_data.iter().any(|b| within(m, b, 0.0))) {
        let ink = ink_of(m, s.rgba, s.width, s.height, s.paper);
        let far = apart(ink, s.ink);
        if s.other_inks.iter().any(|&o| apart(ink, o) < far) {
            continue;
        }
        let mut order: Vec<(f64, usize)> = samples.iter().enumerate().map(|(e, t)| (unlike(m, t), e)).collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        let at = Point2D { x: m.x, y: m.y };
        per_entry[order[0].1].push(at);
        let gap = order[1].0 - order[0].0;
        if gap < DOUBT {
            near[order[0].1].push((gap, order[1].1, at));
        }
    }
    for p in &mut per_entry {
        p.sort_by(|a: &Point2D, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    }
    let doubtful = near
        .iter()
        .enumerate()
        .filter_map(|(entry, n)| n.iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|&(_, like, at)| Doubtful { entry, count: n.len(), like, at }))
        .collect();
    let empty = (0..per_entry.len()).filter(|&e| per_entry[e].is_empty()).collect();
    Some(MarkerSeriesPlan { told: true, per_entry, doubtful, empty, unmeasured: Vec::new(), same_marker_as: Vec::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 200;

    fn seen(x: f64, y: f64, shape: usize, fill: usize) -> SeenMarker {
        let (mut s, mut f) = ([0.01; FAMILIES], [0.05; FILLS]);
        s[shape] = 0.9;
        f[fill] = 0.9;
        SeenMarker { x, y, width: 8.0, score: 0.9, shape: s, fill: f }
    }

    /// Black everywhere but in the right third, which is red.
    fn plan(markers: &[SeenMarker], samples: &[Option<IBox>]) -> Option<MarkerSeriesPlan> {
        let rgba: Vec<u8> = (0..W * W).flat_map(|i| if i % W < 134 { [0, 0, 0, 255] } else { [220, 0, 0, 255] }).collect();
        share_seen_markers(markers, &Shared {
            rgba: &rgba, width: W, height: W, paper: [255.0; 3], region: IBox { x0: 0.0, y0: 50.0, x1: 200.0, y1: 200.0 },
            not_data: &[IBox { x0: 0.0, y0: 180.0, x1: 200.0, y1: 200.0 }], ink: [0.0; 3], other_inks: &[[220.0, 0.0, 0.0]], samples,
        })
    }

    fn at(y: f64) -> Option<IBox> {
        Some(IBox { x0: 5.0, y0: y - 5.0, x1: 25.0, y1: y + 5.0 })
    }

    fn xs(p: &MarkerSeriesPlan, e: usize) -> Vec<f64> {
        p.per_entry[e].iter().map(|p| p.x).collect()
    }

    #[test]
    fn each_marker_goes_to_the_entry_whose_sample_it_is_like_in_shape_and_in_fill() {
        let legend = [seen(15.0, 10.0, 0, 0), seen(15.0, 25.0, 0, 1), seen(15.0, 40.0, 1, 0)];
        let plot = [seen(90.0, 100.0, 0, 0), seen(40.0, 100.0, 0, 0), seen(60.0, 90.0, 0, 1), seen(70.0, 80.0, 1, 0)];
        let p = plan(&[&legend[..], &plot].concat(), &[at(10.0), at(25.0), at(40.0)]).unwrap();
        assert_eq!((xs(&p, 0), xs(&p, 1), xs(&p, 2)), (vec![40.0, 90.0], vec![60.0], vec![70.0]));
        assert!(p.doubtful.is_empty());
    }

    #[test]
    fn an_entry_whose_sample_shows_no_marker_leaves_the_lines_to_be_read_as_lines() {
        let all = [seen(15.0, 10.0, 0, 0), seen(90.0, 100.0, 0, 0)];
        assert_eq!(plan(&all, &[at(10.0), at(25.0)]), None);
        assert_eq!(plan(&all, &[at(10.0), None]), None);
    }

    #[test]
    fn two_entries_with_one_marker_are_not_told_apart_by_it() {
        assert_eq!(plan(&[seen(15.0, 10.0, 2, 0), seen(15.0, 25.0, 2, 0), seen(90.0, 100.0, 2, 0)], &[at(10.0), at(25.0)]), None);
    }

    #[test]
    fn what_is_outside_the_plot_masked_or_of_another_ink_is_no_point() {
        let legend = [seen(15.0, 10.0, 0, 0), seen(15.0, 25.0, 1, 0)];
        let not = [seen(90.0, 20.0, 0, 0), seen(90.0, 190.0, 0, 0), seen(170.0, 100.0, 0, 0)];
        let p = plan(&[&legend[..], &not, &[seen(50.0, 100.0, 1, 0)]].concat(), &[at(10.0), at(25.0)]).unwrap();
        assert_eq!((xs(&p, 0), xs(&p, 1)), (vec![], vec![50.0]));
        assert_eq!(p.empty, [0]);
    }

    #[test]
    fn a_marker_as_like_one_sample_as_another_is_a_place_to_check() {
        let mut torn = seen(90.0, 100.0, 0, 0);
        (torn.shape[0], torn.shape[1]) = (0.46, 0.45);
        let p = plan(&[seen(15.0, 10.0, 0, 0), seen(15.0, 25.0, 1, 0), torn], &[at(10.0), at(25.0)]).unwrap();
        assert_eq!(p.doubtful, [Doubtful { entry: 0, count: 1, like: 1, at: Point2D { x: 90.0, y: 100.0 } }]);
    }
}
