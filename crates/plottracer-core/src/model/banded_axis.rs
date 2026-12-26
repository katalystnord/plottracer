//! Rust port of `core/bandedAxis.ts`: a banded axis, two placed edges, a declared count, and the dividers between
//! them. It has no idea what the axis means.
//!
//! Shared by a bar chart's category axis (`model::category_axis`, which adds the name list its datasets bind to) and
//! by each axis of a heatmap, including its color key; one band mechanism, so a 2.5D type's third axis is an axis
//! rather than a second mechanism beside two.
//!
//! Everything is in PARAMETER space: 0 at the first edge, 1 at the second, never pixels or data coordinates. That is
//! what makes the dividers follow the axis when its ends move, with no synchronization pass to forget, and what lets
//! them survive an image rotation or crop for free.
//!
//! PLACING the edges and MOVING them are different verbs: placing defines the axis and regenerates the ticks;
//! moving corrects an existing axis and keeps the user's adjustments.
//!
//! Counts and indexes the TypeScript validates with `Number.isInteger` are `f64` here, so those refusals survive.

/// Which printed tick a figure draws (measured on 381 ICPR bar charts: 63.5% one UNDER each category, 36.5% one
/// BETWEEN them). Neither is safe to assume, so it is a declaration. The file tokens are `centred` and `edge`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TickConvention {
    #[default]
    Centered,
    Edge,
}

impl TickConvention {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "centred" => Some(TickConvention::Centered),
            "edge" => Some(TickConvention::Edge),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TickConvention::Centered => "centred",
            TickConvention::Edge => "edge",
        }
    }
}

/// What the two category clicks (Cat 1, Cat n) were put on: the first and last tick marks since v2.7, the outer
/// edges in older files. Stored, never inferred: the same two pixels mean two different axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CategoryClicks {
    #[default]
    Ticks,
    Edges,
}

impl CategoryClicks {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "ticks" => Some(CategoryClicks::Ticks),
            "edges" => Some(CategoryClicks::Edges),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            CategoryClicks::Ticks => "ticks",
            CategoryClicks::Edges => "edges",
        }
    }
}

/// The out-of-range policy of a band lookup. Named at every call site on purpose: a bar just past the last divider
/// still belongs to the category a reader would name (clamp); a point outside a heatmap has no row (refuse).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outside {
    Clamp,
    Refuse,
}

/// The least separation two ticks may have, as a parameter: sub-pixel on any real figure. Shared by the drag and
/// the load door, so both measure against the same rule.
const TICK_EPS: f64 = 1e-6;

/// A pixel position in image coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CategoryAxisPoint {
    pub x: f64,
    pub y: f64,
}

fn is_whole(x: f64) -> bool {
    x.is_finite() && x.fract() == 0.0
}

/// JavaScript's `Math.min` and `Math.max`, which return NaN when either argument is NaN (Rust's ignore it).
fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

/// How many ticks `category_count` categories produce: one under each (`Centered`) or one between each adjacent
/// pair (`Edge`). Zero for a count that is not a positive whole number.
pub fn tick_count_for(convention: TickConvention, category_count: f64) -> usize {
    if !is_whole(category_count) || category_count < 1.0 {
        return 0;
    }
    let n = category_count as usize;
    match convention {
        TickConvention::Centered => n,
        TickConvention::Edge => n - 1,
    }
}

/// The evenly spaced tick positions as parameters along the axis.
pub fn generate_tick_params(convention: TickConvention, category_count: f64) -> Vec<f64> {
    let n = tick_count_for(convention, category_count);
    let total = category_count;
    match convention {
        TickConvention::Centered => (0..n).map(|i| (i as f64 + 0.5) / total).collect(),
        TickConvention::Edge => (0..n).map(|i| (i as f64 + 1.0) / total).collect(),
    }
}

/// The N+1 dividers bounding N bands. Both conventions resolve to the same dividers: at `Edge` the ticks already
/// are dividers, at `Centered` the dividers are the midpoints between adjacent ticks; the two axis edges close
/// either set (internally only: on screen they stay the axis).
pub fn divider_params_from(convention: TickConvention, tick_params: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0];
    match convention {
        TickConvention::Edge => out.extend_from_slice(tick_params),
        TickConvention::Centered => out.extend(tick_params.windows(2).map(|w| (w[0] + w[1]) / 2.0)),
    }
    out.push(1.0);
    out
}

