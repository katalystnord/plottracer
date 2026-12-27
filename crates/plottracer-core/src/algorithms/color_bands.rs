//! A color key drawn in bands (`docs/v3.2-banded-keys-cases.md`): where its bands are, and what their edges are worth.
//! A cell of such a figure tells which band it is in, and so a range. A ramp is told from bands by how its color moves:
//! along a band it stands still and then jumps, along a ramp it moves everywhere alike.

use super::color_bar::{color_distance, medoid_color, position_on_strip, ColorBarSample, COLOR_NOISE_FLOOR};
use super::color_filter::Rgb;
use super::color_scale::{value_at_param, ColorScale};

/// One band, from `from` to `to` along the key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyBand {
    pub from: f64,
    pub to: f64,
    pub rgb: Rgb,
}

/// An edge of a band: where on the key, what it is worth, and whether that was typed for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyEdge {
    pub t: f64,
    pub value: f64,
    pub typed: bool,
    /// The color of the band that starts here; of the last band, for the last edge.
    pub rgb: Rgb,
}

/// Shorter than this it is the blend between two bands, or a line drawn between them.
const SHORTEST_BAND: usize = 3;
/// More are not told apart by eye, and no key is drawn so.
const MOST_BANDS: usize = 40;
/// How much of the key the bands must cover: the rest is lines and soft edges.
const COVERED: f64 = 0.7;
/// A run this many times shorter than the longest may be a fragment of a band.
const FRAGMENT: usize = 4;
/// It is one unless its color is this part of the usual jump away from both its neighbors.
const OWN_COLOR: f64 = 0.6;
/// The color moves less along a band than this part of the jump to the next.
const STANDS_STILL: f64 = 0.25;

/// The bands of a key, in order along it; None for a ramp.
pub fn bands_of(samples: &[ColorBarSample]) -> Option<Vec<KeyBand>> {
    // runs of samples like the one before each: along a ramp these would go on, so a run ends as well where it has
    // drifted from its start
    let alike = |a: Rgb, b: Rgb, noise: f64| color_distance(a, b) <= COLOR_NOISE_FLOOR + noise.min(COLOR_NOISE_FLOOR);
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for i in 0..samples.len() {
        match runs.last_mut() {
            Some((a, b)) if alike(samples[*a].rgb, samples[i].rgb, samples[*a].noise) => *b = i,
            _ => runs.push((i, i)),
        }
    }
    runs.retain(|(a, b)| b - a + 1 >= SHORTEST_BAND);
    let color = |(a, b): (usize, usize)| medoid_color(&samples[a..=b].iter().map(|s| s.rgb).collect::<Vec<_>>());
    // two runs of one color are one band with a line across it
    let mut bands: Vec<((usize, usize), Rgb)> = Vec::new();
    for r in runs {
        let rgb = color(r)?;
        match bands.last_mut() {
            Some((last, c)) if alike(*c, rgb, samples[r.0].noise) => last.1 = r.1,
            _ => bands.push((r, rgb)),
        }
    }
    // a compressed picture breaks a band's color near its edges: a short run is a band only where its color is as far
    // from its neighbors' as the long ones are from each other
    let length = |b: &((usize, usize), Rgb)| b.0 .1 - b.0 .0 + 1;
    let longest = bands.iter().map(length).max()?;
    let long: Vec<Rgb> = bands.iter().filter(|b| length(b) * FRAGMENT >= longest).map(|b| b.1).collect();
    let step = OWN_COLOR * middle(long.windows(2).map(|w| color_distance(w[0], w[1])));
    let mut i = 0;
    while i < bands.len() {
        let beside = [i.checked_sub(1), Some(i + 1)].into_iter().flatten().filter_map(|j| bands.get(j));
        let stray = length(&bands[i]) * FRAGMENT < longest && beside.map(|b| color_distance(b.1, bands[i].1)).any(|d| d < step);
        if !stray {
            i += 1;
            continue;
        }
        bands.remove(i);
        // the two sides of what was taken out may be one band
        if i > 0 && i < bands.len() && alike(bands[i - 1].1, bands[i].1, samples[bands[i].0 .0].noise) {
            bands[i - 1].0 .1 = bands[i].0 .1;
            bands.remove(i);
        }
    }
    let covered: usize = bands.iter().map(|((a, b), _)| b - a + 1).sum();
    if bands.len() < 2 || bands.len() > MOST_BANDS || (covered as f64) < COVERED * samples.len() as f64 {
        return None;
    }
    let jump = middle(bands.windows(2).map(|w| color_distance(w[0].1, w[1].1)));
    let drift = middle(bands.iter().map(|((a, b), _)| color_distance(samples[*a].rgb, samples[*b].rgb)));
    if drift > STANDS_STILL * jump {
        return None;
    }
    let t = |i: usize| samples[i].t;
    let last = bands.len() - 1;
    let between = |k: usize| (t(bands[k].0 .1) + t(bands[k + 1].0 .0)) / 2.0;
    Some(
        (0..=last)
            .map(|k| KeyBand {
                from: if k == 0 { t(0) } else { between(k - 1) },
                to: if k == last { t(samples.len() - 1) } else { between(k) },
                rgb: bands[k].1,
            })
            .collect(),
    )
}

