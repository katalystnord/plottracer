//! Rust port of `engine/blobDetectRun.ts`: the scatter sibling of `color_trace_run`. Same color filter, but
//! reduced to ONE point per connected blob (each marker's center), which is what a scatter plot needs.

use plottracer_core::algorithms::blob_detect::{detect_blobs, marker_centres, Blob, BlobDetectOptions, MarkerCentresOptions};
use plottracer_core::algorithms::color_filter::{color_filter, ColorFilterMode, FilterRegion, Rgb};
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::algorithms::marker_fit::{split_blob, template_of, typical_marker, compact_blob, AsBlobPixels, BlobPixels, EXPLAINED, ONE_MARKER};
use plottracer_core::algorithms::segment_fill::Point2D;

#[derive(Clone, Debug, PartialEq)]
pub struct BlobDetectSuccess {
    /// One center per accepted marker.
    pub points: Vec<Point2D>,
    /// Matched-pixel count (before blob reduction), for UI feedback.
    pub matched: usize,
    /// Number of markers (equal to `points.len()`).
    pub blobs: usize,
}

const MIN_MATCHED_PIXELS: usize = 3;

pub const NO_MATCH: &str = "No pixels matched that color. Repick the marker color, or raise the tolerance.";
pub const NO_MARKERS: &str = "No markers of that size were found. Lower the minimum marker size, or adjust the color / tolerance.";

/// The plot's frame is no further than this from the edge of the plot.
const FRAME: f64 = 3.0;
/// A piece of it is at least this long, or this many times as long as thick.
const LONG: f64 = 12.0;
const STRIP: f64 = 4.0;

/// Whether a blob is a piece of the plot's frame, as between two ticks or at a corner: long, and all of it at the edge
/// of the plot. A marker that stands there reaches into the plot.
fn of_the_frame(b: &Blob, width: usize, r: &FilterRegion) -> bool {
    let q = &b.bbox;
    let at_edge = |v: f64, from: f64, long: f64| (v - from).abs() <= FRAME || (v - from - long).abs() <= FRAME;
    let (across, tall) = (q.max_x - q.min_x + 1.0, q.max_y - q.min_y + 1.0);
    let long = js::max(across, tall);
    (long >= LONG || long >= STRIP * js::min(across, tall))
        && b.members.as_deref().unwrap_or(&[]).iter().all(|&i| {
            let i = i as usize;
            at_edge((i % width) as f64, r.x, r.width) || at_edge((i / width) as f64, r.y, r.height)
        })
}

/// A blob as `marker_fit` reads it, with its index among the detected blobs.
struct Indexed(usize, BlobPixels);
impl AsBlobPixels for Indexed {
    fn blob_pixels(&self) -> BlobPixels {
        self.1
    }
}

/// Detect scatter markers by color: filter to the marker color, then reduce each connected blob to its
/// center. The diameter window in `opts` drops specks and merged grid or axis blobs. Refuses with a message when
/// nothing matches or every blob was filtered out.
///
/// Points are sorted by x, then y: the blob scan order is a raster scan, which reads as scrambled for an ordered
/// series. Each point sits on the marker's own body, without an error bar or line of its color that touches it
/// (`marker_centres`), and markers drawn over each other are taken apart when the plot's commonest marker
/// explains nearly all of a blob's ink.
pub fn run_blob_detect(
    data: &[u8],
    width: usize,
    height: usize,
    target: Rgb,
    tolerance: f64,
    mode: ColorFilterMode,
    region: Option<&FilterRegion>,
    opts: BlobDetectOptions,
) -> Result<BlobDetectSuccess, String> {
    let f = color_filter(data, width, height, target, tolerance, mode, region);
    if f.count < MIN_MATCHED_PIXELS {
        return Err(NO_MATCH.to_string());
    }
    let blobs: Vec<Blob> = detect_blobs(&f.mask, width, height, BlobDetectOptions { track_membership: true, ..opts });
    let blobs: Vec<Blob> = blobs.into_iter().filter(|b| !region.is_some_and(|r| of_the_frame(b, width, r))).collect();
    if blobs.is_empty() {
        return Err(NO_MARKERS.to_string());
    }
    let pixels: Vec<Indexed> = blobs
        .iter()
        .enumerate()
        .map(|(i, b)| Indexed(i, BlobPixels { area: b.area, min_x: b.bbox.min_x, min_y: b.bbox.min_y, max_x: b.bbox.max_x, max_y: b.bbox.max_y }))
        .collect();
    let typical = typical_marker(&pixels, |b| compact_blob(&b.1, true), 3).map(|t| &blobs[t.0]);
    let members = |b: &Blob| -> Vec<i64> { b.members.as_deref().unwrap_or(&[]).iter().map(|&i| i as i64).collect() };
    let template = typical.map(|t| template_of(&members(t), width as i64));
    let min_diameter = opts.min_diameter.unwrap_or(0.0);
    let mut points: Vec<Point2D> = Vec::new();
    for b in &blobs {
        let split = match (&template, typical) {
            (Some(tpl), Some(t)) if b.area > ONE_MARKER * t.area => split_blob(&members(b), width as i64, std::slice::from_ref(tpl), EXPLAINED),
            _ => None,
        };
        match split {
            Some(s) => points.extend(s.iter().map(|q| Point2D { x: q.x, y: q.y })),
            None => points.extend(marker_centres(b, width, MarkerCentresOptions { min_diameter: Some(min_diameter), ..Default::default() })),
        }
    }
    js::sort_by(&mut points, |a, b| {
        let d = a.x - b.x;
        if d != 0.0 && !d.is_nan() { d } else { a.y - b.y }
    });
    let n = points.len();
    Ok(BlobDetectSuccess { points, matched: f.count, blobs: n })
}
