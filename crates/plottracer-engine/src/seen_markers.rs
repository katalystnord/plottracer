//! Which markers make each legend entry's series where the entries share one ink, from the markers a model sees. The
//! sibling of `marker_series`, which measures shapes and needs each marker to stand by itself: here a marker may be
//! on a line, on an error bar or half under another.

use plottracer_core::algorithms::find_lines::geom::js as v8;
use plottracer_core::model::math_functions::js;
use crate::marker_series::{Doubtful, MarkerSeriesPlan};
use plottracer_core::algorithms::color_filter::Rgb;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::algorithms::line_style::{ink_test, is_ink};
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
/// A marker this far from its nearest entry's is of another shape, or of another fill and half as wide.
const UNLIKE: f64 = 1.5;

fn apart(a: Rgb, b: Rgb) -> f64 {
    v8::hypot(&[a[0] - b[0], a[1] - b[1], a[2] - b[2]])
}

/// How unlike two markers are, 0 for the same: the chance that they are of one shape and of one fill, and their widths.
fn unlike(a: &SeenMarker, b: &SeenMarker) -> f64 {
    let same = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    -(same(&a.shape, &b.shape) + 0.02).ln() - 0.7 * (same(&a.fill, &b.fill) + 0.05).ln() + (a.width.max(1.0) / b.width.max(1.0)).ln().abs()
}

/// A pixel nearer the paper than this is paper.
const PAPER: f64 = 40.0;

/// The marker's own ink: the commonest color in its middle, or of all it covers where its middle is empty. A line or an
/// error bar through it covers less of it than its own ink does. None where there is nothing but paper.
fn ink_of(m: &SeenMarker, rgba: &[u8], width: usize, height: usize, paper: Rgb) -> Option<Rgb> {
    let r = (m.width / 2.0).max(1.0);
    let at = |x: i64, y: i64| -> Option<Rgb> {
        if x < 0 || y < 0 || x >= width as i64 || y >= height as i64 {
            return None;
        }
        let i = (y as usize * width + x as usize) * 4;
        Some([rgba[i] as f64, rgba[i + 1] as f64, rgba[i + 2] as f64])
    };
    let commonest = |of: f64| -> (Option<Rgb>, f64) {
        let mut found: Vec<(Rgb, usize)> = Vec::new();
        let (mut all, mut inked) = (0, 0);
        // the pixels whose middles are in it
        let side = |v: f64| (v - of - 0.5).ceil() as i64..=(v + of - 0.5).floor() as i64;
        for y in side(m.y) {
            for x in side(m.x) {
                let Some(c) = at(x, y) else { continue };
                all += 1;
                let d = apart(c, paper);
                if d < PAPER {
                    continue;
                }
                inked += 1;
                // where a stroke fades into the paper it has a mixed color: between the stroke's own and a lighter one
                let from_paper = |i: i64, j: i64| at(x + i, y + j).map_or(0.0, |o| apart(o, paper));
                if (-1..=1).any(|i| (-1..=1).any(|j| from_paper(i, j) > d + 25.0 && from_paper(-i, -j) < d - 25.0)) {
                    continue;
                }
                match found.iter_mut().find(|f| apart(f.0, c) < PAPER) {
                    Some(f) => f.1 += 1,
                    None => found.push((c, 1)),
                }
            }
        }
        // of two as common, the one met first
        (found.iter().rev().max_by_key(|f| f.1).map(|f| f.0), inked as f64 / f64::max(all as f64, 1.0))
    };
    let (middle, full) = commonest(0.5 * r);
    middle.filter(|_| full > 0.6).or_else(|| commonest(r).0)
}

/// Whether a color is the ink with paper mixed in, as small and thin marks are printed.
fn is_paler(c: Rgb, ink: Rgb, paper: Rgb) -> bool {
    let along = |c: Rgb| (0..3).map(|i| (c[i] - paper[i]) * (ink[i] - paper[i])).sum::<f64>();
    let much = (along(c) / along(ink).max(1.0)).clamp(0.0, 1.0);
    let mixed: Rgb = std::array::from_fn(|i| paper[i] + much * (ink[i] - paper[i]));
    apart(c, mixed) < PAPER
}