/// The axis's two outer edges from its two CLICKS. At `Centered` the clicks were the first and last category's
/// tick marks (their centers), so the edges lie half a spacing further out; at `Edge`, or for a file whose clicks
/// were the edges, or for fewer than two categories, the clicks are the edges.
pub fn edges_from_clicks(
    a: CategoryAxisPoint,
    b: CategoryAxisPoint,
    count: f64,
    convention: TickConvention,
    clicked: CategoryClicks,
) -> [CategoryAxisPoint; 2] {
    if clicked == CategoryClicks::Edges || convention == TickConvention::Edge || !is_whole(count) || count < 2.0 {
        return [a, b];
    }
    let half = 1.0 / (2.0 * (count - 1.0));
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    [
        CategoryAxisPoint { x: a.x - dx * half, y: a.y - dy * half },
        CategoryAxisPoint { x: b.x + dx * half, y: b.y + dy * half },
    ]
}

/// Which band a parameter falls in. The outermost bands are unbounded: a bar just outside the declared span still
/// belongs to the category it is nearest.
pub fn band_index_for_param(t: f64, dividers: &[f64]) -> Option<usize> {
    band_index_in(dividers, t, Outside::Clamp)
}

/// Where `t` sits in the bands as a continuous coordinate: band k's center is exactly k, its dividers half a band
/// either side. The frame a generator takes (`matplotlib.bar(x, height, width)` centers on the category index), so
/// a measured EXTENT has somewhere to live. Bands may be unequal, so the position inside a band is a fraction of
/// that band's own width.
pub fn band_coordinate_for_param(t: f64, dividers: &[f64]) -> Option<f64> {
    let band = band_index_in(dividers, t, Outside::Clamp)?;
    let within = param_of_span(t, dividers[band], dividers[band + 1]);
    if !within.is_finite() {
        return None;
    }
    Some(band as f64 - 0.5 + within)
}

/// The one band lookup, with its out-of-range policy named by the caller. The far edge belongs to the LAST band
/// under both policies, so the end of a grid is not a gap. `None` for a non-finite value or a list that bounds no
/// band.
pub fn band_index_in(dividers: &[f64], v: f64, outside: Outside) -> Option<usize> {
    if dividers.len() < 2 || !v.is_finite() {
        return None;
    }
    let bands = dividers.len() - 1;
    if outside == Outside::Refuse && (v < dividers[0] || v > dividers[bands]) {
        return None;
    }
    Some((0..bands).find(|&i| v < dividers[i + 1]).unwrap_or(bands - 1))
}

/// A value's position along a span: 0 at `from`, 1 at `to`. Not clamped (under `Centered` the outermost boundaries
/// sit half a band beyond the calibration points). NaN, not Infinity, for a span of nothing, because an Infinity
/// sails through callers that only check for NaN.
pub fn param_of_span(v: f64, from: f64, to: f64) -> f64 {
    let span = to - from;
    if span == 0.0 {
        return f64::NAN;
    }
    (v - from) / span
}

/// The inverse of `param_of_span`.
pub fn value_of_span(t: f64, from: f64, to: f64) -> f64 {
    from + t * (to - from)
}

/// Where `t` sits in image coordinates: `value_of_span` per component, so this and the heatmap grid are the same
/// arithmetic.
pub fn point_at_param(edges: &[CategoryAxisPoint; 2], t: f64) -> CategoryAxisPoint {
    let [a, b] = edges;
    CategoryAxisPoint { x: value_of_span(t, a.x, b.x), y: value_of_span(t, a.y, b.y) }
}

/// `point` projected onto the axis, as a parameter; not clamped. NaN when the squared length is zero, which a
/// denormally short axis reaches with distinct endpoints (the unguarded division would give Infinity there).
pub fn param_at_point(edges: &[CategoryAxisPoint; 2], point: CategoryAxisPoint) -> f64 {
    let [a, b] = edges;
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len_sq = dx * dx + dy * dy;
    if len_sq == 0.0 {
        return f64::NAN;
    }
    ((point.x - a.x) * dx + (point.y - a.y) * dy) / len_sq
}