fn middle(v: impl Iterator<Item = f64>) -> f64 {
    let mut v: Vec<f64> = v.collect();
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// How far along the key an edge typed before may be from the edge it is for, as a part of the narrowest band.
const SAME_EDGE: f64 = 0.4;

/// The bands' edges with what each is worth: as typed, else from the key's two labeled ticks, spaced evenly between the
/// edges known on either side. None where the key gives them no value.
pub fn edges_of(scale: &ColorScale, bands: &[KeyBand], typed: &[(f64, f64)]) -> Option<Vec<KeyEdge>> {
    let at: Vec<f64> = bands.first().map(|b| b.from).into_iter().chain(bands.iter().map(|b| b.to)).collect();
    let narrowest = bands.iter().map(|b| b.to - b.from).fold(f64::INFINITY, f64::min);
    let [a, b] = scale.ticks;
    let (ta, tb) = (position_on_strip(scale.strip.from, scale.strip.to, a.point)?, position_on_strip(scale.strip.from, scale.strip.to, b.point)?);
    let by_ticks = |t: f64| value_at_param(t, ta, tb, a.value, b.value, scale.log);
    let nearest = |t: f64| (0..at.len()).min_by(|&i, &j| (at[i] - t).abs().total_cmp(&(at[j] - t).abs())).filter(|&i| (at[i] - t).abs() <= SAME_EDGE * narrowest);
    let mut known: Vec<Option<f64>> = vec![None; at.len()];
    for &(t, v) in typed {
        if let Some(i) = nearest(t).filter(|_| v.is_finite() && (!scale.log || v > 0.0)) {
            known[i] = Some(v);
        }
    }
    let up = b.value > a.value;
    let up = if (tb > ta) == up { 1.0 } else { -1.0 };
    let said: Vec<bool> = known.iter().map(Option::is_some).collect();
    let mut anchors: Vec<(f64, f64)> = known.iter().zip(&at).filter_map(|(v, t)| v.map(|v| (*t, v))).collect();
    if anchors.windows(2).any(|w| (w[1].1 - w[0].1) * up <= 0.0) {
        return None;
    }
    // what the ticks say is kept where it does not go against what was typed
    if anchors.is_empty() {
        anchors = vec![(ta.min(tb), if ta < tb { a.value } else { b.value }), (ta.max(tb), if ta < tb { b.value } else { a.value })];
    } else {
        for t in [ta, tb, at[0], at[at.len() - 1]] {
            let Some(v) = by_ticks(t) else { continue };
            let here = anchors.partition_point(|x| x.0 < t);
            let clear = |x: Option<&(f64, f64)>, side: f64| x.is_none_or(|x| (x.0 - t).abs() > SAME_EDGE * narrowest && (x.1 - v) * up * side > 0.0);
            if clear(anchors.get(here), 1.0) && clear(here.checked_sub(1).and_then(|i| anchors.get(i)), -1.0) {
                anchors.insert(here, (t, v));
            }
        }
    }
    let value = |t: f64| {
        if let [(_, v)] = anchors[..] {
            return Some(v);
        }
        let i = anchors.partition_point(|x| x.0 < t).clamp(1, anchors.len() - 1);
        let (p, q) = (anchors[i - 1], anchors[i]);
        value_at_param(t, p.0, q.0, p.1, q.1, scale.log)
    };
    let edges: Option<Vec<KeyEdge>> = at.iter().zip(&known).zip(said).map(|((&t, v), typed)| Some(KeyEdge { t, value: v.map_or_else(|| value(t), Some)?, typed, rgb: bands[0].rgb })).collect();
    let mut edges = edges?;
    for (i, e) in edges.iter_mut().enumerate() {
        e.rgb = bands[i.min(bands.len() - 1)].rgb;
    }
    Some(edges).filter(|e| e.windows(2).all(|w| (w[1].value - w[0].value) * up > 0.0))
}

/// A color belongs to a band when it is this near, and nearer than this part of the way to the next band's color: a
/// compressed picture gives a cell and its band slightly different ones.
const IN_BAND: (f64, f64) = (16.0, 0.4);

/// The band of this color, or None where it is none's.
pub fn band_of_color(edges: &[KeyEdge], rgb: Rgb) -> Option<usize> {
    let bands = &edges[..edges.len().checked_sub(1)?];
    let away = |i: usize| color_distance(bands[i].rgb, rgb);
    let own = (0..bands.len()).min_by(|&i, &j| away(i).total_cmp(&away(j)))?;
    let next = (0..bands.len()).filter(|&i| i != own).map(|i| color_distance(bands[i].rgb, bands[own].rgb)).fold(f64::INFINITY, f64::min);
    // two bands of one color: which of them it is cannot be told
    (next > 0.0 && away(own) <= IN_BAND.0.min(IN_BAND.1 * next)).then_some(own)
}

/// The middle of a band, along the key.
pub fn middle_of(edges: &[KeyEdge], band: usize) -> f64 {
    (edges[band].t + edges[band + 1].t) / 2.0
}

/// The band this place on the key is in: which one, and its two values, the lower first.
pub fn band_at(edges: &[KeyEdge], t: f64) -> Option<(usize, (f64, f64))> {
    let last = edges.len().checked_sub(2)?;
    let i = edges[1..=last].partition_point(|e| e.t <= t);
    let (a, b) = (edges[i].value, edges[i + 1].value);
    t.is_finite().then_some((i, (a.min(b), a.max(b))))
}

/// The middle of the band that holds this value; an edge's own value belongs to the band above it, the topmost to the
/// last.
pub fn band_holding(edges: &[KeyEdge], value: f64) -> Option<f64> {
    let spans: Vec<(f64, f64, f64)> = edges.windows(2).map(|w| (w[0].value.min(w[1].value), w[0].value.max(w[1].value), (w[0].t + w[1].t) / 2.0)).collect();
    let top = spans.iter().map(|s| s.1).fold(f64::NEG_INFINITY, f64::max);
    spans.iter().find(|s| value >= s.0 && (value < s.1 || (value == top && s.1 == top))).map(|s| s.2)
}