/// Whether one of the two is the other with paper mixed in.
fn is_shade(a: Rgb, b: Rgb, paper: Rgb) -> bool {
    is_paler(a, b, paper) || is_paler(b, a, paper)
}

/// Whether the marker is all stroke: open, or a plus, a cross, a star or an asterisk. How dark a stroke prints depends
/// on where it falls between the pixels, so its shade says little.
fn is_stroke(m: &SeenMarker) -> bool {
    m.fill[1] > 0.5 || m.shape[7..].iter().sum::<f64>() > 0.5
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
    /// The samples of the others, as `other_inks`; or none.
    pub other_samples: &'a [Option<IBox>],
}

/// Each seen marker to the entry whose legend marker it is most like. None where the legend does not show a marker of
/// its own for every entry: then its lines are not told apart by markers.
pub fn share_seen_markers(seen: &[SeenMarker], s: &Shared) -> Option<MarkerSeriesPlan> {
    let within = |m: &SeenMarker, b: &IBox, by: f64| m.x >= b.x0 - by && m.x <= b.x1 + by && m.y >= b.y0 - by && m.y <= b.y1 + by;
    let shown = |b: &Option<IBox>| {
        let b = b.as_ref()?;
        seen.iter().filter(|m| m.score >= SURE_SAMPLE && within(m, b, 3.0)).max_by(|a, b| a.score.total_cmp(&b.score))
    };
    let samples: Vec<&SeenMarker> = s.samples.iter().map(shown).collect::<Option<_>>()?;
    let others: Vec<(Rgb, Option<&SeenMarker>)> = s.other_inks.iter().enumerate().map(|(i, &o)| (o, s.other_samples.get(i).and_then(shown))).collect();
    let alike = |i: usize, j: usize| {
        let (a, b) = (samples[i], samples[j]);
        let own = (unlike(a, a) + unlike(b, b)) / 2.0;
        unlike(a, b) - own < ALIKE
    };
    if samples.len() < 2 || (0..samples.len()).any(|i| (0..i).any(|j| alike(i, j))) {
        return None;
    }
    // the ink as the legend's own markers are printed
    let own: Vec<Rgb> = samples.iter().filter_map(|t| ink_of(t, s.rgba, s.width, s.height, s.paper)).chain([s.ink]).collect();
    let is_of = |ink: Rgb, o: Rgb, m: &SeenMarker| is_ink(ink, o, s.paper) || is_paler(ink, o, s.paper) || (is_stroke(m) && is_paler(o, ink, s.paper));
    // in a color the legend has nowhere, by the entry they look like
    let mut foreign: Vec<Vec<(f64, Point2D)>> = vec![Vec::new(); samples.len()];
    let mut per_entry = vec![Vec::new(); samples.len()];
    let mut strange: Vec<Vec<(f64, Point2D)>> = vec![Vec::new(); samples.len()];
    let mut near: Vec<Vec<(f64, usize, Point2D)>> = vec![Vec::new(); samples.len()];
    for m in seen.iter().filter(|m| m.score >= SURE && within(m, &s.region, m.width / 2.0) && !s.not_data.iter().any(|b| within(m, b, 0.0))) {
        let Some(ink) = ink_of(m, s.rgba, s.width, s.height, s.paper) else { continue };
        let mut order: Vec<(f64, usize)> = samples.iter().enumerate().map(|(e, t)| (unlike(m, t), e)).collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (first, entry) = order[0];
        let at = Point2D { x: m.x, y: m.y };
        let unlike_it = first - (unlike(m, m) + unlike(samples[entry], samples[entry])) / 2.0;
        let far = own.iter().map(|&o| apart(ink, o)).fold(f64::MAX, f64::min);
        let anothers = |&(o, sample): &(Rgb, Option<&SeenMarker>)| {
            // two shades of one ink: a stroke is the one's it looks like, where it looks more like one of them
            let looks = sample.filter(|_| is_stroke(m) && is_shade(o, s.ink, s.paper)).map(|t| first - unlike(m, t)).filter(|d| d.abs() > DOUBT);
            looks.map_or(apart(ink, o) < far, |d| d > 0.0)
        };
        if !own.iter().any(|&o| is_of(ink, o, m)) {
            if unlike_it <= UNLIKE && !s.other_inks.iter().any(|&o| is_of(ink, o, m)) {
                foreign[entry].push((unlike_it, at));
            }
            continue;
        }
        if others.iter().any(anothers) {
            continue;
        }
        per_entry[entry].push(at);
        if unlike_it > UNLIKE {
            strange[entry].push((unlike_it, at));
        }
        let gap = order[1].0 - order[0].0;
        if gap < DOUBT {
            near[order[0].1].push((gap, order[1].1, at));
        }
    }
    // a legend printed in one color, for markers in several: an entry with next to nothing in its own takes what has its
    // shape
    for (e, p) in per_entry.iter_mut().enumerate() {
        if 4 * p.len() < foreign[e].len() {
            p.extend(foreign[e].iter().map(|f| f.1));
            strange[e].append(&mut foreign[e]);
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
    let unlike_any = strange.iter().enumerate().filter_map(|(e, n)| n.iter().max_by(|a, b| a.0.total_cmp(&b.0)).map(|&(_, at)| (e, n.len(), at))).collect();
    let empty = (0..per_entry.len()).filter(|&e| per_entry[e].is_empty()).collect();
    Some(MarkerSeriesPlan { told: true, per_entry, doubtful, empty, unmeasured: Vec::new(), same_marker_as: Vec::new(), unlike_any })
}

/// Fewer markers than this on each line, all taken together, and they are not what the lines were drawn from.
const FEW: usize = 2;

/// Whether the markers are too few to stand for lines: a few seen of many leave most of each line unread. `s` as for
/// [`share_seen_markers`]. The markers of all entries together have to go most of the way the ink goes.
pub fn too_few_for_lines(plan: &MarkerSeriesPlan, s: &Shared) -> bool {
    let given: Vec<&Vec<Point2D>> = plan.per_entry.iter().filter(|p| !p.is_empty()).collect();
    if given.iter().map(|p| p.len()).sum::<usize>() < FEW * given.len().max(1) {
        return true;
    }
    let ink = ink_test(s.rgba, s.width, s.height, s.ink, s.paper);
    let r = &s.region;
    // the frame and its ticks stand along the edges
    let (mx, my) = (0.03 * (r.x1 - r.x0), 0.03 * (r.y1 - r.y0));
    let inked = |x: usize| {
        let x = x as f64;
        (js::round(r.y0 + my).max(0.0) as usize..(r.y1 - my).max(0.0) as usize).any(|y| ink(x, y as f64) && !s.not_data.iter().any(|b| x >= b.x0 && x <= b.x1 && y as f64 >= b.y0 && y as f64 <= b.y1))
    };
    let columns: Vec<usize> = (js::round(r.x0 + mx).max(0.0) as usize..(r.x1 - mx).max(0.0) as usize).filter(|&x| inked(x)).collect();
    let (Some(a), Some(b)) = (columns.first(), columns.last()) else { return false };
    let xs = || given.iter().flat_map(|p| p.iter()).map(|p| p.x);
    xs().fold(f64::MIN, f64::max) - xs().fold(f64::MAX, f64::min) < 0.5 * (b - a) as f64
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
            not_data: &[IBox { x0: 0.0, y0: 180.0, x1: 200.0, y1: 200.0 }], ink: [0.0; 3], other_inks: &[[220.0, 0.0, 0.0]], samples, other_samples: &[],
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

    /// Paper, with what `draw` puts on it: x0, y0, x1, y1 and a color.
    fn drawn(what: &[(usize, usize, usize, usize, [u8; 3])]) -> Vec<u8> {
        let mut px = vec![255u8; W * W * 4];
        for &(x0, y0, x1, y1, c) in what {
            for y in y0..y1 {
                for x in x0..x1 {
                    px[(y * W + x) * 4..][..3].copy_from_slice(&c);
                }
            }
        }
        px
    }

    fn plan_on<'a>(rgba: &'a [u8], markers: &[SeenMarker], other_inks: &'a [Rgb], samples: &'a [Option<IBox>]) -> (MarkerSeriesPlan, bool) {
        let s = Shared { rgba, width: W, height: W, paper: [255.0; 3], region: IBox { x0: 0.0, y0: 50.0, x1: 200.0, y1: 200.0 }, not_data: &[], ink: [0.0; 3], other_inks, samples, other_samples: &[] };
        let p = share_seen_markers(markers, &s).unwrap();
        let few = too_few_for_lines(&p, &s);
        (p, few)
    }

    const RED: [u8; 3] = [220, 0, 0];

    #[test]
    fn a_marker_of_a_color_no_entry_has_is_no_point() {
        let all = [seen(15.0, 10.0, 0, 0), seen(15.0, 25.0, 1, 0), seen(60.0, 100.0, 0, 0), seen(90.0, 100.0, 0, 0)];
        let px = drawn(&[(56, 96, 64, 104, [0; 3]), (86, 96, 94, 104, RED)]);
        assert_eq!(xs(&plan_on(&px, &all, &[], &[at(10.0), at(25.0)]).0, 0), [60.0]);
    }

    #[test]
    fn a_red_marker_with_a_black_error_bar_is_not_the_black_series() {
        let all = [seen(15.0, 10.0, 0, 0), seen(15.0, 25.0, 1, 0), seen(60.0, 100.0, 0, 0), seen(90.0, 100.0, 0, 0), seen(120.0, 100.0, 0, 1)];
        let bar = |x: usize| (x, 80, x + 2, 120, [0; 3]);
        // the second open: a ring, with nothing in it but the bar
        let px = drawn(&[(56, 96, 64, 104, [0; 3]), (86, 96, 94, 104, RED), bar(89), (116, 96, 124, 104, RED), (118, 98, 122, 102, [255; 3]), bar(119)]);
        assert_eq!(xs(&plan_on(&px, &all, &[[220.0, 0.0, 0.0]], &[at(10.0), at(25.0)]).0, 0), [60.0]);
    }

    #[test]
    fn a_small_marker_printed_pale_is_still_its_ink() {
        let all = [seen(15.0, 10.0, 0, 0), seen(15.0, 25.0, 1, 0), seen(60.0, 100.0, 0, 1), seen(90.0, 100.0, 0, 1)];
        let px = drawn(&[(56, 96, 64, 104, [150; 3]), (58, 98, 62, 102, [255; 3]), (86, 96, 94, 104, [230, 120, 120]), (88, 98, 92, 102, [255; 3])]);
        assert_eq!(xs(&plan_on(&px, &all, &[], &[at(10.0), at(25.0)]).0, 0), [60.0]);
        // where the legend has a gray, it is that one's
        assert!(!xs(&plan_on(&px, &all, &[[150.0; 3]], &[at(10.0), at(25.0)]).0, 0).contains(&60.0));
    }

    #[test]
    fn an_open_marker_printed_darker_than_the_legends_is_told_by_its_shape() {
        // the legend: gray open circle, gray open square; black full circle, black full square
        let legend = [seen(15.0, 10.0, 0, 1), seen(15.0, 25.0, 1, 1), seen(115.0, 10.0, 0, 0), seen(115.0, 25.0, 1, 0)];
        let all: Vec<SeenMarker> = legend.into_iter().chain([seen(60.0, 100.0, 0, 1), seen(90.0, 100.0, 0, 0)]).collect();
        let px = drawn(&[(56, 96, 64, 104, [40; 3]), (58, 98, 62, 102, [255; 3]), (86, 96, 94, 104, [0; 3])]);
        let (gray, black) = ([at(10.0), at(25.0)], [10.0, 25.0].map(|y| Some(IBox { x0: 105.0, y0: y - 5.0, x1: 125.0, y1: y + 5.0 })));
        let of = |ink: f64, samples: &[Option<IBox>], other: f64, other_samples: &[Option<IBox>]| {
            let s = Shared { rgba: &px, width: W, height: W, paper: [255.0; 3], region: IBox { x0: 0.0, y0: 50.0, x1: 200.0, y1: 200.0 }, not_data: &[], ink: [ink; 3], other_inks: &[[other; 3]; 2], samples, other_samples };
            xs(&share_seen_markers(&all, &s).unwrap(), 0)
        };
        assert_eq!(of(125.0, &gray, 0.0, &black), [60.0]);
        assert_eq!(of(0.0, &black, 125.0, &gray), [90.0]);
    }

    #[test]
    fn markers_in_color_for_a_legend_in_black_are_read_and_are_places_to_check() {
        let all = [seen(15.0, 10.0, 0, 1), seen(15.0, 25.0, 7, 0), seen(60.0, 100.0, 0, 1), seen(90.0, 100.0, 7, 0), seen(120.0, 100.0, 0, 1)];
        let px = drawn(&[(56, 96, 64, 104, RED), (58, 98, 62, 102, [255; 3]), (86, 96, 94, 104, [0; 3]), (116, 96, 124, 104, RED), (118, 98, 122, 102, [255; 3])]);
        let p = plan_on(&px, &all, &[], &[at(10.0), at(25.0)]).0;
        assert_eq!((xs(&p, 0), xs(&p, 1)), (vec![60.0, 120.0], vec![90.0]));
        assert_eq!(p.unlike_any.iter().map(|u| (u.0, u.1)).collect::<Vec<_>>(), [(0, 2)]);
        // where the legend has that color, they are that entry's
        assert!(xs(&plan_on(&px, &all, &[[220.0, 0.0, 0.0]], &[at(10.0), at(25.0)]).0, 0).is_empty());
    }

    #[test]
    fn a_gray_marker_crossed_by_a_black_line_stays_gray() {
        let all = [seen(15.0, 10.0, 0, 0), seen(15.0, 25.0, 1, 0), seen(60.0, 100.0, 0, 0)];
        let px = drawn(&[(56, 96, 64, 104, [128; 3]), (40, 99, 80, 101, [0; 3])]);
        let samples = [at(10.0), at(25.0)];
        let s = Shared { rgba: &px, width: W, height: W, paper: [255.0; 3], region: IBox { x0: 0.0, y0: 50.0, x1: 200.0, y1: 200.0 }, not_data: &[], ink: [128.0; 3], other_inks: &[[0.0; 3]], samples: &samples, other_samples: &[] };
        assert_eq!(xs(&share_seen_markers(&all, &s).unwrap(), 0), [60.0]);
    }

    #[test]
    fn a_shape_no_entry_has_is_a_place_to_check() {
        let all = [seen(15.0, 10.0, 0, 0), seen(15.0, 25.0, 1, 0), seen(60.0, 100.0, 0, 0), seen(90.0, 100.0, 9, 0)];
        let px = drawn(&[(56, 96, 64, 104, [0; 3]), (86, 96, 94, 104, [0; 3])]);
        let p = plan_on(&px, &all, &[], &[at(10.0), at(25.0)]).0;
        assert_eq!(p.unlike_any.iter().map(|u| (u.1, u.2.x)).collect::<Vec<_>>(), [(1, 90.0)]);
    }

    #[test]
    fn too_few_markers_seen_leaves_the_lines_to_the_line_reader() {
        let line = (20, 120, 190, 122, [0; 3]);
        let square = |x: usize| (x - 4, 116, x + 4, 126, [0; 3]);
        let legend = [seen(15.0, 10.0, 0, 0), seen(15.0, 25.0, 1, 0)];
        let few = |at_x: &[usize]| {
            let mut what = vec![line];
            what.extend(at_x.iter().map(|&x| square(x)));
            let all: Vec<SeenMarker> = legend.iter().cloned().chain(at_x.iter().map(|&x| seen(x as f64, 121.0, 0, 0))).collect();
            plan_on(&drawn(&what), &all, &[], &[at(10.0), at(25.0)]).1
        };
        assert!(few(&[100]), "one marker of a whole line");
        assert!(few(&[30, 45, 60, 75]), "all at its beginning");
        assert!(!few(&[30, 70, 110, 150]));
        assert!(!few(&[30, 150]), "a line of two points, both seen");
    }
}

/// So many markers of an ink, at least, before it is markers and no line.
const ENOUGH: usize = 3;
/// Smaller than this, px, they are the dots of a dotted line or of a grid.
const DOT: f64 = 3.0;
/// Fewer than `MANY` and smaller than `DASH`, px, can be a few dashes of a dashed line.
const MANY: usize = 5;
const DASH: f64 = 5.0;
/// Two markers' colors this far apart are two series' colors, not one's shades.
const OWN_COLOR: f64 = 60.0;
/// The part of them that stands free is larger than the part with ink leaving on two sides by this much, at least. A line
/// goes in and out of its markers; in a crowd they touch, mostly on one side.
const FREER: f64 = 0.1;
/// More of them than this evenly spaced in a row, close together, is a dotted line.
const IN_A_ROW: f64 = 0.5;

/// The markers in the plot and their inks, whichever ink that is.
fn in_the_plot<'a>(seen: &'a [SeenMarker], s: &Shared) -> Vec<(&'a SeenMarker, Rgb)> {
    let within = |m: &SeenMarker, b: &IBox, by: f64| m.x >= b.x0 - by && m.x <= b.x1 + by && m.y >= b.y0 - by && m.y <= b.y1 + by;
    seen.iter()
        .filter(|m| m.score >= SURE && within(m, &s.region, m.width / 2.0) && !s.not_data.iter().any(|b| within(m, b, 0.0)))
        .filter_map(|m| Some((m, ink_of(m, s.rgba, s.width, s.height, s.paper)?)))
        .collect()
}