fn is_usable_point(p: CategoryAxisPoint) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

/// The squared length as the dividing arithmetic computes it: zero here is the condition `param_at_point` cannot
/// survive, which is not the same as the two points being equal.
fn axis_length_sq(a: CategoryAxisPoint, b: CategoryAxisPoint) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    dx * dx + dy * dy
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BandedAxis {
    /// The two placed points that ARE the axis; `None` until placed. Never presented as ticks.
    edges: Option<[CategoryAxisPoint; 2]>,
    convention: TickConvention,
    tick_params: Vec<f64>,
    /// Whether any tick was dragged since the last generation, so a caller can warn before regenerating.
    adjusted: bool,
    /// How many bands the user has DECLARED; zero until they say. Stored here (unlike the category axis, where the
    /// count is the name list's length) because an axis with no names still has bands.
    count: f64,
}

impl BandedAxis {
    pub fn new() -> Self {
        Self::default()
    }

    /// PLACE the two edges, generating ticks from scratch. Refuses a degenerate axis (non-finite, or a squared
    /// length of zero) rather than reporting success on one.
    pub fn set_edges(&mut self, a: CategoryAxisPoint, b: CategoryAxisPoint) -> bool {
        if !usable_edges(a, b) {
            return false;
        }
        self.edges = Some([a, b]);
        self.regenerate();
        true
    }

    /// MOVE the edges, keeping every tick where the user put it: what a heatmap needs when its calibration is
    /// dragged. In parameter space that is simply "do not regenerate".
    pub fn move_edges(&mut self, a: CategoryAxisPoint, b: CategoryAxisPoint) -> bool {
        if !usable_edges(a, b) {
            return false;
        }
        self.edges = Some([a, b]);
        true
    }

    pub fn get_edges(&self) -> Option<&[CategoryAxisPoint; 2]> {
        self.edges.as_ref()
    }

    pub fn has_geometry(&self) -> bool {
        self.edges.is_some()
    }

    pub fn get_convention(&self) -> TickConvention {
        self.convention
    }

    /// Switching convention regenerates, which is the point: the marks move and the user sees which matches.
    /// (The TypeScript also refuses an unknown string; here that is `TickConvention::parse` returning `None`.)
    pub fn set_convention(&mut self, convention: TickConvention) -> bool {
        self.convention = convention;
        self.regenerate();
        true
    }

    pub fn get_count(&self) -> f64 {
        self.count
    }

    /// Drop the bands, keeping the axis line: a name list's state before anyone said how many categories there
    /// are. A heatmap axis never reaches it, which is why `set_count` refuses zero.
    pub fn clear_bands(&mut self) {
        self.count = 0.0;
        self.tick_params.clear();
        self.adjusted = false;
    }

    /// Declare how many bands the axis has, regenerating the ticks. Refuses anything but a positive whole number.
    pub fn set_count(&mut self, count: f64) -> bool {
        if !is_whole(count) || count < 1.0 {
            return false;
        }
        self.count = count;
        self.regenerate();
        true
    }

    /// Rebuild the evenly spaced ticks, discarding adjustments (callers warn first when `has_adjustments`). False,
    /// with no ticks, when the axis is not placed.
    pub fn regenerate(&mut self) -> bool {
        self.adjusted = false;
        if self.edges.is_none() {
            self.tick_params.clear();
            return false;
        }
        self.tick_params = generate_tick_params(self.convention, self.count);
        true
    }