/// Whether these are markers by themselves: no line goes through them, and they are no dots or dashes of one.
fn stand_free(mine: &[(&SeenMarker, Rgb)], s: &Shared) -> bool {
    let mut widths: Vec<f64> = mine.iter().map(|(m, _)| m.width).collect();
    widths.sort_by(f64::total_cmp);
    let part = |n: usize| n as f64 / mine.len() as f64;
    let ways: Vec<usize> = mine.iter().map(|(m, ink)| ways_out(m, *ink, s)).collect();
    let free = part(ways.iter().filter(|w| **w == 0).count()) - part(ways.iter().filter(|w| **w >= 2).count());
    widths[widths.len() / 2] >= if mine.len() < MANY { DASH } else { DOT } && free >= FREER && part(mine.iter().filter(|(m, _)| in_a_row(m, mine)).count()) <= IN_A_ROW
}

/// Whether the figure is a scatter plot, by all its markers together, whatever their inks. Of 95 published scatter plots
/// 68 are, and of 154 line charts with markers 6. New in 3.8.
pub fn a_scatter_plot(seen: &[SeenMarker], s: &Shared) -> bool {
    let all = in_the_plot(seen, s);
    all.len() >= MANY && stand_free(&all, s)
}

/// How much of `s.ink` lies in the markers seen of it, 0 to 1: nearly all of a series of markers, and little of a line.
pub fn share_in_markers(seen: &[SeenMarker], s: &Shared) -> f64 {
    let own: Vec<IBox> = in_the_plot(seen, s)
        .into_iter()
        .filter(|(_, ink)| is_ink(*ink, s.ink, s.paper) || is_paler(*ink, s.ink, s.paper))
        .map(|(m, _)| {
            let r = m.width / 2.0 + 2.0;
            IBox { x0: m.x - r, y0: m.y - r, x1: m.x + r, y1: m.y + r }
        })
        .collect();
    let holds = |b: &IBox, x: f64, y: f64| x >= b.x0 && x <= b.x1 && y >= b.y0 && y <= b.y1;
    let (mut all, mut inside) = (0usize, 0usize);
    // clear of the frame of the plot
    for y in (s.region.y0.max(0.0) as usize + 3)..(s.region.y1 as usize).min(s.height).saturating_sub(3) {
        for x in (s.region.x0.max(0.0) as usize + 3)..(s.region.x1 as usize).min(s.width).saturating_sub(3) {
            let i = (y * s.width + x) * 4;
            let (p, at) = ([0, 1, 2].map(|k| f64::from(s.rgba[i + k])), (x as f64, y as f64));
            if apart(p, s.ink) >= crate::auto_extract::SAME_INK || s.not_data.iter().any(|b| holds(b, at.0, at.1)) {
                continue;
            }
            all += 1;
            inside += usize::from(own.iter().any(|b| holds(b, at.0, at.1)));
        }
    }
    inside as f64 / all.max(1) as f64
}

/// The colors of a scatter plot's markers that are none of `known`, the most markers first, each with the box round its
/// markers: a color of one marker, or of a few close together, is no less a series. Nothing where it is no scatter plot.
/// New in 3.8.
pub fn marker_inks(seen: &[SeenMarker], s: &Shared, known: &[Rgb]) -> Vec<(Rgb, IBox)> {
    let mut found: Vec<(Rgb, IBox, usize)> = Vec::new();
    if !a_scatter_plot(seen, s) {
        return Vec::new();
    }
    for (m, ink) in in_the_plot(seen, s) {
        if known.iter().any(|&k| apart(ink, k) < OWN_COLOR) {
            continue;
        }
        let r = m.width / 2.0;
        let b = IBox { x0: m.x - r, y0: m.y - r, x1: m.x + r, y1: m.y + r };
        match found.iter_mut().find(|f| apart(ink, f.0) < OWN_COLOR) {
            Some(f) => {
                f.1 = IBox { x0: f.1.x0.min(b.x0), y0: f.1.y0.min(b.y0), x1: f.1.x1.max(b.x1), y1: f.1.y1.max(b.y1) };
                f.2 += 1;
            }
            None => found.push((ink, b, 1)),
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.2));
    found.into_iter().map(|f| (f.0, f.1)).collect()
}