    /// Restore ticks from a loaded file, validated the way the drag keeps them: the right count, finite, strictly
    /// inside the axis, and SPACED by the drag's minimum. It REPAIRS rather than refusing (ticks are an aid, so
    /// regenerating loses nothing measured): true if the stored set was used, false if it was regenerated instead.
    ///
    /// The spacing test is slackened by one part in 1e9 because `(t + 1e-6) - t` rounds below 1e-6 at many tick
    /// positions, and comparing exactly would reject sets the drag itself produced (a past defect).
    pub fn restore_tick_params(&mut self, params: &[f64], adjusted: bool) -> bool {
        if self.edges.is_none() {
            return false;
        }
        let expected = tick_count_for(self.convention, self.count);
        let min_gap = TICK_EPS * (1.0 - 1e-9);
        let usable = params.len() == expected
            && params
                .iter()
                .enumerate()
                .all(|(i, &t)| t.is_finite() && t > 0.0 && t < 1.0 && (i == 0 || t - params[i - 1] >= min_gap));
        if !usable {
            self.regenerate();
            return false;
        }
        self.tick_params = params.to_vec();
        self.adjusted = adjusted;
        true
    }

    /// Whether the tick set no longer matches the declared count.
    pub fn ticks_are_stale(&self) -> bool {
        self.edges.is_some() && self.tick_params.len() != tick_count_for(self.convention, self.count)
    }

    pub fn get_tick_params(&self) -> &[f64] {
        &self.tick_params
    }

    pub fn get_tick_points(&self) -> Vec<CategoryAxisPoint> {
        match &self.edges {
            Some(e) => self.tick_params.iter().map(|&t| point_at_param(e, t)).collect(),
            None => Vec::new(),
        }
    }

    /// The N+1 dividers bounding the N bands; empty until the axis is placed.
    pub fn get_divider_params(&self) -> Vec<f64> {
        if self.edges.is_none() {
            return Vec::new();
        }
        divider_params_from(self.convention, &self.tick_params)
    }

    pub fn get_divider_points(&self) -> Vec<CategoryAxisPoint> {
        match &self.edges {
            Some(e) => self.get_divider_params().iter().map(|&t| point_at_param(e, t)).collect(),
            None => Vec::new(),
        }
    }

    pub fn has_adjustments(&self) -> bool {
        self.adjusted
    }

    /// Drag one tick by projecting `point` onto the axis, clamped strictly between its neighbors and inside the
    /// edges, so tick i stays the divider for band i (reordering would silently reassign every band beyond it).
    /// Refuses a finite point whose projection overflows, rather than storing NaN.
    pub fn move_tick(&mut self, index: f64, point: CategoryAxisPoint) -> bool {
        let Some(edges) = self.edges else { return false };
        if !is_whole(index) || index < 0.0 || index >= self.tick_params.len() as f64 {
            return false;
        }
        if !is_usable_point(point) {
            return false;
        }
        let t = param_at_point(&edges, point);
        if !t.is_finite() {
            return false;
        }
        let i = index as usize;
        let last = self.tick_params.len() - 1;
        let lower = (if i == 0 { 0.0 } else { self.tick_params[i - 1] }) + TICK_EPS;
        let upper = (if i == last { 1.0 } else { self.tick_params[i + 1] }) - TICK_EPS;
        self.tick_params[i] = js_min(js_max(t, lower), upper);
        self.adjusted = true;
        true
    }

    /// Which band `point` falls in, projected onto the axis; the outermost bands are unbounded. `None` with no
    /// geometry or a non-finite point.
    pub fn band_index_at(&self, point: CategoryAxisPoint) -> Option<usize> {
        let edges = self.edges.as_ref()?;
        if !is_usable_point(point) {
            return None;
        }
        band_index_for_param(param_at_point(edges, point), &self.get_divider_params())
    }

    /// Where `point` sits among the bands as a continuous coordinate; see `band_coordinate_for_param`.
    pub fn band_coordinate_at(&self, point: CategoryAxisPoint) -> Option<f64> {
        let edges = self.edges.as_ref()?;
        if !is_usable_point(point) {
            return None;
        }
        band_coordinate_for_param(param_at_point(edges, point), &self.get_divider_params())
    }
}

fn usable_edges(a: CategoryAxisPoint, b: CategoryAxisPoint) -> bool {
    // Tested as a LENGTH: two endpoints a denormal distance apart underflow to zero and divide to Infinity.
    is_usable_point(a) && is_usable_point(b) && axis_length_sq(a, b) != 0.0
}