/// The markers of `s.ink`, where they are no line's: a scatter plot's, whatever else is drawn in that ink. None where a line
/// goes through them, where they are the dots of one, and where there are too few to say; on a figure that is a scatter
/// plot one is enough, and a few with names set close to them are markers still. Where the whole figure `looks` like a
/// scatter plot, they are markers however they stand.
pub fn loose_markers(seen: &[SeenMarker], s: &Shared, scatter_plot: bool, looks: bool) -> Option<Vec<Point2D>> {
    let mine: Vec<(&SeenMarker, Rgb)> = in_the_plot(seen, s)
        .into_iter()
        .filter(|(_, ink)| is_ink(*ink, s.ink, s.paper) || is_paler(*ink, s.ink, s.paper))
        .filter(|(_, ink)| !s.other_inks.iter().any(|&o| apart(*ink, o) < apart(*ink, s.ink)))
        .collect();
    let few = scatter_plot && (1..if looks { usize::MAX } else { MANY }).contains(&mine.len());
    if !few && (mine.len() < ENOUGH || !stand_free(&mine, s)) {
        return None;
    }
    let mut at: Vec<Point2D> = mine.iter().map(|(m, _)| Point2D { x: m.x, y: m.y }).collect();
    at.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    Some(at)
}

/// Whether the markers seen are too few to say anything about as many places read by their color: on some figures nearly none
/// is seen, and what was read stands.
pub fn hardly_seen(places: usize, seen: &[SeenMarker], s: &Shared) -> bool {
    let n = in_the_plot(seen, s).len();
    n < MANY && n * 4 < places
}

/// A mark is one of the markers where it is like the usual one of them by this much of what they are like it themselves.
const LIKE_THEM: f64 = 0.55;

/// Of these places, read by the color `s.ink`, the ones where a marker may be: one is seen there, or what is
/// drawn there has the shape of the markers seen, of that ink or, where none is, of any. A letter has not.
/// Second, how many of them stand on a marker that is another ink's.
pub fn may_be_markers(places: &[Point2D], seen: &[SeenMarker], s: &Shared) -> (Vec<bool>, usize) {
    let all = in_the_plot(seen, s);
    let (own, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|(_, ink)| is_ink(*ink, s.ink, s.paper) || is_paler(*ink, s.ink, s.paper));
    let of = if own.is_empty() { &others } else { &own };
    if of.is_empty() {
        return (vec![true; places.len()], 0);
    }
    let mut widths: Vec<f64> = of.iter().map(|(m, _)| m.width).collect();
    widths.sort_by(f64::total_cmp);
    let half = (widths[widths.len() / 2] / 2.0 + 1.0).max(2.0).round() as i64;
    // what is drawn round a place in an ink, 1 or 0 a pixel
    let drawn = |x: i64, y: i64, ink: Rgb| -> Vec<f64> {
        let at = |x: i64, y: i64| {
            if x < 0 || y < 0 || x >= s.width as i64 || y >= s.height as i64 {
                return 0.0;
            }
            let i = (y as usize * s.width + x as usize) * 4;
            f64::from(u8::from(is_ink([s.rgba[i] as f64, s.rgba[i + 1] as f64, s.rgba[i + 2] as f64], ink, s.paper)))
        };
        (y - half..=y + half).flat_map(|y| (x - half..=x + half).map(move |x| (x, y))).map(|(x, y)| at(x, y)).collect()
    };
    let mut usual = vec![0.0; ((2 * half + 1) * (2 * half + 1)) as usize];
    for (m, ink) in of {
        usual.iter_mut().zip(drawn(m.x.round() as i64, m.y.round() as i64, *ink)).for_each(|(u, d)| *u += d / of.len() as f64);
    }
    // a place is known to a pixel
    let like = |x: f64, y: f64, ink: Rgb| {
        let (x, y) = (x.round() as i64, y.round() as i64);
        (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (x + dx, y + dy))).map(|(x, y)| correlation(&drawn(x, y, ink), &usual)).fold(0.0, f64::max)
    };
    let mut themselves: Vec<f64> = of.iter().map(|(m, ink)| like(m.x, m.y, *ink)).collect();
    themselves.sort_by(f64::total_cmp);
    let enough = LIKE_THEM * themselves[themselves.len() / 2];
    let on = |p: &Point2D, of: &[(&SeenMarker, Rgb)]| of.iter().any(|(m, _)| js::hypot(m.x - p.x, m.y - p.y) <= (m.width / 2.0).max(5.0));
    let may = places.iter().map(|p| on(p, &own) || like(p.x, p.y, s.ink) >= enough).collect();
    (may, places.iter().filter(|p| !on(p, &own) && on(p, &others)).count())
}

/// How far two pictures of one size go up and down together: 1 for the same, 0 for unlike ones or an empty one.
fn correlation(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len() as f64;
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        ab += (x - ma) * (y - mb);
        aa += (x - ma) * (x - ma);
        bb += (y - mb) * (y - mb);
    }
    if aa * bb > 0.0 { ab / (aa * bb).sqrt() } else { 0.0 }
}

/// In how many places a frame one pixel wide round the marker is crossed by something drawn, in any color as strong as half
/// its own: 0 for a marker by itself, 2 for one a line goes through. How wide the marker is, is known to a pixel or two, so
/// several frames are tried and the least crossed one counts.
fn ways_out(m: &SeenMarker, ink: Rgb, s: &Shared) -> usize {
    let strong = 0.5 * apart(ink, s.paper);
    let drawn = |x: i64, y: i64| {
        if x < 0 || y < 0 || x >= s.width as i64 || y >= s.height as i64 {
            return false;
        }
        let i = (y as usize * s.width + x as usize) * 4;
        apart([s.rgba[i] as f64, s.rgba[i + 1] as f64, s.rgba[i + 2] as f64], s.paper) > strong
    };
    let crossed = |by: i64| {
        let r = m.width / 2.0 + by as f64;
        let (x0, x1, y0, y1) = ((m.x - r).floor() as i64, (m.x + r).floor() as i64, (m.y - r).floor() as i64, (m.y + r).floor() as i64);
        let round = (x0..x1).map(|x| (x, y0)).chain((y0..y1).map(|y| (x1, y))).chain((x0 + 1..=x1).rev().map(|x| (x, y1))).chain((y0 + 1..=y1).rev().map(|y| (x0, y)));
        let on: Vec<bool> = round.map(|(x, y)| drawn(x, y)).collect();
        // drawn all round is a marker wider than was thought
        if on.iter().all(|o| *o) { usize::MAX } else { (0..on.len()).filter(|&i| on[i] && !on[(i + on.len() - 1) % on.len()]).count() }
    };
    (1..=5).map(crossed).min().unwrap_or(0)
}

/// Whether the marker has one on each side of it, close by and as far away.
fn in_a_row(m: &SeenMarker, all: &[(&SeenMarker, Rgb)]) -> bool {
    let mut near: Vec<(f64, f64, f64)> = all.iter().map(|(o, _)| (o.x - m.x, o.y - m.y)).map(|(x, y)| (js::hypot(x, y), x, y)).filter(|d| d.0 > 0.0 && d.0 < 3.0 * m.width).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(4);
    near.iter().enumerate().any(|(i, a)| near[..i].iter().any(|b| (a.0 - b.0).abs() < 0.25 * a.0.max(b.0) && a.1 * b.1 + a.2 * b.2 < -0.8 * a.0 * b.0))
}
