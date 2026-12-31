//! The readers of the Data extraction card, as a run's thread carries them out on its copy of the document
//! (`colorTraceWith`, `findLinesWith` and `autoExtractAll` in `Workspace.tsx`). Nothing here commits: `extraction.rs`
//! takes a finished run over as one undo step.

use plottracer_core::reading_record::note;
use serde_json::json;
use crate::extraction::{as_box, bars_from_boxes, FigureDrawing};
use crate::calibration::LabelTarget;
use crate::format::rgb_to_hex;
use crate::places::{append_places, LinePlace, ListedBy, PlaceSort};
use crate::raster::Raster;
use crate::workspace::Workspace;
use plottracer_core::algorithms::axis_ink::{axis_in_the_ink_of, AxisSide};
use plottracer_core::algorithms::box_find::FoundBox;
use plottracer_core::algorithms::blob_detect::BlobDetectOptions;
use plottracer_core::algorithms::category_extent::CategoryAxis;
use plottracer_core::algorithms::color_filter::ColorFilterMode;
use plottracer_core::algorithms::bar_fill::{fill_of, whose_fill, Fill, Whose};
use plottracer_core::algorithms::detected_bars::{with_detected_bars, BarBox, DetectedBarProposal};
use plottracer_core::algorithms::find_lines::from_drawing::{error_bars_in_drawing, find_lines_from_drawing, markers_from_drawing};
use plottracer_core::algorithms::find_lines::geom::js as v8;
use plottracer_core::algorithms::find_lines::ink::{masked, Box, Rgb};
use plottracer_core::algorithms::find_lines::labels::{label_slots, read_slots, slot_crop, LabelSlot, RawRead};
use plottracer_core::algorithms::find_lines::lines::{find_lines, without_marker_rims, FindLinesOptions, Place, PlaceKind, PointRole};
use plottracer_core::algorithms::grid_removal::hex_to_rgb;
use plottracer_core::algorithms::plot_grid::{find_plot_grid, without_plot_grid, Area, PlotGrid};
use plottracer_core::algorithms::printed_words::{is_word, may_be_print, without_words};
use plottracer_core::algorithms::line_markers::{in_order, line_under, markers_on_lines, LinePicture};
use plottracer_core::algorithms::line_style::{ink_test, paper_colour, style_along, style_of_sample, LineStyle, SampleBox as StyleBox};
use plottracer_core::algorithms::rule_join::SeveringRule;
use plottracer_core::algorithms::segment_fill::Point2D;
use plottracer_core::algorithms::spider_trace::{SpiderTraceOptions, SpokeReason};
use plottracer_core::model::math_functions::js;
use plottracer_core::model::plot_data_axes::AnyAxes;
use plottracer_engine::auto_extract::{
    auto_extract_footer, auto_extract_line, auto_extract_not_read, SAME_INK, entries_from_inks, error_bars_seen_text, plan_auto_extract, AreaRect, AutoExtractStep, AutoExtractTool,
    band_seen_text, ErrorBarsSeen, ReadCounts, ReadInto,
};
use plottracer_engine::axis_detection::{category_label_row, CategorySide};
use plottracer_engine::axes_type_configs::{option_bool, AutoExtractKind, ExportShape};
use plottracer_core::algorithms::mosaic_read::{mosaic_colors, read_mosaic, MosaicTile, OTHER as SAME_TILE};
use plottracer_core::algorithms::sample_pixel::PixelSource;
use plottracer_engine::axes_type_configs::GraphType;
use plottracer_engine::mosaic::strip_names;
use plottracer_engine::bar_numbers::{numbers_on_bars, DrawnBar, NumberAt};
use plottracer_engine::bar_groups::{bar_groups, group_entries, group_of, BarPlot};
use plottracer_engine::bar_detect_run::{partition_swatch_suspects, run_bar_detect, standing_bars, BarDetectBaseline, BarDetectCategories, BarDetectSuccess};
use plottracer_engine::bars_from_drawing::bars_from_drawing;
use plottracer_engine::blob_detect_run::run_blob_detect;
use plottracer_engine::calibration_session::CalibrationSession;
use plottracer_engine::color_trace_report::{
    bar_trace_report, blob_trace_report, category_miss_report, color_trace_refusal, curve_trace_report, empty_category_names, spider_trace_report, ReadingReason, ReportedReading,
};
use plottracer_engine::color_trace_run::run_color_trace;
use plottracer_engine::contour_label::LabelRead;
use plottracer_engine::data_area::DataArea;
use plottracer_engine::heatmap_run::AxisKind;
use plottracer_engine::image_edit::{with_masks_blanked, CropRect};
use plottracer_engine::ocr_region::crop_for_ocr;
use plottracer_engine::legend_read::{OcrWord, entry_of, legend_pairs, more_in_legend, legend_samples, name_of, sample_boxes, read_legend_from_drawing, read_legend_from_pixels, LegendEntry, tell_apart_by_second_ink, whole_legend};
use plottracer_engine::line_edits::{in_order_along_x, thin_found_line, LinePoint, FoundRole, THIN_STEP};
use plottracer_engine::seen_markers::{a_scatter_plot, hardly_seen, loose_markers, marker_inks, may_be_markers, share_in_markers, share_seen_markers, too_few_for_lines, SeenMarker, Shared};
use plottracer_engine::marker_series::{self, MarkerSeriesPlan, file_marker_series, on_drawn_markers, read_marker_series, MarkerSeriesInput, MarkerSeriesSession, SampleBox};
use plottracer_engine::picture_axes::{legend_from_detections, Detection, DETECTION_AT};
use plottracer_engine::spider_trace_run::{inks_that_are_series, run_spider_trace};
use plottracer_engine::style_series::{pieces_of_one_line, plan_style_series, LeftLine, StyledLine};
use plottracer_engine::tool_mode::{find_lines_kind, FindLinesKind};
use plottracer_models::reader::Band;
use std::sync::Arc;

/// What a run says where nothing on this machine can read the picture.
const NO_READER: &str = "Reading text needs its model files, which this build does not have.";

#[derive(Default)]
pub struct FindOptions {
    /// Keep only the line through this pixel; the lines already found stay.
    pub at: Option<[f64; 2]>,
    /// Add to the places listed, instead of replacing them.
    pub add_places: bool,
    /// The other series' colors, so their ink is not read as this one's.
    pub other_inks: Vec<Rgb>,
}

pub struct FoundLines {
    pub lines: usize,
    pub gaps: usize,
    pub places: usize,
    /// The series they became.
    pub created: Vec<usize>,
    /// The series a second press took away first, in that order: every index after one of them has moved.
    pub removed: Vec<usize>,
}

pub struct FindAnswer {
    pub text: String,
    pub found: Option<FoundLines>,
}

fn s(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn detector_baseline(l: plottracer_engine::calibration_session::DetectLine) -> BarDetectBaseline {
    BarDetectBaseline { at_pixel: l.at_pixel, tolerance_px: l.tolerance_px }
}

/// The marker reader files through the session's own doors; the trait only names them.
struct Filing<'a>(&'a mut CalibrationSession);

/// How far past the mark of a break, px, a piece of a bar may end.
const BREAK_SLACK: f64 = 3.0;

/// Do two pieces of bars stand in one column? Sides from low to high.
fn one_column(a: (f64, f64), b: (f64, f64)) -> bool {
    a.1.min(b.1) - a.0.max(b.0) >= 0.8 * (a.1 - a.0).max(b.1 - b.0)
}

impl MarkerSeriesSession for Filing<'_> {
    fn get_dataset_infos(&self) -> Vec<marker_series::DatasetInfo> {
        self.0.get_dataset_infos().into_iter().map(|d| marker_series::DatasetInfo { index: d.index, name: d.name, point_count: d.point_count }).collect()
    }
    fn get_active_dataset_index(&self) -> usize {
        self.0.get_active_dataset_index()
    }
    fn set_active_dataset(&mut self, index: usize) {
        self.0.set_active_dataset(index as i64);
    }
    fn clear_points(&mut self) {
        self.0.clear_points();
    }
    fn add_dataset(&mut self) -> usize {
        self.0.add_dataset(None)
    }
    fn rename_dataset(&mut self, index: usize, name: &str) -> Option<String> {
        self.0.rename_dataset(index, name)
    }
    fn set_dataset_color(&mut self, index: usize, rgb: Rgb) {
        self.0.set_dataset_color(index, rgb);
    }
    fn add_segment_fill_points(&mut self, points: &[Point2D]) -> usize {
        self.0.add_segment_fill_points(&points.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>())
    }
    fn give_back_name(&mut self, index: usize, relations_stay: bool) {
        self.0.give_back_name(index, relations_stay);
    }
}

/// How far from a name a line may end and still stand at it, as a part of the distance between two names.
const AT_A_NAME: f64 = 0.15;

/// The last this many px of a line say which way it was going where it ends.
const LAST_STRETCH: f64 = 10.0;

/// The height of a line where it passes `at`; where it ends just short of there, no further off than `near`, the way it
/// was going carried on.
fn height_at(line: &[(f64, f64)], at: f64, near: f64) -> Option<f64> {
    let crossed = line.windows(2).find(|w| (w[0].0 - at) * (w[1].0 - at) <= 0.0).map(|w| {
        let (a, b) = (w[0], w[1]);
        if a.0 == b.0 { (a.1 + b.1) / 2.0 } else { a.1 + (b.1 - a.1) * (at - a.0) / (b.0 - a.0) }
    });
    crossed.or_else(|| {
        let end = line.iter().min_by(|a, b| (a.0 - at).abs().total_cmp(&(b.0 - at).abs())).filter(|p| (p.0 - at).abs() <= near)?;
        let back = line.iter().filter(|p| (LAST_STRETCH / 2.0..=LAST_STRETCH).contains(&(p.0 - end.0).abs())).max_by(|a, b| (a.0 - end.0).abs().total_cmp(&(b.0 - end.0).abs()));
        Some(back.map_or(end.1, |b| end.1 + (end.1 - b.1) / (end.0 - b.0) * (at - end.0)))
    })
}

/// Series followed through removals: the TypeScript holds the series itself, here an index is moved with every change.
fn after_removal(followed: &mut [Option<usize>], removed: usize) {
    for f in followed {
        *f = match *f {
            Some(i) if i == removed => None,
            Some(i) if i > removed => Some(i - 1),
            keep => keep,
        };
    }
}

impl Workspace {
    pub(crate) fn drawing(&self) -> Option<Arc<FigureDrawing>> {
        self.extraction.inputs.drawing.clone()
    }

    /// The search region as a box, the whole picture when there is none.
    fn region_box(&self, w: usize, h: usize) -> Box {
        self.search_region().map_or(Box { x0: 0.0, y0: 0.0, x1: w as f64, y1: h as f64 }, |r| Box { x0: r.x, y0: r.y, x1: r.x + r.width, y1: r.y + r.height })
    }

    fn mask_boxes(&self, margin: f64) -> Vec<Box> {
        let regions = self.session.get_not_data_regions();
        regions.iter().map(|r| Box { x0: r.x - margin, y0: r.y - margin, x1: r.x + r.width + margin, y1: r.y + r.height + margin }).collect()
    }

    /// The detector's bars, asked once per picture. None when it could not run; that is not kept, so a next press asks
    /// again.
    pub(crate) fn bars_on_figure(&mut self) -> Option<Vec<DetectedBarProposal>> {
        let parts = self.parts_on_figure()?;
        Some(parts.iter().filter(|d| d.cls == "bar").map(|d| DetectedBarProposal { x0: d.r#box.x0, y0: d.r#box.y0, x1: d.r#box.x1, y1: d.r#box.y1, score: d.score }).collect())
    }

    /// All the detector sees on the picture.
    pub(crate) fn parts_on_figure(&mut self) -> Option<Arc<Vec<Detection>>> {
        let img = self.image.clone()?;
        if let Some((of, parts)) = &self.extraction.inputs.parts_seen {
            if Arc::ptr_eq(of, &img) {
                return Some(parts.clone());
            }
        }
        let parts = Arc::new(self.extraction.inputs.readers.clone()?.elements(&img).ok()?);
        note("parts of the figure", || json!(*parts));
        self.extraction.inputs.parts_seen = Some((img, parts.clone()));
        Some(parts)
    }

    /// The drawing's markers of a color, and how many error bars of that color it draws; None on a picture.
    fn drawn_markers(&self, target: Rgb, w: usize, h: usize) -> Option<(Vec<(f64, f64)>, usize)> {
        let d = self.drawing()?;
        let (region, masks) = (self.region_box(w, h), self.mask_boxes(0.0));
        let markers = markers_from_drawing(&d.placed, target, &region, &masks).iter().map(|p| (p[0], p[1])).collect();
        Some((markers, error_bars_in_drawing(&d.placed, target, &region, &masks)))
    }

    // ---------------------------------------------------------------- Colour trace

    /// Trace a color into the active series, as this graph type reads one. Returns whether anything was recorded; what
    /// happened is in `said.info`. `detected`: the detector's bars, asked for here when not given.
    pub(crate) fn trace_color(&mut self, hex: &str, scattered: bool, detected: Option<&[DetectedBarProposal]>) -> bool {
        let img = self.reading_image();
        // markers over categories are plain points
        let kind = if self.config_id == "categorical" { None } else { self.session.get_config().auto_extract_kind };
        if let Some(why) = color_trace_refusal(self.session.get_axes().is_some(), kind, self.session.has_slots(), img.is_some()) {
            self.extraction.said.info = Some(why.into());
            return false;
        }
        let Some(img) = img else { return false };
        let Some(target) = hex_to_rgb(hex).map(|c| c.map(f64::from)) else {
            self.extraction.said.info =
                Some(format!("\"{hex}\" is not a color - type a hex value such as #1f77b4, or use the eyedropper to pick the curve's own ink off the figure."));
            return false;
        };
        let read = match kind {
            Some(AutoExtractKind::AlongAxes) => self.trace_spider(&img, target),
            Some(AutoExtractKind::Boxes) => self.trace_boxes(&img, target),
            Some(AutoExtractKind::BoundingBox) if self.reads_bubbles() => self.trace_bubbles(&img, target),
            Some(AutoExtractKind::BoundingBox) if self.reads_mosaic() => self.trace_tiles(&img, target),
            Some(AutoExtractKind::BoundingBox) => self.trace_bars(&img, target, detected),
            _ if scattered => self.trace_markers(&img, target),
            _ => self.trace_curve(&img, target),
        };
        let (said, recorded) = read.unwrap_or_else(|e| (e, false));
        self.extraction.said.info = Some(said);
        if recorded {
            // the series takes the ink the figure drew it in: that says which series it is
            let i = self.session.get_active_dataset_index();
            self.session.set_dataset_color(i, target);
        }
        recorded
    }

    fn trace_spider(&mut self, img: &Raster, target: Rgb) -> Result<(String, bool), String> {
        let axes = match self.session.get_axes() {
            Some(AnyAxes::Spider(s)) => Some(s),
            _ => None,
        };
        let region = self.search_region();
        let r = run_spider_trace(
            &img.rgba,
            img.width,
            img.height,
            axes,
            target,
            self.extraction.inputs.tolerance,
            ColorFilterMode::Foreground,
            region.as_ref(),
            &SpiderTraceOptions { beside_px: 6.0, ..Default::default() },
        )?;
        let placed = self.session.add_spider_trace_points(&r.readings.iter().map(|x| x.point).collect::<Vec<_>>());
        let readings: Vec<ReportedReading> = r
            .readings
            .iter()
            .map(|x| ReportedReading {
                index: x.index,
                name: x.name.clone(),
                has_point: x.point.is_some(),
                reason: x.reason.map(|r| match r {
                    SpokeReason::NoneFound => ReadingReason::NoneFound,
                    SpokeReason::Ambiguous => ReadingReason::Ambiguous,
                    SpokeReason::Clipped => ReadingReason::Clipped,
                }),
            })
            .collect();
        Ok((spider_trace_report(&readings, placed, r.matched as f64, img.width as f64, img.height as f64), placed > 0))
    }

    /// The picture's bars of a color, by all the calibration says of where bars stand.
    fn bars_of_color(&self, img: &Raster, target: Rgb, detected: &[DetectedBarProposal]) -> Result<BarDetectSuccess, String> {
        let axis = self.session.get_category_axis();
        let expected = axis.has_declared_count().then(|| axis.get_category_count());
        let categories = self.session.category_dividers_for_detect().map(|d| BarDetectCategories {
            category_axis: if d.category_axis == 'y' { CategoryAxis::Y } else { CategoryAxis::X },
            dividers: d.dividers,
            expected,
        });
        run_bar_detect(
            &img.rgba,
            img.width,
            img.height,
            target,
            self.extraction.inputs.tolerance,
            ColorFilterMode::Foreground,
            self.search_region().as_ref(),
            BlobDetectOptions { min_diameter: Some(self.extraction.inputs.min_blob), ..Default::default() },
            categories.as_ref(),
            self.session.baseline_pixel_for_detect().map(detector_baseline),
            self.session.severing_rule_pixel_for_detect().map(|l| SeveringRule { at_pixel: l.at_pixel, tolerance_px: l.tolerance_px }),
            detected,
        )
    }

    /// A bar that goes through the break of its axis is drawn in two pieces: the pieces on either side of it, one over the
    /// other, are one bar.
    fn joined_at_break(&self, boxes: &[BarBox]) -> Vec<BarBox> {
        let Some(at) = self.session.break_pixel_for_detect() else { return boxes.to_vec() };
        let lying = self.session.is_rotated_bar();
        // (across, along), each from low to high
        let sides = |b: &BarBox| {
            let (x, y) = ((b.start.x.min(b.end.x), b.start.x.max(b.end.x)), (b.start.y.min(b.end.y), b.start.y.max(b.end.y)));
            if lying { (y, x) } else { (x, y) }
        };
        let mut out: Vec<BarBox> = Vec::new();
        let (mut past, rest): (Vec<BarBox>, Vec<BarBox>) = boxes.iter().partition(|b| sides(b).1 .1 <= at + BREAK_SLACK);
        for b in rest {
            let (across, along) = sides(&b);
            let mate = |o: &BarBox| along.0 >= at - BREAK_SLACK && one_column(sides(o).0, across);
            // the nearest to the break of those in its column
            let near = (0..past.len()).filter(|&i| mate(&past[i])).max_by(|&i, &j| sides(&past[i]).1 .1.total_cmp(&sides(&past[j]).1 .1));
            // and the nearest on this side too: of a stack, only the piece at the break goes through it
            let nearer = boxes.iter().any(|o| sides(o).1 .0 >= at - BREAK_SLACK && sides(o).1 .0 < along.0 && one_column(sides(o).0, across));
            let mut b = b;
            if let (Some(i), false) = (near, nearer) {
                let o = past.remove(i);
                let (p, q) = (b.start, b.end);
                let ends = |a: f64, z: f64, others: [f64; 2]| {
                    let (lo, hi) = (others[0].min(others[1]).min(a.min(z)), others[0].max(others[1]).max(a.max(z)));
                    if a <= z { (lo, hi) } else { (hi, lo) }
                };
                ((b.start.x, b.end.x), (b.start.y, b.end.y)) = (ends(p.x, q.x, [o.start.x, o.end.x]), ends(p.y, q.y, [o.start.y, o.end.y]));
            }
            out.push(b);
        }
        out.extend(past);
        out
    }

    /// Boxes read off the picture as bars. One measured from a baseline lies on one side of it, so a box a few
    /// pixels past it (the axis' own line, a loose edge) ends at it; one that stops short of it stays as it is.
    fn bars_from_baseline(&self, boxes: &[BarBox]) -> Vec<((f64, f64), (f64, f64))> {
        let mut bars = bars_from_boxes(&self.joined_at_break(boxes));
        let Some(line) = self.session.baseline_pixel_for_detect() else { return bars };
        let rotated = self.session.is_rotated_bar();
        for (start, end) in &mut bars {
            let (a, b) = if rotated { (&mut start.0, &mut end.0) } else { (&mut start.1, &mut end.1) };
            let (da, db) = (*a - line.at_pixel, *b - line.at_pixel);
            if da * db < 0.0 {
                *(if da.abs() < db.abs() { a } else { b }) = line.at_pixel;
            }
        }
        bars
    }

    pub(crate) fn reads_mosaic(&self) -> bool {
        self.session.get_config().graph_type == GraphType::Mosaic
    }

    /// Every tile of a mosaic, whatever its color.
    pub(crate) fn tiles_on(&self, img: &Raster) -> Vec<MosaicTile> {
        let r = self.region_box(img.width, img.height);
        let source = PixelSource { data: &img.rgba, width: img.width, height: img.height };
        let area = CropRect { x: r.x0, y: r.y0, width: r.x1 - r.x0, height: r.y1 - r.y0 };
        // looked at round the tiles: they cover more of a figure cut close than its paper does
        let paper = plottracer_engine::image_edit::paper_colour_around(&img.rgba, img.width, img.height, &area, 12).map(f64::from);
        read_mosaic(&source, (area.x, area.y, area.width, area.height), paper)
    }

    /// The tiles of a color, each by its four edges.
    fn trace_tiles(&mut self, img: &Raster, target: Rgb) -> Result<(String, bool), String> {
        let tiles = self.tiles_on(img);
        let off = |c: &Rgb| v8::hypot(&[c[0] - target[0], c[1] - target[1], c[2] - target[2]]);
        let near = mosaic_colors(&tiles).into_iter().min_by(|a, b| off(a).total_cmp(&off(b))).filter(|c| {
            // a color nearer another entry's is that one's
            let nearest = self.extraction.other_bubbles.iter().all(|o| v8::hypot(&[c[0] - o[0], c[1] - o[1], c[2] - o[2]]) >= off(c));
            off(c) <= self.extraction.inputs.tolerance && nearest
        });
        let Some(near) = near else {
            return Err("No tile of this color was found - pick the color inside a tile, away from its name, or drag a box over each tile with Place points.".into());
        };
        let same = |t: &&MosaicTile| (0..3).map(|k| (t.color[k] - near[k]).powi(2)).sum::<f64>().sqrt() <= SAME_TILE;
        let boxes: Vec<_> = tiles.iter().filter(same).map(|t| ((t.x0, t.y0), (t.x1, t.y1))).collect();
        let n = self.session.add_bar_detect_boxes(&boxes);
        Ok((format!("Placed {n} tile{}, each by its four edges.", s(n)), true))
    }

    /// The names printed along a mosaic's columns, where none is written yet.
    fn name_tiles(&mut self) {
        let m = self.session.get_mosaic();
        if m.strips.is_empty() || m.strips.iter().any(|s| s.name.is_some()) {
            return;
        }
        let (Some(img), Some(readers)) = (self.reading_image(), self.extraction.inputs.readers.clone()) else { return };
        let all = m.strips.iter().flat_map(|s| &s.tiles).map(|t| t.px).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
        let Some(b) = all else { return };
        let (w, h) = (img.width as f64, img.height as f64);
        // a line of names or two, clear of the title
        let (dx, dy) = (0.2 * w, 0.09 * h);
        let sides = if m.lying {
            [CropRect { x: (b[0] - dx).max(0.0), y: b[1], width: b[0].min(dx), height: b[3] - b[1] }, CropRect { x: b[2] + 1.0, y: b[1], width: dx.min(w - b[2] - 1.0), height: b[3] - b[1] }]
        } else {
            [CropRect { x: b[0], y: b[3] + 1.0, width: b[2] - b[0], height: dy.min(h - b[3] - 1.0) }, CropRect { x: b[0], y: (b[1] - dy).max(0.0), width: b[2] - b[0], height: b[1].min(dy) }]
        };
        let read = sides.map(|r| {
            let big = r.width > 8.0 && r.height > 8.0;
            let words = if big { readers.words(&img, &r, false).unwrap_or_default() } else { Vec::new() };
            words.into_iter().map(|w| (w.text, [w.bbox.x0, w.bbox.y0, w.bbox.x1, w.bbox.y1])).collect::<Vec<_>>()
        });
        for (i, name) in strip_names(&m, [&read[0], &read[1]]).into_iter().enumerate() {
            if let Some(n) = name {
                self.session.name_mosaic_strip(i, &n);
            }
        }
    }

    /// One box per bar, both its ends measured, filed through the door a dragged box uses.
    fn trace_bars(&mut self, img: &Raster, target: Rgb, detected: Option<&[DetectedBarProposal]>) -> Result<(String, bool), String> {
        let noun = self.session.get_config().tuple_noun.unwrap_or("bar");
        let declared = self.session.category_dividers_for_detect();
        let category_axis = if declared.as_ref().is_some_and(|d| d.category_axis == 'y') { CategoryAxis::Y } else { CategoryAxis::X };
        let baseline = self.session.baseline_pixel_for_detect().map(detector_baseline);
        if let Some(d) = self.drawing() {
            let drawn = bars_from_drawing(&d.placed, target, self.region_box(img.width, img.height), category_axis, baseline, &self.mask_boxes(0.0));
            if !drawn.boxes.is_empty() {
                let (file, hold_back) = partition_swatch_suspects(&drawn);
                let bars = bars_from_boxes(&self.joined_at_break(&file));
                let added = self.session.add_bar_detect_boxes(&bars);
                self.extraction.said.held_back = hold_back;
                return Ok((format!("Read from the figure\u{2019}s drawing: placed {added} {noun}{} (one per drawn rectangle).", s(added)), true));
            }
        }
        // asked for only here, after every refusal and after a drawn figure has been read from its drawing
        let asked;
        let detected = match detected {
            Some(d) => d,
            None => {
                asked = self.bars_on_figure().unwrap_or_default();
                &asked
            }
        };
        let r = self.bars_of_color(img, target, detected)?;
        let (file, hold_back) = partition_swatch_suspects(&r);
        let bars = self.bars_from_baseline(&file);
        let added = self.session.add_bar_detect_boxes(&bars);
        self.extraction.said.held_back = hold_back;
        let bands: Vec<f64> = r.expectation.map(|e| e.empty_bands.iter().map(|&b| b as f64).collect()).unwrap_or_default();
        let reversed = declared.as_ref().is_some_and(|d| d.reversed);
        let missing = empty_category_names(&bands, &|b| self.session.category_index_of_band(b as i64, reversed), self.session.get_category_axis().get_categories());
        Ok((bar_trace_report(added, noun, r.matched as f64, img.width as f64, img.height as f64) + &category_miss_report(&missing), true))
    }

    fn trace_markers(&mut self, img: &Raster, target: Rgb) -> Result<(String, bool), String> {
        if let Some((markers, bars)) = self.drawn_markers(target, img.width, img.height).filter(|d| !d.0.is_empty()) {
            self.session.add_segment_fill_points(&markers);
            let bars_said = match bars {
                0 => String::new(),
                n => format!(
                    " {n} error bar{} in this color {} not read: they are not data. To capture them, use Error bars (add to a traced series).",
                    s(n),
                    if n == 1 { "is" } else { "are" }
                ),
            };
            let n = markers.len();
            return Ok((format!("Read from the figure\u{2019}s drawing: placed {n} point{} (one per marker).{bars_said}", s(n)), true));
        }
        let region = self.search_region();
        let opts = BlobDetectOptions { min_diameter: Some(self.extraction.inputs.min_blob), ..Default::default() };
        let r = run_blob_detect(&img.rgba, img.width, img.height, target, self.extraction.inputs.tolerance, ColorFilterMode::Foreground, region.as_ref(), opts)?;
        self.session.add_segment_fill_points(&r.points.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>());
        Ok((blob_trace_report(r.blobs, r.matched as f64, img.width as f64, img.height as f64), true))
    }

    fn trace_curve(&mut self, img: &Raster, target: Rgb) -> Result<(String, bool), String> {
        let region = self.search_region();
        let i = &self.extraction.inputs;
        let r = run_color_trace(&img.rgba, img.width, img.height, target, i.tolerance, ColorFilterMode::Foreground, region.as_ref(), i.points_per_trace)?;
        self.session.add_segment_fill_points(&r.points.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>());
        Ok((curve_trace_report(r.points.len(), r.matched as f64, img.width as f64, img.height as f64), true))
    }

    // ---------------------------------------------------------------- Find lines

    /// Every line of one color as its own series, its label read, and every place it was unsure of listed. What it did
    /// is in `said.summary` and in the answer. `hex` None is the card's own color.
    pub(crate) fn find_lines(&mut self, hex: Option<&str>, o: &FindOptions) -> FindAnswer {
        let (text, found) = match self.find_lines_in(hex, o) {
            Ok((text, found)) => (text, Some(found)),
            Err(why) => (why, None),
        };
        self.extraction.said.summary = Some(text.clone());
        FindAnswer { text, found }
    }

    fn find_lines_in(&mut self, hex: Option<&str>, o: &FindOptions) -> Result<(String, FoundLines), String> {
        // lines over categories are traced for their height at each name (`at_the_names`)
        let kind = if self.config_id == "categorical" { Some(FindLinesKind::Curves) } else { find_lines_kind(&self.config_id) };
        let (Some(kind), Some(img), true) = (kind, self.reading_image(), self.session.get_axes().is_some()) else {
            return Err("Calibrate the axes first - Find lines gives the lines their values from the calibration.".into());
        };
        let hex = hex.map_or_else(|| self.extraction.inputs.color.clone(), str::to_string);
        let Some(target) = hex_to_rgb(&hex).map(|c| c.map(f64::from)) else {
            return Err("Pick the lines\u{2019} color first (Pick from image takes it off the figure).".into());
        };
        self.extraction.tell("Finding lines\u{2026}".into(), None);
        let area = self.session.get_data_area();
        let plot = area.as_ref().map_or(Box { x0: 0.0, y0: 0.0, x1: img.width as f64, y1: img.height as f64 }, as_box);
        // the margin the research measured round what is not data
        let masks = self.mask_boxes(4.0);
        let contours = kind == FindLinesKind::Contours;
        let has_key = contours && option_bool(self.session.get_options(), "hasColourKey");
        let drawn = self.drawing().map(|d| find_lines_from_drawing(&d.placed, target, plot, &masks)).filter(|r| !r.lines.is_empty());
        let from_drawing = drawn.is_some();
        let mut res = drawn.unwrap_or_else(|| {
            let opts = FindLinesOptions { contour: contours, masks, colours_are_levels: has_key, residual_tolerance: None, other_inks: o.other_inks.clone() };
            let found = find_lines(&img.rgba, img.width, img.height, target, plot, &opts);
            if contours { found } else { without_marker_rims(found, &img.rgba, img.width, img.height, target) }
        });
        if res.lines.is_empty() {
            let place = if area.is_some() { "inside the data area" } else { "on the figure" };
            return Err(format!("No line of that color was found {place}. Repick the color from a line."));
        }
        if let Some(at) = o.at {
            let (mut best, mut near) = (None, 8.0);
            for (k, l) in res.lines.iter().enumerate() {
                for p in &l.points {
                    let d = v8::hypot(&[p[0] - at[0], p[1] - at[1]]);
                    if d < near {
                        (best, near) = (Some(k), d);
                    }
                }
            }
            let Some(best) = best else {
                return Err("No line runs through where you clicked. Press Find this line again and click on the line itself.".into());
            };
            res.lines = vec![res.lines.swap_remove(best)];
            res.places.retain(|p| p.lines.contains(&best));
            for p in &mut res.places {
                p.lines = vec![0];
            }
        }
        // every label is read before anything is changed
        let slots = if contours && !has_key && self.extraction.inputs.read_contour_labels { label_slots(&res.lines, &res.label_ink, res.line_width) } else { Vec::new() };
        let mut raw = Vec::with_capacity(slots.len());
        for (i, slot) in slots.iter().enumerate() {
            self.extraction.tell(format!("Reading labels {} of {}\u{2026}", i + 1, slots.len()), Some((i, slots.len())));
            let (rgba, width, height) = slot_crop(&img.rgba, img.width, img.height, slot, 48.0, 12, Some(0.75));
            let read = self.extraction.inputs.readers.as_ref().and_then(|r| r.label(&Raster { rgba, width, height }).ok());
            raw.push(read.unwrap_or(RawRead { text: Some(String::new()), confidence: None }));
        }
        let reads = read_slots(&raw, self.extraction.inputs.label_confidence);
        // a second press replaces what the last one found; the figure always keeps one series
        let mut removed = Vec::new();
        if o.at.is_none() {
            let mut old = self.session.replaceable_found_lines();
            old.sort_unstable_by(|a, b| b.cmp(a));
            for i in old {
                if self.session.series_count() > 1 {
                    self.session.remove_dataset(i as i64);
                    removed.push(i);
                } else {
                    self.session.set_active_dataset(i as i64);
                    self.session.clear_points();
                }
            }
        }
        let role = |r: &PointRole| match r {
            PointRole::Measured => FoundRole::Measured,
            PointRole::Bridged => FoundRole::Bridged,
            PointRole::Shared => FoundRole::Shared,
        };
        let lines: Vec<_> = res.lines.iter().map(|l| thin_found_line(&l.points, &l.roles.iter().map(role).collect::<Vec<_>>(), THIN_STEP)).collect();
        let created = self.session.add_found_lines(&lines);
        let from_key = self.read_levels_from_key();
        let ids = |w: &Workspace, k: usize| -> Vec<f64> { created.get(k).and_then(|&i| w.session.found_line_id(i as i64)).into_iter().collect() };
        let mut places: Vec<LinePlace> = res.places.iter().filter(|p| p.kind != PlaceKind::Markers).map(|p| said_place(p, p.lines.iter().flat_map(|&k| ids(self, k)).collect())).collect();
        let (mut read, mut not_read) = (0, 0);
        for k in 0..res.lines.len() {
            let mine: Vec<(&LabelSlot, _)> = slots.iter().zip(&reads).filter(|(sl, _)| sl.line == k).collect();
            let Some(first) = mine.first() else { continue };
            let mid = |sl: &LabelSlot| [(sl.p0[0] + sl.p1[0]) / 2.0, (sl.p0[1] + sl.p1[1]) / 2.0];
            let ok: Vec<_> = mine.iter().filter(|(_, r)| r.value.is_some()).collect();
            let mut values: Vec<f64> = Vec::new();
            for v in ok.iter().filter_map(|(_, r)| r.value) {
                if !values.contains(&v) {
                    values.push(v);
                }
            }
            let lr = match values.len() {
                0 => LabelRead { text: first.1.text.clone(), value: None, refused: first.1.refused.clone(), at: mid(first.0) },
                1 => LabelRead { text: ok[0].1.text.clone(), value: Some(values[0]), refused: None, at: mid(ok[0].0) },
                _ => LabelRead {
                    text: ok.iter().map(|x| x.1.text.as_str()).collect::<Vec<_>>().join(" / "),
                    value: None,
                    refused: Some(format!("its labels read {}", values.iter().map(|v| js::number_to_string(*v)).collect::<Vec<_>>().join(" and "))),
                    at: mid(ok[0].0),
                },
            };
            if let Some(&i) = created.get(k) {
                self.session.set_label_read(i as i64, Some(&lr));
            }
            if lr.value.is_some() {
                read += 1;
                continue;
            }
            not_read += 1;
            let what = if lr.text.is_empty() { "could not be read".to_string() } else { format!("read as \u{201c}{}\u{201d}", lr.text) };
            let why = lr.refused.filter(|r| !r.is_empty()).map_or(String::new(), |r| format!(" - {r}"));
            places.push(LinePlace::about(PlaceSort::Label, lr.at, ids(self, k), move |names| format!("{}: the label {what} was not used{why}. Type its level.", or(names, "A line"))));
        }
        if !contours {
            places.extend(self.markers_seen(target, &created));
        }
        let gaps: usize = res.lines.iter().map(|l| l.gaps.len()).sum();
        let found = FoundLines { lines: res.lines.len(), gaps, places: places.len(), created, removed };
        if !o.add_places {
            self.extraction.places.clear();
        }
        append_places(&mut self.extraction.places, places);

        let mut t = String::new();
        if from_drawing {
            t += "Read from the figure\u{2019}s drawing: ";
        }
        t += &match o.at {
            Some(_) => format!("Found the line you clicked, {gaps} gap{} bridged", s(gaps)),
            None => format!("{} line{} found, {gaps} gap{} bridged", found.lines, s(found.lines), s(gaps)),
        };
        match from_key {
            Some((set, off)) => {
                t += &format!("; levels read off the color key on {set} line{}", s(set));
                if off > 0 {
                    t += &format!(", {off} not on the key");
                }
            }
            None if contours => t += &format!("; labels read on {read} line{}, not used on {not_read} - the read is offered beside each line's Level", s(read)),
            None => {}
        }
        let small = res.label_ink.len();
        if small > 0 {
            t += &format!("; {small} small mark{} (label text and the like) left out", s(small));
        }
        t += &match found.places {
            0 => ". Nothing it was unsure of. Undo removes the whole result.".to_string(),
            n => format!(". {n} place{} to check, listed on the right. Undo removes the whole result.", s(n)),
        };
        Ok((t, found))
    }

    /// The lines of one ink that are drawn through markers, a place for each: the markers may be the data.
    fn markers_seen(&self, ink: Rgb, series: &[usize]) -> Vec<LinePlace> {
        let Some(img) = self.reading_image() else { return Vec::new() };
        let series: Vec<(usize, f64)> = series.iter().filter_map(|&i| Some((i, self.session.found_line_id(i as i64)?))).collect();
        let lines: Vec<Vec<[f64; 2]>> = series.iter().map(|&(i, _)| self.session.get_line_points(i as i64).unwrap_or_default().iter().map(|p| [p.x, p.y]).collect()).collect();
        let on = match self.drawn_markers(ink, img.width, img.height).filter(|d| !d.0.is_empty()) {
            Some((drawn, _)) => {
                let mut on = vec![Vec::new(); lines.len()];
                for m in drawn {
                    if let Some(i) = line_under([m.0, m.1], 1.5, &lines) {
                        on[i].push([m.0, m.1]);
                    }
                }
                on.into_iter().zip(&lines).map(|(m, l)| in_order(m, l)).collect()
            }
            None => {
                let masks = self.mask_boxes(4.0);
                markers_on_lines(&LinePicture { rgba: &img.rgba, width: img.width, height: img.height, region: self.region_box(img.width, img.height), masks: &masks }, ink, &lines)
            }
        };
        let seen = on.into_iter().zip(&lines).zip(&series).filter(|((m, l), _)| m.len() >= 2 && m.len() < l.len());
        seen.map(|((markers, _), &(_, id))| {
            let n = markers.len();
            let place = LinePlace::about(PlaceSort::Markers, markers[0], vec![id], move |names| format!("{} has {n} markers drawn on it, which often are the measured data.", or(names, "This line")));
            LinePlace { markers, ..place }
        })
        .collect()
    }

    // ---------------------------------------------------------------- the legend

    /// Find the legend's box with the chart-element detector, on the picture itself: an old legend mark must not hide it.
    pub(crate) fn detect_legend(&mut self) -> bool {
        let Some(img) = self.image.clone() else { return false };
        let found = match &self.extraction.inputs.readers {
            None => Err(NO_READER.into()),
            Some(r) => r.elements(&img),
        };
        match found.map(|d| legend_from_detections(&d).map(|frame| whole_legend(&d, frame))) {
            Err(e) => self.extraction.said.refusal = Some(e),
            Ok(None) => self.extraction.said.refusal = Some("No legend could be found on this figure - mark it with Mark legend.".into()),
            Ok(Some(rect)) => {
                self.session.set_legend_region(rect);
                return true;
            }
        }
        false
    }

    // ---------------------------------------------------------------- Auto-extract all series

    /// Read every series the legend names, each with the tool that suits it, into a series of its name.
    pub(crate) fn auto_extract(&mut self) -> bool {
        self.extraction.said.auto = None;
        // looked at whole, before anything is taken out of it
        self.extraction.scattered = self.looks_scattered();
        // the figure's gridlines are no series: they are taken out for as long as this runs
        let whole = self.image.clone();
        if let Some(bare) = self.without_the_grid() {
            self.image = Some(bare);
        }
        // nor are the words printed in the plot
        self.extraction.seen_with_words = None;
        if let Some((bare, markers)) = self.without_the_words() {
            self.image = Some(bare);
            self.extraction.seen_with_words = markers;
        }
        let done = self.auto_extract_in();
        self.image = whole;
        match done {
            Ok(()) => true,
            Err(why) => {
                self.extraction.other_bubbles.clear();
                self.extraction.every_bubble = false;
                self.extraction.said.refusal = Some(why);
                false
            }
        }
    }

    /// The series to read: from the legend, or with none from the bars or the inks themselves.
    fn entries_to_read(&mut self, img: &Raster, legend: Option<DataArea>) -> Result<(Vec<LegendEntry>, Vec<Option<ErrorBarsSeen>>), String> {
        let bare = |e: Vec<LegendEntry>| {
            let none = e.iter().map(|_| None).collect();
            (e, none)
        };
        let Some(legend) = legend else {
            let seen = self.reading_image().ok_or("Load an image first.")?;
            if self.reads_mosaic() || self.reads_bubbles() || self.reads_boxes() {
                let (mut colors, what) = if self.reads_boxes() {
                    let (colors, one) = self.box_colors(&seen);
                    self.extraction.every_bubble = one;
                    (colors, match self.session.tuple_noun() { "candle" => "candles", "row" => "rows with a marker", _ => "boxes" })
                } else if self.reads_bubbles() { (crate::bubbles::bubble_colors(&self.bubbles_read(&seen)), "bubbles") } else { (mosaic_colors(&self.tiles_on(&seen)), "tiles") };
                if colors.is_empty() {
                    return Err(format!("No {what} were found in the data area - pick a color with Color trace, or mark the legend (Legend, 3)."));
                }
                if self.session.color_is_value() {
                    colors.truncate(1);
                }
                let entry = |c: Rgb| LegendEntry { name: String::new(), colour: Some(c), sample: Some(plottracer_engine::legend_read::SampleKind::Swatch), text_box: Box { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 }, sample_box: None };
                return Ok(bare(colors.into_iter().map(entry).collect()));
            }
            if self.session.get_config().auto_extract_kind == Some(AutoExtractKind::BoundingBox) {
                let bars = if self.drawing().is_some() { None } else { self.bars_on_figure() };
                let bars = bars.ok_or("The bar detector could not run on this figure, and no legend is marked - pick each bar color with Color trace, or mark the legend (Legend, 3).")?;
                let entries = group_entries(&bar_groups(&self.bar_plot(&seen).bars(&bars), self.session.is_rotated_bar(), &seen.rgba, seen.width, seen.height));
                if entries.is_empty() {
                    return Err("No bars were found on this figure, and no legend is marked - pick each bar color with Color trace, or mark the legend (Legend, 3).".into());
                }
                return Ok(bare(entries));
            }
            // the inks inside the data area; a spider's own web says where it is
            let area = self.session.get_data_area().or_else(|| {
                let web = self.search_region().filter(|_| matches!(self.session.get_axes(), Some(AnyAxes::Spider(_))))?;
                Some(DataArea { x: web.x, y: web.y, width: web.width, height: web.height })
            });
            let area = area.ok_or("Mark the data area or the legend first (Calibration) - with no legend, Auto-extract reads the inks inside the data area.")?;
            let inks = entries_from_inks(&seen.rgba, seen.width, seen.height, AreaRect { x: area.x, y: area.y, width: area.width, height: area.height });
            if inks.is_empty() {
                // each point may have a color of its own, too little of it to be found by: the markers seen still say
                if self.session.get_config().id == "xy" && self.extraction.inputs.readers.is_some() {
                    return Ok((Vec::new(), Vec::new()));
                }
                return Err(NO_INK.into());
            }
            return Ok(inks.into_iter().map(|i| (i.entry, i.error_bars)).unzip());
        };
        let bx = as_box(&legend);
        let entries = self.drawing().map(|d| read_legend_from_drawing(&d.placed, &d.text, &bx)).unwrap_or_default();
        if !entries.is_empty() {
            return Ok(bare(entries));
        }
        Ok(bare(self.legend_entries(img, legend)?))
    }

    /// What the legend names, each with its color.
    pub(crate) fn legend_entries(&mut self, img: &Raster, legend: DataArea) -> Result<Vec<LegendEntry>, String> {
        let bx = as_box(&legend);
        // the picture itself: the legend is masked for every reader, never for its own read
        let parts = self.parts_on_figure();
        let readers = self.extraction.inputs.readers.clone().ok_or(NO_READER)?;
        let grown = |b: &Box, by: f64| CropRect { x: b.x0 - by, y: b.y0 - by, width: b.x1 - b.x0 + 2.0 * by, height: b.y1 - b.y0 + 2.0 * by };
        let mut seen_alone: Option<Vec<LegendEntry>> = None;
        // the detector sees each name and its sample: each name is read alone, so two are never run together
        if let Some(pairs) = parts.as_ref().and_then(|p| legend_pairs(p, &bx, &img.rgba, img.width, img.height)) {
            // all of them asked before the first is judged: a browser answers what one go has asked together
            let read: Vec<_> = pairs.iter().map(|(name, _)| readers.words(img, &grown(name, 2.0), false)).collect();
            let names: Vec<String> = read.into_iter().map(|w| w.map(|w| name_of(&w))).collect::<Result<_, _>>()?;
            if names.iter().all(|n| !n.is_empty()) {
                let missed = more_in_legend(&pairs, &bx, &img.rgba, img.width, img.height);
                let entries: Vec<LegendEntry> = names.into_iter().zip(pairs).map(|(n, (name, sample))| entry_of(n, name, sample, &img.rgba, img.width, img.height)).collect();
                if !missed {
                    return Ok(entries);
                }
                seen_alone = Some(entries);
            }
        }
        // a sample is not text: left in, a swatch is read as a letter of the name beside it
        let samples: Vec<CropRect> = parts.map(|p| sample_boxes(&p)).unwrap_or_default().iter().map(|b| grown(b, 1.0)).collect();
        let bare_names = Raster { rgba: with_masks_blanked(&img.rgba, img.width, img.height, &samples), width: img.width, height: img.height };
        let words = readers.words(&bare_names, &grown(&bx, 0.0), true)?;
        // a read word's box can reach a pixel past the legend it was read in
        let around = as_box(&DataArea { x: bx.x0 - 3.0, y: bx.y0 - 3.0, width: bx.x1 - bx.x0 + 6.0, height: bx.y1 - bx.y0 + 6.0 });
        let whole = read_legend_from_pixels(&words, &img.rgba, img.width, img.height, &around);
        // an entry the detector missed: the legend read as a whole has it, or it is as good as it was
        let colored = |e: &[LegendEntry]| e.iter().filter(|e| e.colour.is_some()).count();
        Ok(seen_alone.filter(|s| colored(s) >= colored(&whole)).unwrap_or(whole))
    }

    /// The picture without the gridlines of its plot, where it has any and lines are looked for on it.
    fn without_the_grid(&self) -> Option<Arc<Raster>> {
        if self.drawing().is_some() || !matches!(self.session.get_config().id, "xy" | "categorical") {
            return None;
        }
        let img = self.image.clone()?;
        let r = self.region_box(img.width, img.height);
        let area = Area { x0: r.x0.max(0.0) as usize, y0: r.y0.max(0.0) as usize, x1: r.x1.max(0.0).ceil() as usize, y1: r.y1.max(0.0).ceil() as usize };
        let paper = paper_colour(&img.rgba, img.width, img.height);
        let grid = find_plot_grid(&img.rgba, img.width, img.height, paper, area, self.extraction.scattered == Some(true));
        note("gridlines taken out", || json!({ "level": grid.level, "upright": grid.upright }));
        if grid == PlotGrid::default() {
            return None;
        }
        Some(Arc::new(Raster { rgba: without_plot_grid(&img.rgba, img.width, img.height, paper, area, &grid), width: img.width, height: img.height }))
    }

    /// Whether the figure is a scatter plot, by the look of all of it; None where that does not say.
    fn looks_scattered(&self) -> Option<bool> {
        if self.drawing().is_some() || self.session.get_config().id != "xy" {
            return None;
        }
        let p = self.extraction.inputs.readers.as_ref()?.scatter(self.image.as_ref()?).ok()?;
        note("looks like a scatter plot", || json!(p));
        (p >= A_SCATTER_PLOT || p < A_LINE_CHART).then_some(p >= A_SCATTER_PLOT)
    }

    /// The picture without the words printed in its plot, where lines and points are looked for on it, and the markers seen
    /// before they were taken out. One the reader cannot say anything about stays as it is.
    fn without_the_words(&self) -> Option<(Arc<Raster>, Option<Vec<SeenMarker>>)> {
        if self.drawing().is_some() || !matches!(self.session.get_config().id, "xy" | "categorical") {
            return None;
        }
        let img = self.image.clone()?;
        let readers = self.extraction.inputs.readers.clone()?;
        let r = self.region_box(img.width, img.height);
        let plot = CropRect { x: r.x0, y: r.y0, width: r.x1 - r.x0, height: r.y1 - r.y0 };
        let turned = crop_for_ocr(&img.rgba, img.width, img.height, &plot, 1).map(|t| Raster { rgba: t.data, width: t.width, height: t.height });
        // all asked before the first is looked at: a browser answers what one go has asked together
        let lying = readers.words(&img, &plot, false);
        let upright = turned.as_ref().map(|t| readers.words(t, &CropRect { x: 0.0, y: 0.0, width: t.width as f64, height: t.height as f64 }, false));
        let seen = readers.markers(&img).ok();
        let mut words: Vec<(OcrWord, bool)> = lying.ok()?.into_iter().filter(|w| is_word(&w.text)).map(|w| (w, false)).collect();
        let tall = turned.map_or(0.0, |t| t.width as f64);
        for mut w in upright.and_then(Result::ok).unwrap_or_default() {
            // what lies is read as strokes and signs on its side
            let letters: std::collections::BTreeSet<char> = w.text.chars().filter(char::is_ascii_alphabetic).collect();
            if letters.len() >= 3 && is_word(&w.text) {
                let b = w.bbox;
                w.bbox = Box { x0: r.x0 + b.y0, y0: r.y0 + tall - b.x1, x1: r.x0 + b.y1, y1: r.y0 + tall - b.x0 };
                words.push((w, true));
            }
        }
        words.retain(|(w, up)| if *up { may_be_print(w.bbox.x1 - w.bbox.x0, r.x1 - r.x0) } else { may_be_print(w.bbox.y1 - w.bbox.y0, r.y1 - r.y0) });
        // a legend's names are read where they stand
        let masks = self.mask_boxes(0.0);
        words.retain(|(w, _)| !masks.iter().any(|m| w.bbox.x0 < m.x1 && w.bbox.x1 > m.x0 && w.bbox.y0 < m.y1 && w.bbox.y1 > m.y0));
        note("words in the plot", || json!(words.iter().map(|(w, up)| (&w.text, up, w.bbox.x0, w.bbox.y0, w.bbox.x1, w.bbox.y1)).collect::<Vec<_>>()));
        if words.is_empty() {
            return None;
        }
        let whole = |v: f64| v.max(0.0) as usize;
        let boxes: Vec<(Area, bool)> = words.iter().map(|(w, up)| (Area { x0: whole(w.bbox.x0), y0: whole(w.bbox.y0), x1: whole(w.bbox.x1.ceil()), y1: whole(w.bbox.y1.ceil()) }, *up)).collect();
        let markers: Vec<[f64; 2]> = seen.iter().flatten().filter(|m| m.score >= SURE_MARKER).map(|m| [m.x, m.y]).collect();
        let paper = paper_colour(&img.rgba, img.width, img.height);
        let bare = Raster { rgba: without_words(&img.rgba, img.width, img.height, paper, &boxes, &markers), width: img.width, height: img.height };
        Some((Arc::new(bare), seen))
    }

    fn auto_extract_in(&mut self) -> Result<(), String> {
        let img = self.image.clone().ok_or("Open an image first.")?;
        if self.session.get_axes().is_none() {
            return Err("Calibrate the axes first - Auto-extract gives the series their values from the calibration.".into());
        }
        // where a color is a value, no legend tells the series apart
        let legend = self.session.get_legend_region().filter(|_| !self.session.color_is_value());
        self.extraction.every_bubble = false;
        let (mut entries, mut error_bars) = self.entries_to_read(&img, legend)?;
        if self.reads_bubbles() && legend.is_some() {
            // the circles of the size key are no series
            let mut size = plottracer_engine::bubbles::told_by_size(&entries).into_iter();
            entries.retain(|_| !size.next().unwrap_or_default());
            error_bars.truncate(entries.len());
            if entries.is_empty() {
                (entries, error_bars) = self.entries_to_read(&img, None)?;
            }
        }
        if legend.is_none() {
            if let Some(AnyAxes::Spider(axes)) = self.session.get_axes() {
                let region = self.search_region();
                let colors: Vec<Option<[f64; 3]>> = entries.iter().map(|e| e.colour.map(|c| c.map(f64::from))).collect();
                let mut series = inks_that_are_series(&img.rgba, img.width, img.height, axes, &colors, self.extraction.inputs.tolerance, region.as_ref()).into_iter();
                let mut also = series.clone();
                entries.retain(|_| series.next().unwrap_or(true));
                error_bars.retain(|_| also.next().unwrap_or(true));
            }
        }
        // as they were seen among the words: a letter left alone by them looks like a marker
        let mut markers = self.extraction.seen_with_words.take().map(Ok);
        let by_markers = entries.len();
        if legend.is_none() {
            self.lines_in_pieces(&img, &mut entries, &error_bars, &mut markers);
            for (colour, b) in self.colors_of_the_markers(&img, &entries, &mut markers) {
                entries.push(LegendEntry { name: String::new(), colour: Some(colour), sample: Some(plottracer_engine::legend_read::SampleKind::Marker), text_box: b, sample_box: None });
                error_bars.push(None);
            }
        }
        if entries.is_empty() {
            return Err(NO_INK.into());
        }
        note("series to read", || {
            let of = |e: &LegendEntry| json!({ "name": e.name, "color": e.colour, "sample": e.sample.map(|s| s.as_str()), "name box": e.text_box, "sample box": e.sample_box });
            json!({ "legend": legend.map(|l| [l.x, l.y, l.width, l.height]), "entries": entries.iter().map(of).collect::<Vec<_>>() })
        });
        let elsewhere = self.on_the_other_axis(&img, legend, &mut entries, &mut error_bars)?;
        self.extraction.other_bubbles = if self.reads_bubbles() || self.reads_mosaic() || self.reads_boxes() { entries.iter().filter_map(|e| e.colour).collect() } else { Vec::new() };
        self.extraction.every_bubble |= self.session.color_is_value();
        let key_said = self.key_from_legend();
        // a bar's sample is a swatch, whose fill says it
        if self.drawing().is_none() && !matches!(self.session.get_config().auto_extract_kind, Some(AutoExtractKind::BoundingBox | AutoExtractKind::Boxes)) {
            tell_apart_by_second_ink(&mut entries, &img.rgba, img.width, img.height);
        }
        let by_fill = self.bars_by_fill(&entries);
        let boxes = self.boxes_by_fill(&entries);
        // told apart by their fill, no two entries are one ink to the plan
        let told_apart = |(i, e): (usize, &LegendEntry)| LegendEntry { colour: Some([1000.0 * i as f64, 0.0, 0.0]), ..e.clone() };
        // but one with no name goes back into the series of its color, so it keeps that
        let planned = if boxes.is_some() || (by_fill.is_some() && legend.is_some()) { entries.iter().enumerate().map(told_apart).collect() } else { entries.clone() };
        let plan = plan_auto_extract(&self.session.auto_extract_config(), &planned, &self.session.plan_series());
        note("plan", || json!(plan.iter().map(|s| format!("{s:?}")).collect::<Vec<_>>()));
        if plan.is_empty() {
            return Err("No series could be read from the legend - check the legend is marked round its entries, or use the tools below one series at a time.".into());
        }
        let bars = match self.session.get_config().auto_extract_kind {
            // the detector is not asked about a figure whose bars are in its drawing
            Some(AutoExtractKind::BoundingBox) if self.drawing().is_some() || self.reads_mosaic() || self.reads_bubbles() => Vec::new(),
            Some(AutoExtractKind::BoundingBox) => self.bars_on_figure().unwrap_or_default(),
            _ => Vec::new(),
        };
        let mut run = AutoRun {
            into_of: plan
                .iter()
                .map(|st| match st {
                    AutoExtractStep::Read { into: ReadInto::Series(i), .. } => Some(*i),
                    _ => None,
                })
                .collect(),
            said: vec![None; entries.len()],
            places: Vec::new(),
            read_any: false,
            lines_read: false,
            any_places: false,
            markers,
            by_markers,
            scatter_plot: self.extraction.scattered,
            no_data: 0,
            entries,
            error_bars,
            plan,
            bars,
            img,
            elsewhere: elsewhere.0,
        };
        let there_before: Vec<String> = self.session.get_dataset_infos().into_iter().filter(|d| d.point_count > 0).map(|d| d.name).collect();
        // what an earlier reading left to check was about series that are read again now
        self.extraction.places.clear();
        match (by_fill, boxes) {
            (Some(read), _) => self.auto_bars(&mut run, read),
            (_, Some(read)) => self.auto_boxes(&mut run, read),
            _ => (0..run.plan.len()).for_each(|n| self.auto_step(&mut run, n)),
        }
        self.leave_out_floating(&mut run);
        self.numbers_on_the_bars(&mut run);
        self.say_no_bar(&mut run);
        self.once_only(&mut run);
        self.clear_left_out(&mut run);
        self.at_the_names(&mut run);
        self.name_tiles();
        self.say_bands(&mut run, &there_before);
        append_places(&mut self.extraction.places, std::mem::take(&mut run.places));
        let mut said: Vec<String> = run.said.into_iter().flatten().chain(elsewhere.1).collect();
        match run.no_data {
            0 => {}
            1 => said.push("One more color is drawn in the plot, with no markers and no line across it. It was taken for names or outlines, not data; Find lines or Color trace reads it all the same.".into()),
            n => said.push(format!("{n} more colors are drawn in the plot, with no markers and no line across it. They were taken for names or outlines, not data; Find lines or Color trace reads them all the same.")),
        }
        if let Some(Err(why)) = &run.markers {
            said.push(format!("The markers were not looked at ({}): what has one color was told apart without them.", why.trim_end_matches('.')));
        }
        said.push(auto_extract_footer(run.any_places));
        // a figure read from its own drawing was not read off its colors
        if run.read_any && self.can_check() && self.drawing().is_none() {
            let img = run.img.clone();
            let seen = match run.markers.take() {
                Some(seen) => seen.ok(),
                None => self.extraction.inputs.readers.clone().and_then(|r| r.markers(&img).ok()),
            };
            self.extraction.said.check = Some(self.check_against(&img, seen.as_deref()));
        }
        note("markers seen", || json!(run.markers.as_ref().and_then(|m| m.as_ref().ok()).map(|m| m.iter().map(|m| [m.x, m.y, m.width, m.score]).collect::<Vec<_>>())));
        self.extraction.other_bubbles.clear();
        self.extraction.every_bubble = false;
        if self.has_names_axis() {
            said.extend(self.read_axis_names());
        }
        let no_key = key_said.is_none();
        said.extend(key_said);
        if self.reads_bubbles() && no_key && run.read_any && self.session.size_scale().is_none() {
            said.push(self.no_key_yet().trim().into());
        }
        self.extraction.said.auto = Some(said);
        if !run.read_any {
            self.extraction.said.refusal = Some("No series could be read: none of the legend\u{2019}s colors was found inside the data area.".into());
        }
        Ok(())
    }

    /// On a figure with a value axis on either side, the series drawn in the ink of the other one are left out: their
    /// colors, and what is said of them. A series whose axis the figure does not tell by color stays.
    fn on_the_other_axis(&self, img: &Raster, legend: Option<DataArea>, entries: &mut Vec<LegendEntry>, bars: &mut Vec<Option<ErrorBarsSeen>>) -> Result<(Vec<Rgb>, Vec<String>), String> {
        let (Some(side), Some(plot)) = (self.extraction.inputs.value_side, self.session.get_data_area()) else { return Ok(Default::default()) };
        let colors: Vec<Rgb> = entries.iter().filter_map(|e| e.colour).collect();
        let sides = axis_in_the_ink_of(&img.rgba, img.width, img.height, as_box(&plot), legend.map(|l| as_box(&l)), &colors);
        let mut of = sides.into_iter();
        let other: Vec<bool> = entries.iter().map(|e| e.colour.and_then(|_| of.next().flatten()).is_some_and(|s| s != side)).collect();
        let there = if side == AxisSide::Left { "right" } else { "left" };
        let gone: Vec<&LegendEntry> = entries.iter().zip(&other).filter(|(_, o)| **o).map(|(e, _)| e).collect();
        let inks = gone.iter().filter_map(|e| e.colour).collect();
        let said = gone.iter().map(|e| format!("{}: read on the axis at the {there}, which has its color.", if e.name.is_empty() { "One series" } else { &e.name })).collect();
        if gone.len() == entries.len() {
            return Err(format!("Every series here has the color of the axis at the {there}, so none is read on this one."));
        }
        let (mut a, mut b) = (other.iter(), other.iter());
        entries.retain(|_| !a.next().unwrap_or(&false));
        bars.retain(|_| !b.next().unwrap_or(&false));
        Ok((inks, said))
    }

    /// The colors of a scatter plot's markers that no entry has: one marker does not spread over the plot, as an ink must to
    /// be found by itself.
    fn colors_of_the_markers(&mut self, img: &Raster, entries: &[LegendEntry], markers: &mut Option<Result<Vec<SeenMarker>, String>>) -> Vec<(Rgb, Box)> {
        if self.drawing().is_some() || self.session.get_config().id != "xy" {
            return Vec::new();
        }
        let known: Vec<Rgb> = entries.iter().filter_map(|e| e.colour).collect();
        self.with_the_markers(img, markers, |seen, shared| marker_inks(seen, shared, &known)).unwrap_or_default()
    }

    /// What `ask` finds in the markers seen on the picture; None where they cannot be looked for.
    fn with_the_markers<T>(&mut self, img: &Raster, markers: &mut Option<Result<Vec<SeenMarker>, String>>, ask: impl FnOnce(&[SeenMarker], &Shared) -> T) -> Option<T> {
        let readers = self.extraction.inputs.readers.clone()?;
        let seen = markers.get_or_insert_with(|| readers.markers(img)).as_ref().ok()?;
        let shared = Shared {
            rgba: &img.rgba,
            width: img.width,
            height: img.height,
            paper: paper_colour(&img.rgba, img.width, img.height),
            region: self.region_box(img.width, img.height),
            not_data: &self.mask_boxes(0.0),
            ink: [0.0; 3],
            other_inks: &[],
            samples: &[],
            other_samples: &[],
        };
        Some(ask(seen, &shared))
    }

    /// A thin line falls to pieces in a compressed picture, and its pieces are as small as markers: where no marker
    /// of its color is seen, it is looked for as a line; the color with the most ink also where most of it is in none, as a
    /// letter in the plot can pass for one. Never on a scatter plot, where such an ink is names and outlines.
    fn lines_in_pieces(&mut self, img: &Raster, entries: &mut [LegendEntry], bars: &[Option<ErrorBarsSeen>], markers: &mut Option<Result<Vec<SeenMarker>, String>>) {
        use plottracer_engine::legend_read::SampleKind;
        if self.drawing().is_some() || self.session.get_config().id != "xy" {
            return;
        }
        let known = self.extraction.scattered;
        for (n, (e, _)) in entries.iter_mut().zip(bars).enumerate().filter(|(_, (e, b))| e.sample == Some(SampleKind::Marker) && b.is_none()) {
            let Some(ink) = e.colour else { continue };
            let share = self.with_the_markers(img, markers, |seen, shared| (share_in_markers(seen, &Shared { ink, ..*shared }), a_scatter_plot(seen, shared)));
            let share = share.map(|(s, by_markers)| (s, known.unwrap_or(by_markers)));
            if share.is_some_and(|(s, scatter_plot)| !scatter_plot && s <= if n > 0 { 0.0 } else { MOSTLY_LINE }) {
                e.sample = Some(SampleKind::Line);
            }
        }
    }

    /// Markers in two shades of a color, a rim and a middle, are read once for each: of two series nobody named that stand
    /// on the same places, the one with fewer points goes.
    fn once_only(&mut self, run: &mut AutoRun) {
        if run.scatter_plot != Some(true) {
            return;
        }
        let unnamed: Vec<usize> = (0..run.entries.len()).filter(|&e| run.entries[e].name.is_empty() && run.said[e].is_some()).collect();
        for (k, &entry) in unnamed.iter().enumerate() {
            let of = |s: &Self, e: usize| {
                let name = run.name(e);
                let i = s.session.all_series().iter().position(|d| d.name == name)?;
                (s.session.found_line_id(i as i64).is_none()).then(|| (i, s.session.all_series()[i].all_points().iter().map(|p| (p.x, p.y)).collect::<Vec<_>>()))
            };
            let Some((i, mine)) = of(self, entry).filter(|m| !m.1.is_empty()) else { continue };
            let again = unnamed.iter().enumerate().filter(|(o, _)| *o != k).filter_map(|(o, &e)| Some((o, of(self, e)?.1))).any(|(o, other)| {
                let on = mine.iter().filter(|p| other.iter().any(|q| (p.0 - q.0).hypot(p.1 - q.1) <= 3.0)).count();
                on * 5 >= mine.len() * 4 && (other.len() > mine.len() || (other.len() == mine.len() && o < k))
            });
            if again {
                self.session.set_active_dataset(i as i64);
                self.session.clear_points();
                run.said[entry] = None;
                if self.session.series_count() > 1 {
                    self.session.remove_dataset(i as i64);
                    after_removal(&mut run.into_of, i);
                }
            }
        }
    }

    /// The only series there is cannot be removed when its color turns out to be no data: once others are read, it is.
    fn clear_left_out(&mut self, run: &mut AutoRun) {
        if run.no_data == 0 || !run.read_any {
            return;
        }
        for entry in 0..run.entries.len() {
            let name = run.name(entry);
            let empty = self.session.all_series().iter().position(|d| d.name == name && d.all_points().is_empty());
            if let Some(i) = empty.filter(|_| run.said[entry].is_none() && self.session.series_count() > 1) {
                self.session.remove_dataset(i as i64);
                after_removal(&mut run.into_of, i);
            }
        }
    }

    /// Lines over categories: what the figure gives is where each stands at each name, so that is what is kept of a
    /// line that was traced.
    fn at_the_names(&mut self, run: &mut AutoRun) {
        if self.session.get_config().id != "categorical" {
            return;
        }
        let Some((dividers, along, _)) = self.label_frame(LabelTarget::Category) else { return };
        let x = along == plottracer_engine::ocr_words_to_ticks::Along::X;
        let on_axis = |p: (f64, f64)| if x { p } else { (p.1, p.0) };
        let mut places: Vec<f64> = dividers.windows(2).map(|w| (on_axis(w[0]).0 + on_axis(w[1]).0) / 2.0).collect();
        places.sort_by(f64::total_cmp);
        let Some(band) = places.windows(2).map(|w| w[1] - w[0]).reduce(f64::min) else { return };
        let active = self.session.get_active_dataset_index();
        for entry in 0..run.entries.len() {
            let name = run.name(entry);
            let mine = |of: &str| of == name || of.strip_prefix(name.as_str()).and_then(|r| r.strip_prefix(' ')).is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()));
            let of: Vec<usize> = (0..self.session.series_count()).filter(|&i| mine(&self.session.all_series()[i].name)).collect();
            if run.said[entry].is_none() || !of.iter().any(|&i| self.session.found_line_id(i as i64).is_some()) {
                continue;
            }
            let mut lines: Vec<Vec<(f64, f64)>> = of.iter().map(|&i| self.session.all_series()[i].all_points().iter().map(|p| on_axis((p.x, p.y))).collect()).collect();
            // where the line is in pieces, the longest that has the place says it
            lines.sort_by_key(|l| std::cmp::Reverse(l.len()));
            let at: Vec<(f64, f64)> = places.iter().filter_map(|&c| Some(on_axis((c, lines.iter().find_map(|l| height_at(l, c, band * AT_A_NAME))?)))).collect();
            let Some(&into) = of.first().filter(|_| !at.is_empty()) else { continue };
            self.session.set_active_dataset(into as i64);
            self.session.clear_points();
            self.session.add_segment_fill_points(&at);
            for &i in of[1..].iter().rev() {
                self.session.remove_dataset(i as i64);
                after_removal(&mut run.into_of, i);
            }
            run.said[entry] = Some(format!("{name}: {} of {} categories", at.len(), places.len()));
            // where its pieces met is no question any more
            self.extraction.places.clear();
        }
        let last = self.session.series_count() - 1;
        self.session.set_active_dataset(active.min(last) as i64);
    }

    /// What was read as a bar and stands neither on the baseline nor in a stack is taken out again, and listed.
    /// Asked once every series is read, as a stack's bars stand on another series'.
    fn leave_out_floating(&mut self, run: &mut AutoRun) {
        let Some(line) = self.session.baseline_pixel_for_detect().filter(|_| self.drawing().is_none()) else { return };
        let rotated = self.session.is_rotated_bar();
        let mut whose: Vec<Option<(usize, usize, usize)>> = Vec::new();
        let mut boxes: Vec<BarBox> = Vec::new();
        for entry in 0..run.entries.len() {
            let name = run.name(entry);
            let Some(series) = self.session.all_series().iter().position(|d| d.name == name).filter(|_| run.said[entry].is_some()) else { continue };
            for row in self.session.get_tuple_rows(Some(series)) {
                if let (Some(Some(a)), Some(Some(b))) = (row.points.first(), row.points.get(1)) {
                    whose.push(Some((entry, series, row.tuple_index)));
                    boxes.push(BarBox { start: Point2D { x: a.px, y: a.py }, end: Point2D { x: b.px, y: b.py } });
                }
            }
        }
        // a stack may stand on a bar that no series was given
        for b in with_detected_bars(&[], &self.bars_on_figure().unwrap_or_default(), |_| true, |_| true, |b| *b) {
            whose.push(None);
            boxes.push(b);
        }
        let (long, axis) = match self.session.get_data_area() {
            Some(a) if rotated => (a.width, CategoryAxis::Y),
            Some(a) => (a.height, CategoryAxis::X),
            None => (0.0, if rotated { CategoryAxis::Y } else { CategoryAxis::X }),
        };
        let stands = standing_bars(&boxes, axis, line.at_pixel, v8::max(LOOSE_EDGE, 0.01 * long));
        let mut floating: Vec<(usize, usize, usize, BarBox)> = whose.iter().zip(&stands).zip(&boxes).filter(|((_, s), _)| !**s).filter_map(|((w, _), b)| w.map(|(e, s, t)| (e, s, t, *b))).collect();
        floating.sort_by_key(|f| std::cmp::Reverse((f.0, f.2)));
        let active = self.session.get_active_dataset_index();
        for of_one in floating.chunk_by(|a, b| a.0 == b.0) {
            let (entry, series, _, first) = of_one[of_one.len() - 1];
            self.session.set_active_dataset(series as i64);
            of_one.iter().for_each(|f| self.session.drop_tuple(f.2 as i64));
            let (name, points) = (run.name(entry), self.points_in(&[series]));
            if points == 0 {
                run.not_read(entry, format!("{name}: nothing of its color stands on the baseline or in a stack, so no bar was read. Pick its color from the figure with Color trace."));
                continue;
            }
            run.said[entry] = Some(auto_extract_line(&name, &ReadCounts { points: points as f64, lines: None, gaps: None, shapes: self.shapes_in(series) }));
            let text = match of_one.len() {
                1 => format!("A shape here in {name}\u{2019}s color was left out: it stands neither on the baseline nor in a stack. If it is a bar, pick {name} in the series list and drag a box over it with Place points."),
                n => format!("{n} shapes in {name}\u{2019}s color, this one among them, were left out: they stand neither on the baseline nor in a stack. If one is a bar, pick {name} in the series list and drag a box over it with Place points."),
            };
            run.places.push(LinePlace::new(PlaceSort::Shape, [(first.start.x + first.end.x) / 2.0, (first.start.y + first.end.y) / 2.0], text));
            run.any_places = true;
        }
        self.session.set_active_dataset(active as i64);
    }

    /// The number printed on a bar is its value where it is what is drawn; where it is not, both are said. A zero printed
    /// where there is no bar is one of no height.
    fn numbers_on_the_bars(&mut self, run: &mut AutoRun) {
        if self.session.get_config().auto_extract_kind != Some(AutoExtractKind::BoundingBox) || self.reads_mosaic() || self.reads_bubbles() || !run.read_any {
            return;
        }
        let (Some(img), Some(readers)) = (self.reading_image(), self.extraction.inputs.readers.clone()) else { return };
        let Some(AnyAxes::Bar(axes)) = self.session.get_axes().cloned() else { return };
        let (area, lying) = (self.region_box(img.width, img.height), self.session.is_rotated_bar());
        let along = |v: f64| {
            let p = axes.data_to_pixel(v);
            if lying { p.0 } else { p.1 }
        };
        let foot = self.session.baseline_pixel_for_detect().map_or_else(|| along(0.0), |l| l.at_pixel);
        let names: Vec<String> = (0..run.entries.len()).filter(|&e| run.said[e].is_some()).map(|e| run.name(e)).collect();
        let series: Vec<usize> = (0..self.session.series_count()).filter(|&i| names.contains(&self.session.all_series()[i].name)).collect();
        let (mut of, mut bars) = (Vec::new(), Vec::new());
        for &s in &series {
            for r in self.session.get_tuple_rows(Some(s)) {
                let (Some(Some(a)), Some(Some(b)), Some(value)) = (r.points.first(), r.points.get(1), r.derived) else { continue };
                let ((c0, v0), (c1, v1)) = if lying { ((a.py, a.px), (b.py, b.px)) } else { ((a.px, a.py), (b.px, b.py)) };
                let (from, to) = if (v0 - foot).abs() <= (v1 - foot).abs() { (v0, v1) } else { (v1, v0) };
                bars.push(DrawnBar { across: (c0.min(c1), c0.max(c1)), from, to, covered: false });
                of.push((s, r.tuple_index, value));
            }
        }
        if bars.is_empty() {
            return;
        }
        let far = |b: &DrawnBar| (b.to - foot).abs();
        for i in 0..bars.len() {
            bars[i].covered = bars.iter().any(|o| one_column(o.across, bars[i].across) && far(o) > far(&bars[i]) + 1.0 && (o.to - foot) * (bars[i].to - foot) > 0.0);
        }
        let whole = CropRect { x: 0.0, y: 0.0, width: img.width as f64, height: img.height as f64 };
        let words = readers.words(&img, &whole, false).unwrap_or_default();
        let numbers: Vec<NumberAt> = words.iter().filter_map(|w| NumberAt::read(&w.text, Box { x0: w.bbox.x0, y0: w.bbox.y0, x1: w.bbox.x1, y1: w.bbox.y1 })).collect();
        let long = if lying { area.x1 - area.x0 } else { area.y1 - area.y0 };
        // one that stands on another has its own length for its value
        let end_of = |i: usize, v: f64| if (bars[i].from - foot).abs() > LOOSE_EDGE { bars[i].from + (along(v) - along(0.0)) } else { along(v) };
        let read = numbers_on_bars(&bars, &numbers, lying, long, end_of);
        note("numbers on the bars", || json!({ "printed": numbers.iter().map(|n| (n.number.value, n.at.x0, n.at.y0)).collect::<Vec<_>>(), "read": read.as_ref().map(|r| (r.values.clone(), r.wrong.iter().map(|w| (w.0, w.1.value)).collect::<Vec<_>>(), r.zeros.clone())) }));
        let Some(read) = read else { return };
        for (&(s, t, _), v) in of.iter().zip(&read.values) {
            if let Some(v) = v {
                self.session.set_bar_value(s, t as i64, *v);
            }
        }
        let table = self.session.get_bar_category_table();
        let rounder = plottracer_core::model::display_precision::make_display_rounder(plottracer_engine::spreadsheet_model::SpreadsheetSession::axes(&*self.session));
        for (i, p) in &read.wrong {
            let (s, t, value) = of[*i];
            let at = self.session.category_of_tuple(s, t as i64);
            let of_series = if series.len() > 1 { format!("{}, ", self.session.all_series()[s].name) } else { String::new() };
            let who = at.and_then(|c| table.category_names.get(c)).map_or_else(|| "This bar".to_string(), |n| format!("{of_series}{n}"));
            let (c, v) = ((bars[*i].across.0 + bars[*i].across.1) / 2.0, bars[*i].to);
            let (drawn, sign) = (plottracer_core::model::math_functions::js::number_to_string(rounder.at_data(&[value], 0)), if p.percent { "%" } else { "" });
            run.places.push(LinePlace::new(PlaceSort::Check, if lying { [v, c] } else { [c, v] }, format!("{who} is drawn as {drawn}, and {}{sign} is printed on it.", p.value)));
            run.any_places = true;
        }
        // whose zero it is: of the one series that has no bar there
        for c in read.zeros {
            let (p, across) = if lying { ((foot, c), (area.y0, area.y1)) } else { ((c, foot), (area.x0, area.x1)) };
            if c < across.0 || c > across.1 {
                continue;
            }
            let Some(cat) = self.session.category_band_at(p.0, p.1) else { continue };
            let without: Vec<usize> = table.columns.iter().filter(|k| series.contains(&k.series_index) && k.tuple_indices.get(cat) == Some(&None)).map(|k| k.series_index).collect();
            let &[s] = &without[..] else { continue };
            let wide = bars.iter().map(|b| b.across.1 - b.across.0).fold(f64::INFINITY, f64::min) / 2.0;
            let ends = if lying { ((foot, c - wide), (foot, c + wide)) } else { ((c - wide, foot), (c + wide, foot)) };
            let active = self.session.get_active_dataset_index();
            self.session.set_active_dataset(s as i64);
            self.session.add_bar_detect_boxes(&[ends]);
            if let Some(r) = self.session.get_tuple_rows(Some(s)).last() {
                self.session.set_bar_value(s, r.tuple_index as i64, 0.0);
            }
            self.session.set_active_dataset(active as i64);
            if let Some(e) = (0..run.entries.len()).find(|&e| run.name(e) == self.session.all_series()[s].name) {
                run.said[e] = Some(auto_extract_line(&run.name(e), &ReadCounts { points: self.points_in(&[s]) as f64, lines: None, gaps: None, shapes: self.shapes_in(s) }));
            }
        }
    }

    /// A category where a series has no bar, though it has one at most of the others, or where none has: a bar of zero is
    /// drawn as nothing, and so is one that was not measured. Only the reader of the figure can say which.
    fn say_no_bar(&mut self, run: &mut AutoRun) {
        if self.session.get_config().auto_extract_kind != Some(AutoExtractKind::BoundingBox) || self.reads_mosaic() || self.reads_bubbles() || !run.read_any {
            return;
        }
        let (Some((dividers, along, at)), table) = (self.label_frame(LabelTarget::Category), self.session.get_bar_category_table()) else { return };
        let n = table.category_names.len();
        if dividers.len() != n + 1 {
            return;
        }
        let x = along == plottracer_engine::ocr_words_to_ticks::Along::X;
        let place = |i: usize| {
            let (a, b) = (dividers[i], dividers[i + 1]);
            if x { [(a.0 + b.0) / 2.0, at] } else { [at, (a.1 + b.1) / 2.0] }
        };
        let names: Vec<String> = (0..run.entries.len()).filter(|&e| run.said[e].is_some()).map(|e| run.name(e)).collect();
        let read: Vec<_> = table.columns.iter().filter(|c| names.contains(&c.series_name)).collect();
        let bare = |i: usize| read.iter().all(|c| c.tuple_indices[i].is_none());
        let none: Vec<usize> = (0..n).filter(|&i| bare(i)).collect();
        let mut say = |who: &str, of: &[usize]| {
            let Some(&first) = of.first() else { return };
            let which: Vec<&str> = of.iter().map(|&i| table.category_names[i].as_str()).collect();
            let text = format!("{who}{} bar was seen at {}. If the value is zero, pick the series in the series list and place its two points on the baseline.", if who.is_empty() { "No" } else { "no" }, which.join(", "));
            run.places.push(LinePlace::new(PlaceSort::Shape, place(first), text));
            run.any_places = true;
        };
        say("", &none);
        for c in &read {
            let missing: Vec<usize> = (0..n).filter(|&i| c.tuple_indices[i].is_none() && !none.contains(&i)).collect();
            if read.len() > 1 && missing.len() * 2 < n {
                say(&format!("{}: ", c.series_name), &missing);
            }
        }
    }

    /// A heatmap's record in one press: the grid the figure draws, where there is none yet, the names printed beside
    /// its columns and rows, where none is written yet, and every cell's value off the color key.
    pub(crate) fn auto_extract_cells(&mut self) -> bool {
        self.extraction.said.auto = None;
        self.restore_heatmap();
        let found = self.shown_grid().is_some() || self.find_grid();
        if !found || !self.read_cells() {
            let why = self.heatmap.error.clone().or_else(|| self.heatmap.note.as_ref().map(|n| n.0.clone()));
            self.extraction.said.refusal = Some(why.unwrap_or_else(|| "No grid was found on this figure.".into()));
            return false;
        }
        let (columns, rows) = self.shown_grid().map_or((0, 0), |g| (g.x_dividers.len() - 1, g.y_dividers.len() - 1));
        let mut said = vec![format!("{columns} \u{d7} {rows} grid"), self.heatmap.summary.clone()];
        let kinds = self.heatmap_kinds();
        for (target, wanted, noun, bands) in [(LabelTarget::Columns, kinds.x == AxisKind::Category, "Columns", columns), (LabelTarget::Rows, kinds.y == AxisKind::Category, "Rows", rows)] {
            let written = if target == LabelTarget::Columns { &self.heatmap.labels.x } else { &self.heatmap.labels.y };
            if !wanted || written.iter().any(|n| !n.is_empty()) {
                continue;
            }
            said.push(match self.printed_names(target) {
                Ok(names) => {
                    self.name_bands(target == LabelTarget::Columns, &names);
                    format!("{noun}: {} of {bands} names read - check them in the Cells table", names.len())
                }
                Err(why) => format!("{noun}: {why}"),
            });
        }
        self.extraction.said.auto = Some(said);
        true
    }

    /// The names beside each axis of names that has none yet; what to say of it.
    /// More than a quarter of the bubbles stand at no name of an axis: its names were miscounted, or it has none.
    fn stand_between_names(&self, axis: usize, names: usize) -> bool {
        let Some(axes) = self.session.get_axes() else { return false };
        let at: Vec<f64> = self.session.all_series().iter().flat_map(|s| s.all_points()).filter_map(|p| axes.as_axes().pixel_to_data(p.x, p.y).get(axis).copied()).collect();
        let off = at.iter().filter(|v| (*v - v.round()).abs() > 0.25 || v.round() < 1.0 || v.round() > names as f64).count();
        off * 4 > at.len()
    }

    fn read_axis_names(&mut self) -> Vec<String> {
        let mut said = Vec::new();
        for (axis, target, noun) in [(0, LabelTarget::Columns, "Columns"), (1, LabelTarget::Rows, "Rows")] {
            let Some(n) = self.session.names_along(axis) else { continue };
            if self.stand_between_names(axis, n) {
                let of = if axis == 0 { "X" } else { "Y" };
                said.push(format!("{noun}: many bubbles stand between the names. Check on the Calibration card that {of}1 is the first name, {of}2 the last, and how many there are."));
            }
            let empty: Vec<bool> = (0..n).map(|i| self.session.axis_name(axis, i).is_empty()).collect();
            if !empty.contains(&true) {
                continue;
            }
            said.push(match self.printed_names(target) {
                Ok(mut names) => {
                    // what stands there already was read, or typed
                    names.retain(|(i, _)| empty.get(*i) == Some(&true));
                    self.name_axis(axis == 0, &names);
                    let there = (0..n).filter(|&i| !self.session.axis_name(axis, i).is_empty()).count();
                    format!("{noun}: {there} of {n} names read - check them in the table")
                }
                Err(_) if empty.contains(&false) => continue,
                Err(why) => format!("{noun}: {why}"),
            });
        }
        said
    }

    /// The names printed beside the columns or the rows, each with the band it names.
    fn printed_names(&self, target: LabelTarget) -> Result<Vec<(usize, String)>, String> {
        const NONE: &str = "no names were found beside them; Read names, on the calibration card, reads them from a box you drag";
        let columns = target == LabelTarget::Columns;
        let (img, readers) = (self.reading_image().ok_or(NONE)?, self.extraction.inputs.readers.as_ref().ok_or(NO_READER)?);
        let edge = |t: LabelTarget| self.label_frame(t).ok_or(NONE);
        let ((across, _, bottom), (up, _, left)) = (edge(LabelTarget::Columns)?, edge(LabelTarget::Rows)?);
        let span = |v: Vec<f64>| (v.iter().copied().fold(f64::INFINITY, f64::min), v.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        let ((x0, x1), (y0, _)) = (span(across.iter().map(|p| p.0).collect()), span(up.iter().map(|p| p.1).collect()));
        let frame = DataArea { x: left, y: y0, width: x1 - x0, height: bottom - y0 };
        let labels: Vec<Box> = readers.elements(&img)?.iter().filter(|d| d.score >= DETECTION_AT && matches!(d.cls.as_str(), "x_tick_label" | "y_tick_label")).map(|d| d.r#box).collect();
        let row = category_label_row(&labels, &frame, if columns { CategorySide::Bottom } else { CategorySide::Left }).ok_or(NONE)?;
        let (dividers, along, axis_at) = edge(target)?;
        let rect = CropRect { x: row.x, y: row.y, width: row.width, height: row.height };
        let read = readers.names(&img, Band { rect, dividers, along, axis_at, angle_radians: None })?;
        let names: Vec<(usize, String)> = read.into_iter().map(|n| (n.category_index, js::trim(&n.text).to_string())).filter(|n| !n.1.is_empty()).collect();
        if names.is_empty() { Err(NONE.into()) } else { Ok(names) }
    }

    fn points_in(&self, series: &[usize]) -> usize {
        let infos = self.session.get_dataset_infos();
        series.iter().map(|&i| infos.get(i).map_or(0, |d| d.point_count)).sum()
    }

    /// The series this step reads into, empty and active, with its name and color.
    fn open_series(&mut self, run: &AutoRun, n: usize, name: &str, colour: Rgb) -> usize {
        let into = run.into_of[n].unwrap_or_else(|| self.session.add_dataset(None));
        self.session.set_active_dataset(into as i64);
        if self.points_in(&[into]) > 0 {
            self.session.clear_points();
        }
        if let Some(o) = self.session.outliers_series(into) {
            self.session.set_active_dataset(o as i64);
            self.session.clear_points();
            self.session.set_active_dataset(into as i64);
        }
        self.session.rename_dataset(into, name);
        self.session.set_dataset_color(into, colour);
        into
    }

    /// A bar is two corners in the record, and is said as one bar.
    fn shapes_in(&self, series: usize) -> Option<(f64, &'static str)> {
        matches!(self.session.get_export_shape(), ExportShape::Tuples | ExportShape::Bins | ExportShape::Tiles).then(|| {
            let rows = self.session.get_tuple_rows(Some(series));
            (rows.iter().filter(|r| r.points.iter().all(Option::is_some)).count() as f64, self.session.get_config().tuple_noun.unwrap_or("box"))
        })
    }

    fn auto_step(&mut self, run: &mut AutoRun, n: usize) {
        let (entry, name, colour, tool, shares) = match run.plan[n].clone() {
            // read with the entry whose ink it has, by its marker
            AutoExtractStep::Skip { entry, .. } if run.said[entry].is_some() => return,
            AutoExtractStep::Skip { entry, name, skip } => return run.not_read(entry, format!("{name}: {skip}")),
            // read by the step that reads its ink
            AutoExtractStep::ReadWith { .. } => return,
            AutoExtractStep::Read { entry, name, colour, tool, shares, .. } => (entry, name, colour, tool, shares.unwrap_or_default()),
        };
        let shared: Vec<String> = shares.iter().map(|&e| run.name(e)).collect();
        if tool == AutoExtractTool::Lines {
            // read again, a color's further lines go with its series, and so do the entries' that share its ink
            for i in (0..self.session.series_count()).rev() {
                let of = self.session.all_series()[i].name.clone();
                let mine = std::iter::once(&name).chain(&shared).any(|nm| {
                    if of == *nm {
                        return *nm != name;
                    }
                    of.strip_prefix(nm.as_str()).and_then(|r| r.strip_prefix(' ')).is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()))
                });
                if mine && self.session.found_line_id(i as i64).is_some() {
                    let before = self.session.series_count();
                    self.session.remove_dataset(i as i64);
                    if self.session.series_count() < before {
                        after_removal(&mut run.into_of, i);
                    }
                }
            }
        }
        let into = self.open_series(run, n, &name, colour);
        let hex = rgb_to_hex(colour);
        // read as a line, but on the figure its ink is markers that no line joins
        let loose = if tool == AutoExtractTool::Lines || entry >= run.by_markers { self.loose_markers(run, entry, colour, &shares) } else { None };
        let read_as_line = tool == AutoExtractTool::Lines && loose.is_none();
        let tool = if loose.is_some() { AutoExtractTool::Points } else { tool };
        match tool {
            AutoExtractTool::Lines | AutoExtractTool::Points if self.auto_seen_markers(run, into, entry, colour, &shares, tool == AutoExtractTool::Lines) => {}
            AutoExtractTool::Lines => self.auto_lines(run, n, into, entry, &name, colour, &hex, &shares),
            AutoExtractTool::Points if shares.is_empty() && loose.is_some() => {
                self.session.add_segment_fill_points(&loose.unwrap_or_default().iter().map(|p| (p.x, p.y)).collect::<Vec<_>>());
                let counts = ReadCounts { points: self.points_in(&[into]) as f64, lines: None, gaps: None, shapes: None };
                run.said[entry] = Some(auto_extract_line(&name, &counts));
                run.read_any = true;
            }
            AutoExtractTool::Points if !shares.is_empty() => self.auto_shared_markers(run, into, entry, &name, colour, &hex, &shares),
            _ => {
                self.extraction.said.info = None;
                let bars = std::mem::take(&mut run.bars);
                self.trace_color(&hex, tool == AutoExtractTool::Points, Some(&bars));
                run.bars = bars;
                let edges = tool == AutoExtractTool::Points && self.names_are_no_markers(run, into, entry, colour, &shares);
                let points = self.points_in(&[into]);
                let along_axes = self.session.get_config().auto_extract_kind == Some(AutoExtractKind::AlongAxes);
                if points == 0 && along_axes && run.into_of[n].is_none() && run.entries[entry].name.is_empty() {
                    // an ink nobody named that crosses no axis is the web's own, or its axes' names: no series
                    self.session.remove_dataset(into as i64);
                    return;
                }
                if points == 0 && tool == AutoExtractTool::Points && run.scatter_plot == Some(true) && run.entries[entry].name.is_empty() {
                    self.session.remove_dataset(into as i64);
                    after_removal(&mut run.into_of, into);
                    run.no_data += usize::from(!edges);
                    return;
                }
                if points == 0 {
                    return run.not_read(entry, format!("{name}: {}", self.extraction.said.info.clone().unwrap_or_default()));
                }
                let whole = self.shapes_in(into);
                let line = auto_extract_line(&name, &ReadCounts { points: points as f64, lines: None, gaps: None, shapes: whole });
                let far = self.session.outliers_series(into).map_or(0, |o| self.points_in(&[o]));
                run.said[entry] = Some(crate::boxes::said_of_outliers(far, &name).map_or(line.clone(), |t| format!("{line}. {t}")));
                run.read_any = true;
                if let Some(eb) = &run.error_bars[entry] {
                    let text = error_bars_seen_text(&name, eb.count as f64);
                    run.places.push(LinePlace::new(PlaceSort::ErrorBars, eb.at, text).from(ListedBy::ErrorBarsSeen(name.clone())));
                    run.any_places = true;
                }
            }
        }
        if read_as_line && run.entries[entry].name.is_empty() && run.said[entry].is_some() && run.scatter_plot == Some(true) {
            self.only_lines_across(run, entry, &name);
        }
        if !run.places.is_empty() {
            run.any_places = true;
        }
    }

    /// Markers read by their color, on a scatter plot, that mostly are none: letters of the same color, or the edges of
    /// another color's markers. The markers seen take their place; where none is seen of a color nobody named, nothing.
    /// True where they are another's edges.
    fn names_are_no_markers(&mut self, run: &mut AutoRun, into: usize, entry: usize, colour: Rgb, shares: &[usize]) -> bool {
        let own = self.loose_markers(run, entry, colour, shares).unwrap_or_default();
        if run.scatter_plot != Some(true) {
            return false;
        }
        let places: Vec<Point2D> = self.session.all_series()[into].all_points().iter().map(|p| Point2D { x: p.x, y: p.y }).collect();
        // the words are out of the picture where the whole of it looks like a scatter plot
        let looks = self.extraction.scattered == Some(true);
        let asked = self.of_the_markers(run, entry, colour, shares, |seen, s| (!(looks && hardly_seen(places.len(), seen, s))).then(|| may_be_markers(&places, seen, s)));
        let Some((may, others)) = asked.flatten() else { return false };
        let some = may.iter().filter(|m| **m).count() * 2 >= places.len();
        let anothers = own.is_empty() && others * 2 >= places.len();
        let named = !run.entries[entry].name.is_empty();
        if (some && !anothers) || (own.is_empty() && named) {
            // most are markers; a letter or a digit among them is none
            if some && self.extraction.scattered == Some(true) && !may.iter().all(|m| *m) {
                self.session.set_active_dataset(into as i64);
                self.session.clear_points();
                self.session.add_segment_fill_points(&places.iter().zip(&may).filter(|p| *p.1).map(|(p, _)| (p.x, p.y)).collect::<Vec<_>>());
            }
            return false;
        }
        self.session.set_active_dataset(into as i64);
        self.session.clear_points();
        self.session.add_segment_fill_points(&own.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>());
        anothers
    }

    /// What was read as lines on a scatter plot, in an ink nobody named and without a marker: a line across at least half
    /// the plot, that goes up or down, is kept; names, underlines, outlines and a rule at zero go.
    fn only_lines_across(&mut self, run: &mut AutoRun, entry: usize, name: &str) {
        let Some(area) = self.session.get_data_area() else { return };
        let mine = |of: &str| of == name || of.strip_prefix(name).and_then(|r| r.strip_prefix(' ')).is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()));
        let across = |d: &plottracer_core::model::dataset::Dataset| {
            let ends = |v: Vec<f64>| v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, m), &x| (l.min(x), m.max(x)));
            let (x, y) = (ends(d.all_points().iter().map(|p| p.x).collect()), ends(d.all_points().iter().map(|p| p.y).collect()));
            x.1 - x.0 >= 0.5 * area.width && y.1 - y.0 > 4.0
        };
        let (mut kept, mut gone) = (0, false);
        for i in (0..self.session.series_count()).rev() {
            let d = &self.session.all_series()[i];
            if !mine(&d.name) || self.session.found_line_id(i as i64).is_none() {
                continue;
            }
            if across(d) {
                kept += 1;
                continue;
            }
            self.session.remove_dataset(i as i64);
            after_removal(&mut run.into_of, i);
            gone = true;
        }
        if !gone {
            return;
        }
        // the places about them go with them
        let left: Vec<f64> = (0..self.session.series_count()).filter_map(|i| self.session.found_line_id(i as i64)).collect();
        self.extraction.places.retain(|p| p.line_ids.is_empty() || p.line_ids.iter().any(|id| left.contains(id)));
        if kept == 0 {
            run.said[entry] = None;
            run.no_data += 1;
        }
    }

    /// The series just read that have a shaded band around them: not data, and said, with the control that records it.
    /// Where the figure draws the band's edges as lines, those were read too: they are no series, and go.
    fn say_bands(&mut self, run: &mut AutoRun, there_before: &[String]) {
        if self.session.get_config().axes_kind.as_str() != "xy" {
            return;
        }
        let img = plottracer_core::algorithms::error_bar_find::RasterImage { data: &run.img.rgba, width: run.img.width, height: run.img.height };
        let named: Vec<String> = (0..run.entries.len()).map(|e| run.name(e)).chain(there_before.iter().cloned()).collect();
        let mut seen = Vec::new();
        let mut edges_of = Vec::new();
        for d in self.session.get_dataset_infos() {
            if let Some((line, band)) = self.session.band_around(d.index, &img) {
                edges_of.push((d.index, band_edges(&band)));
                seen.push((d.name, line[line.len() / 2]));
            }
        }
        let series = self.session.all_series();
        let is_edge = |j: usize| -> Option<usize> {
            let points: Vec<(f64, f64)> = series[j].all_points().iter().map(|p| (p.x, p.y)).collect();
            if points.len() < 2 {
                return None;
            }
            // of an entry's lines the first has its name, and that can be an edge: the line in the band takes it over
            let (name, is_named) = (&series[j].name, named.contains(&series[j].name));
            let hands_over = |i: usize| series[i].name.strip_prefix(name.as_str()).is_some_and(|n| n.starts_with(' ')) && !named.contains(&series[i].name);
            edges_of.iter().position(|(i, edges)| *i != j && (!is_named || hands_over(*i)) && edges.iter().any(|e| points.iter().filter(|p| beside_line(**p, e)).count() * 10 >= points.len() * 9))
        };
        let gone: Vec<(usize, usize)> = (0..series.len()).filter_map(|j| Some((j, is_edge(j)?))).collect();
        let lines: Vec<f64> = gone.iter().filter_map(|(j, _)| self.session.found_line_id(*j as i64)).collect();
        let heirs: Vec<(String, String)> = gone.iter().filter(|(j, _)| named.contains(&series[*j].name)).map(|(j, k)| (series[edges_of[*k].0].name.clone(), series[*j].name.clone())).collect();
        for (j, _) in gone.iter().rev() {
            self.session.remove_dataset(*j as i64);
        }
        for (was, name) in heirs {
            if let Some(i) = self.session.all_series().iter().position(|d| d.name == was) {
                self.session.rename_dataset(i, &name);
            }
            seen.iter_mut().filter(|s| s.0 == was).for_each(|s| s.0.clone_from(&name));
        }
        run.places.retain(|p| p.line_ids.is_empty() || p.line_ids.iter().any(|id| !lines.contains(id)));
        let gone_names: Vec<usize> = edges_of.iter().enumerate().filter(|(_, (i, _))| gone.iter().any(|(j, _)| j == i)).map(|(k, _)| k).collect();
        for (k, (name, at)) in seen.into_iter().enumerate().filter(|(k, _)| !gone_names.contains(k)) {
            let left_out = gone.iter().filter(|(_, of)| *of == k).count();
            run.places.push(LinePlace::new(PlaceSort::ErrorBars, [at.0, at.1], band_seen_text(&name, left_out)).from(ListedBy::ErrorBarsSeen(name)));
            run.any_places = true;
        }
    }

    /// A bar chart's series by what fills them: each bar the detector sees is the legend entry's whose sample is filled
    /// as it is. That tells a hatched bar from a plain one in its color, and reads a white bar in its outline. None
    /// where it cannot be asked: no legend, a drawn figure, no bars seen, or an entry whose sample was not.
    fn bars_by_fill(&mut self, entries: &[LegendEntry]) -> Option<BarsByFill> {
        let kind = self.session.get_config().auto_extract_kind;
        if kind != Some(AutoExtractKind::BoundingBox) || self.reads_mosaic() || self.reads_bubbles() || self.drawing().is_some() || entries.is_empty() {
            return None;
        }
        let (parts, whole, img) = (self.parts_on_figure()?, self.image.clone()?, self.reading_image()?);
        let plot = self.bar_plot(&img);
        let masks = self.mask_boxes(0.0);
        let bare = |b: &BarBox| !masked((b.start.x + b.end.x) / 2.0, (b.start.y + b.end.y) / 2.0, &masks);
        let mut seen = plot.bars(&self.bars_on_figure()?);
        seen.retain(bare);
        if seen.is_empty() {
            return None;
        }
        let legend = self.session.get_legend_region().filter(|_| !self.session.color_is_value());
        let whose: std::boxed::Box<dyn Fn(&BarBox) -> Whose> = match legend {
            Some(l) => {
                // the samples are on the legend, which is blanked for every reader
                let samples: Vec<Fill> = legend_samples(entries, &parts, &as_box(&l), &whole.rgba, whole.width, whole.height)?.iter().map(|b| fill_of(&whole.rgba, whole.width, whole.height, b)).collect::<Option<_>>()?;
                let img = img.clone();
                std::boxed::Box::new(move |b| {
                    let of = Box { x0: b.start.x, y0: b.start.y, x1: b.end.x, y1: b.end.y };
                    fill_of(&img.rgba, img.width, img.height, &of).map_or(Whose::Nobodys, |f| whose_fill(&f, &samples))
                })
            }
            None => {
                let groups = bar_groups(&seen, plot.lying, &img.rgba, img.width, img.height);
                // the entries are these groups, unless one of them was left out since
                if groups.len() != entries.len() {
                    return None;
                }
                let img = img.clone();
                std::boxed::Box::new(move |b| groups.iter().position(|g| g.bars.contains(b)).or_else(|| group_of(b, &groups, &img.rgba, img.width, img.height)).map_or(Whose::Nobodys, Whose::Entry))
            }
        };
        let mut read = BarsByFill { bars: vec![Vec::new(); entries.len()], either: Vec::new(), nobodys: Vec::new() };
        for b in &seen {
            match whose(b) {
                Whose::Entry(i) => read.bars[i].push(*b),
                Whose::Either(i, j) => {
                    read.bars[i].push(*b);
                    read.either.push((*b, i, j));
                }
                // with no legend, a box that is no bar of any color: the paper between two of them
                Whose::Nobodys if legend.is_none() => {}
                Whose::Nobodys => read.nobodys.push(*b),
            }
        }
        // a bar the detector missed, off its color: where that color is one entry's alone, and the fill agrees
        for i in 0..entries.len() {
            let Some(c) = entries[i].colour else { continue };
            if entries.iter().enumerate().any(|(j, e)| j != i && e.colour.is_some_and(|d| v8::hypot(&[c[0] - d[0], c[1] - d[1], c[2] - d[2]]) < SAME_INK)) {
                continue;
            }
            let Ok(found) = self.bars_of_color(&img, c, &[]) else { continue };
            for b in partition_swatch_suspects(&found).0 {
                if plot.has(&b) && bare(&b) && whose(&b) == Whose::Entry(i) && plot.is_one_more(&b, &seen) {
                    read.bars[i].push(b);
                    seen.push(b);
                }
            }
        }
        Some(read)
    }

    /// Where the bars of this figure can be.
    fn bar_plot(&self, img: &Raster) -> BarPlot {
        let (area, lying) = (self.region_box(img.width, img.height), self.session.is_rotated_bar());
        let long = if lying { area.x1 - area.x0 } else { area.y1 - area.y0 };
        BarPlot { area, lying, baseline: self.session.baseline_pixel_for_detect().map(|l| l.at_pixel), slack: v8::max(LOOSE_EDGE, 0.01 * long) }
    }

    fn auto_bars(&mut self, run: &mut AutoRun, read: BarsByFill) {
        let count = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        let middle = |b: &BarBox| [(b.start.x + b.end.x) / 2.0, (b.start.y + b.end.y) / 2.0];
        for (n, bars) in read.bars.iter().enumerate() {
            let name = run.name(n);
            if bars.is_empty() {
                run.not_read(n, format!("{name}: no bar on the figure is filled as its legend sample is. Pick its color from the figure with Color trace."));
                continue;
            }
            // a white bar in a legend shows its points in black
            let colour = run.entries[n].colour.unwrap_or([0.0; 3]);
            let into = self.open_series(run, n, &name, colour);
            let bars = self.bars_from_baseline(bars);
            self.session.add_bar_detect_boxes(&bars);
            let counts = ReadCounts { points: self.points_in(&[into]) as f64, lines: None, gaps: None, shapes: self.shapes_in(into) };
            run.said[n] = Some(auto_extract_line(&name, &counts));
            run.read_any = true;
        }
        let mut pairs: Vec<(usize, usize)> = read.either.iter().map(|e| (e.1, e.2)).collect();
        pairs.sort_unstable();
        pairs.dedup();
        for (i, j) in pairs {
            let these: Vec<&BarBox> = read.either.iter().filter(|e| (e.1, e.2) == (i, j)).map(|e| &e.0).collect();
            let (a, b) = (run.name(i), run.name(j));
            let text = format!("{} read into {a} could as well be {b}: the two are filled too much alike to tell apart. Check them, and move any that are {b}\u{2019}s with Move selected to.", count(these.len(), "bar", "bars"));
            run.places.push(LinePlace::new(PlaceSort::Style, middle(these[0]), text));
        }
        if let Some(first) = read.nobodys.first() {
            let one = read.nobodys.len() == 1;
            let text = format!(
                "{} filled as no legend entry is, so {} given to none. If {} data, pick {} color with Color trace into a series of {} own.",
                count(read.nobodys.len(), "bar here is", "bars, this one among them, are"),
                if one { "it was" } else { "they were" },
                if one { "it is" } else { "they are" },
                if one { "its" } else { "their" },
                if one { "its" } else { "their" },
            );
            run.places.push(LinePlace::new(PlaceSort::Style, middle(first), text));
        }
        run.any_places |= !run.places.is_empty();
    }

    fn auto_boxes(&mut self, run: &mut AutoRun, read: Vec<Vec<FoundBox>>) {
        let Some(img) = self.reading_image() else { return };
        for (n, boxes) in read.iter().enumerate() {
            let name = run.name(n);
            if boxes.is_empty() {
                run.not_read(n, format!("{name}: no box on the figure is filled as its legend sample is. Pick its color from the figure with Color trace."));
                continue;
            }
            // a box filled with the paper's color shows its points in the ink of its outline
            let into = self.open_series(run, n, &name, self.color_of_box(&boxes[0]));
            let far = self.record_boxes(&img, boxes).2;
            let counts = ReadCounts { points: self.points_in(&[into]) as f64, lines: None, gaps: None, shapes: self.shapes_in(into) };
            let line = auto_extract_line(&name, &counts);
            run.said[n] = Some(crate::boxes::said_of_outliers(far, &name).map_or(line.clone(), |t| format!("{line}. {t}")));
            run.read_any = true;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn auto_lines(&mut self, run: &mut AutoRun, n: usize, into: usize, entry: usize, name: &str, colour: Rgb, hex: &str, shares: &[usize]) {
        let other_inks = run
            .plan
            .iter()
            .enumerate()
            .filter_map(|(k, o)| match o {
                AutoExtractStep::Read { colour, .. } if k != n => Some(*colour),
                _ => None,
            })
            .chain(run.elsewhere.iter().copied())
            .collect();
        // the first lines' places replace those listed; each after adds to them
        let res = self.find_lines(Some(hex), &FindOptions { at: None, add_places: run.lines_read, other_inks });
        let Some(found) = res.found else {
            run.not_read(entry, format!("{name}: {}", res.text));
            for &e in shares {
                let nm = run.name(e);
                run.not_read(e, format!("{nm}: {}", res.text));
            }
            return;
        };
        let mut into = [Some(into)];
        for &r in &found.removed {
            after_removal(&mut run.into_of, r);
            after_removal(&mut into, r);
        }
        let into = into[0].or(found.created.first().copied()).unwrap_or(0);
        let extras: Vec<usize> = found.created.iter().copied().filter(|&i| i != into).collect();
        run.read_any = true;
        run.lines_read = true;
        if found.places > 0 {
            run.any_places = true;
        }
        let group: Vec<usize> = std::iter::once(entry).chain(shares.iter().copied()).collect();
        let mut line_sets: Vec<Option<usize>> = std::iter::once(into).chain(extras.iter().copied()).map(Some).collect();

        // one ink told apart by line style: each line goes to the entry whose legend sample it matches
        let mut styled: Vec<(StyledLine, [f64; 2])> = Vec::new();
        let mut entry_styles = Vec::new();
        if group.len() > 1 {
            let img = run.img.clone();
            let ink = ink_test(&img.rgba, img.width, img.height, colour, paper_colour(&img.rgba, img.width, img.height));
            entry_styles = group.iter().map(|&e| run.entries[e].sample_box.and_then(|b| style_of_sample(StyleBox { x0: b.x0, y0: b.y0, x1: b.x1, y1: b.y1 }, &ink))).collect();
            styled = self.lines_styled(&line_sets, &ink);
            // where lines cross, one read by its direction alone can go on as another: it is cut where its style changes
            if self.cut_where_style_changes(&mut line_sets, &ink) {
                styled = self.lines_styled(&line_sets, &ink);
            }
        }
        let lines: Vec<StyledLine> = styled.iter().map(|x| x.0).collect();
        let plan = if group.len() > 1 { plan_style_series(&lines, &entry_styles) } else { None };
        let Some(plan) = plan else {
            // one entry, or entries the style cannot tell apart: every line of the ink is the first entry's
            let mut into = into;
            let mut joined = 0;
            if group.len() == 1 && self.session.get_legend_region().is_some() {
                // the legend names one line in this ink, so what was read in pieces is that line
                let ends: Vec<[[f64; 2]; 2]> = line_sets
                    .iter()
                    .map(|i| {
                        let p = i.and_then(|i| self.session.get_line_points(i as i64)).unwrap_or_default();
                        p.first().zip(p.last()).map_or([[0.0; 2]; 2], |(a, b)| [[a.x, a.y], [b.x, b.y]])
                    })
                    .collect();
                let mine = pieces_of_one_line(&ends);
                if let Some((at, n)) = self.join_along_the_ink(run, &mut line_sets, &mine, colour) {
                    into = at;
                    joined = n;
                    self.markers_again(colour, &[at]);
                    self.drop_closed_ends(&[]);
                }
            }
            let extras: Vec<usize> = line_sets.iter().flatten().copied().filter(|&i| i != into).collect();
            for (k, &i) in extras.iter().enumerate() {
                self.session.rename_dataset(i, &format!("{name} {}", k + 2));
                self.session.set_dataset_color(i, colour);
            }
            self.session.rename_dataset(into, name);
            self.session.set_dataset_color(into, colour);
            let all: Vec<usize> = std::iter::once(into).chain(extras).collect();
            let counts = ReadCounts { points: self.points_in(&all) as f64, lines: Some((found.lines - joined) as f64), gaps: Some((found.gaps + joined) as f64), shapes: None };
            run.said[entry] = Some(auto_extract_line(name, &counts));
            let measured = entry_styles.iter().flatten().count();
            for &e in shares {
                let nm = run.name(e);
                let why = if measured < group.len() {
                    format!("{nm}: the same color as {name}, and the line styles could not be measured in the legend, so they cannot be told apart: its data was all read into {name}. Move each to its own series in the series list.")
                } else {
                    format!("{nm}: the same color and the same line style as {name}, so neither can tell them apart: its data was all read into {name}. Move each to its own series in the series list.")
                };
                run.not_read(e, why);
            }
            return;
        };
        // named for the first entry before anyone knew whose it is: the line gives that name back
        self.session.give_back_name(into, true);
        // the lines no entry takes first, so that a join below cannot remove them from under their places
        let mut left_ids: Vec<f64> = Vec::new();
        for lf in &plan.left {
            let (line, owner) = match *lf {
                LeftLine::Unmatched { line } => (line, None),
                LeftLine::Overlaps { line, entry } => (line, Some(run.name(group[entry]))),
            };
            let Some(i) = line_sets[line] else { continue };
            self.session.set_dataset_color(i, colour);
            let ids: Vec<f64> = self.session.found_line_id(i as i64).into_iter().collect();
            left_ids.extend(&ids);
            let say = move |names: &str| match &owner {
                Some(o) => format!("{} has the line style of {o} but runs alongside {o}\u{2019}s line, so it was not joined to it. If it is part of {o}, pick {o} in the series list and choose this line in Join with; if not, Delete it.", or(names, "This line")),
                None => format!("{}: its line style matches no legend entry closely enough, so it was given to none. If it belongs to a series, pick that series in the series list and choose this line in Join with.", or(names, "This line")),
            };
            run.places.push(LinePlace::about(PlaceSort::Style, styled[line].1, ids, say));
        }
        for (gi, &e) in group.iter().enumerate() {
            let nm = run.name(e);
            let mine = &plan.per_entry[gi];
            if mine.is_empty() {
                let why = if let Some(&(_, as_)) = plan.same_style_as.iter().find(|x| x.0 == gi) {
                    let other = run.name(group[as_]);
                    format!("{nm}: the same color and the same line style as {other}, so the two cannot be told apart: what has that style was read into {other}. Move {nm}'s part to its own series in the series list.")
                } else if run.entries[e].sample_box.is_none() || entry_styles[gi].is_none() {
                    format!("{nm}: its line style could not be measured in the legend, so no line was given to it. Pick its color with Find lines and give the line it finds the name {nm}.")
                } else {
                    format!("{nm}: no line of this color has its line style, so it was not read. Pick its color with Find lines and give the line it finds the name {nm}.")
                };
                run.not_read(e, why);
                continue;
            }
            let Some(at) = self.join_pieces(run, &mut line_sets, mine) else { continue };
            let refused = self.session.rename_dataset(at, &nm);
            self.session.set_dataset_color(at, colour);
            if let Some(refused) = refused {
                let is = self.session.all_series()[at].name.clone();
                run.at_entry(e, format!("{nm}: its line was read, but {refused} It is in {is}."));
            }
            run.said[e] = Some(auto_extract_line(&nm, &ReadCounts { points: self.points_in(&[at]) as f64, lines: Some(1.0), gaps: None, shapes: None }));
        }
        // the joined lines whole: a dashed one's pieces had too few markers each
        let whole: Vec<usize> = line_sets.iter().flatten().copied().collect();
        self.markers_again(colour, &whole);
        self.drop_closed_ends(&left_ids);
    }

    /// Each line's style and extent along x, and its middle.
    fn lines_styled(&self, line_sets: &[Option<usize>], ink: &dyn Fn(f64, f64) -> bool) -> Vec<(StyledLine, [f64; 2])> {
        let of = |set: &usize| {
            let pts: Vec<[f64; 2]> = self.session.get_line_points(*set as i64).unwrap_or_default().iter().map(|p| [p.x, p.y]).collect();
            let line = StyledLine { style: style_along(&pts, ink), x_min: v8::min_of(pts.iter().map(|p| p[0])), x_max: v8::max_of(pts.iter().map(|p| p[0])) };
            (line, pts.get(pts.len() / 2).copied().unwrap_or([0.0, 0.0]))
        };
        line_sets.iter().flatten().map(of).collect()
    }

    /// Lines cut where they meet another and their own style changes there, solid to broken or back; the parts are
    /// new lines in the list. Whether any was cut.
    fn cut_where_style_changes(&mut self, line_sets: &mut Vec<Option<usize>>, ink: &dyn Fn(f64, f64) -> bool) -> bool {
        let meets: Vec<[f64; 2]> = self.extraction.places.iter().filter(|p| matches!(p.sort, PlaceSort::Bridge | PlaceSort::Split | PlaceSort::Overlap | PlaceSort::Unresolved)).map(|p| p.at).collect();
        let before = line_sets.len();
        let mut todo: Vec<usize> = (0..before).collect();
        while let Some(k) = todo.pop() {
            let Some(at) = line_sets[k] else { continue };
            let pts: Vec<[f64; 2]> = self.session.get_line_points(at as i64).unwrap_or_default().iter().map(|p| [p.x, p.y]).collect();
            let cut = meets.iter().find_map(|m| {
                let (d, i) = pts.iter().enumerate().map(|(i, p)| (v8::hypot(&[p[0] - m[0], p[1] - m[1]]), i)).min_by(|a, b| a.0.total_cmp(&b.0))?;
                (d <= AT_THE_MEETING && style_changes_at(&pts, i, ink)).then_some(i)
            });
            let Some(i) = cut else { continue };
            let new = self.session.series_count();
            if self.session.cut_line_at(at as i64, i as i64).is_none() && self.session.series_count() > new {
                line_sets.push(Some(new));
                todo.extend([k, line_sets.len() - 1]);
            }
        }
        line_sets.len() > before
    }

    /// The pieces, in order along x, joined end to start, and the series they are then; the lower-numbered stays.
    fn join_pieces(&mut self, run: &mut AutoRun, line_sets: &mut [Option<usize>], mine: &[usize]) -> Option<usize> {
        let mut series = *mine.first()?;
        for &piece in &mine[1..] {
            let (Some(a), Some(b)) = (line_sets[series], line_sets[piece]) else { continue };
            if self.session.join_pieces_along_x(a as i64, b as i64).is_none() {
                if b < a {
                    series = piece;
                }
                after_removal(line_sets, a.max(b));
                after_removal(&mut run.into_of, a.max(b));
            }
        }
        line_sets[series]
    }

    /// The pieces of the one line in this ink, in order along x: the ink between two is followed, and where it lies elsewhere
    /// they stay apart. The longest line then goes on past its ends as far as its ink does, and what lies on it is part of
    /// it. The series it is in, and how many joins were made; None where nothing was.
    fn join_along_the_ink(&mut self, run: &mut AutoRun, line_sets: &mut [Option<usize>], mine: &[usize], colour: Rgb) -> Option<(usize, usize)> {
        use plottracer_core::algorithms::ink_path::{between, past, Between, Part};
        let img = run.img.clone();
        let ink = ink_test(&img.rgba, img.width, img.height, colour, paper_colour(&img.rgba, img.width, img.height));
        let r = self.region_box(img.width, img.height);
        let masks = self.mask_boxes(0.0);
        let ink = |x: f64, y: f64| ink(x, y) && !masks.iter().any(|m| x >= m.x0 && x <= m.x1 && y >= m.y0 && y <= m.y1);
        let whole = |v: f64| v.max(0.0) as usize;
        let plot = Part { x0: whole(r.x0.ceil()), y0: whole(r.y0.ceil()), x1: whole(r.x1).min(img.width), y1: whole(r.y1).min(img.height) };
        let points = |w: &Workspace, slot: Option<usize>| slot.and_then(|i| w.session.get_line_points(i as i64)).unwrap_or_default();
        let (mut kept, mut joined) = (vec![*mine.first()?], 0);
        for &piece in &mine[1..] {
            let slot = kept[kept.len() - 1];
            let (Some(a), Some(b)) = (line_sets[slot], line_sets[piece]) else { continue };
            let (left, right) = in_order_along_x(&points(self, Some(a)), &points(self, Some(b)));
            let (Some(e), Some(s)) = (left.last(), right.first()) else { continue };
            let said = between(&ink, plot, [e.x, e.y], [s.x, s.y]);
            note("between two pieces", || json!({ "from": [e.x, e.y], "to": [s.x, s.y], "said": match &said { Between::Drawn(w) => format!("{} px of its ink", w.len()), o => format!("{o:?}") } }));
            let refused = match &said {
                Between::Elsewhere => Some(String::new()),
                Between::Nothing => self.session.join_pieces_along_x(a as i64, b as i64),
                Between::Drawn(way) => self.session.join_pieces_by_way(a as i64, b as i64, way),
            };
            if refused.is_some() {
                kept.push(piece);
                continue;
            }
            joined += 1;
            if b < a {
                *kept.last_mut()? = piece;
            }
            after_removal(line_sets, a.max(b));
            after_removal(&mut run.into_of, a.max(b));
        }
        let long = |w: &Workspace, series: Option<usize>| points(w, series).windows(2).map(|p| v8::hypot(&[p[1].x - p[0].x, p[1].y - p[0].y])).sum::<f64>();
        let main = kept.iter().copied().max_by(|&a, &b| long(self, line_sets[a]).total_cmp(&long(self, line_sets[b])))?;
        // black and gray are the ink of the axes too: a line in one is not followed past where it was read
        let gray = colour.iter().fold(f64::NEG_INFINITY, |a, &c| a.max(c)) - colour.iter().fold(f64::INFINITY, |a, &c| a.min(c)) < NO_COLOR;
        let mut extended = false;
        if !gray {
            let mut line = in_order_along_x(&points(self, line_sets[main]), &[]).0;
            let ends = line.first().zip(line.last()).map(|(a, b)| ([a.x, a.y], [b.x, b.y]));
            if let Some((a, b)) = ends {
                let point = |p: &[f64; 2]| LinePoint { x: p[0], y: p[1], role: None, meta: None };
                let (before, after) = (past(&ink, plot, a, true), past(&ink, plot, b, false));
                note("past its ends", || json!({ "from": [a, b], "px": [before.len(), after.len()] }));
                extended = !before.is_empty() || !after.is_empty();
                line = before.iter().rev().step_by(3).map(point).chain(line).chain(after.iter().skip(2).step_by(3).map(point)).collect();
            }
            if extended {
                self.session.set_line_points(line_sets[main]?, &line);
            }
        }
        // what lies on the line that was followed is no line beside it; nor is a speck that lies on another series' line, where
        // compression has given its edge this color
        let line = points(self, line_sets[main]);
        let whole = long(self, line_sets[main]);
        let others: Vec<LinePoint> = (0..self.session.series_count()).filter(|i| !line_sets.contains(&Some(*i))).flat_map(|i| points(self, Some(i))).collect();
        for slot in (0..line_sets.len()).filter(|&s| s != main) {
            let Some(i) = line_sets[slot] else { continue };
            let p = points(self, Some(i));
            let speck = long(self, Some(i)) * SPECK_OF < whole;
            let on = |q: &&LinePoint| line.iter().chain(others.iter().filter(|_| speck)).any(|l| (l.x - q.x).abs() <= ON_THE_LINE && (l.y - q.y).abs() <= ON_THE_LINE);
            if !p.is_empty() && p.iter().filter(on).count() * 5 >= p.len() * 4 {
                self.session.remove_dataset(i as i64);
                after_removal(line_sets, i);
                after_removal(&mut run.into_of, i);
                joined += 1;
            }
        }
        Some((line_sets[main]?, joined))
    }

    /// An end a join has closed is no place where a line stops, nor one where pieces were left apart, and a piece given to no entry is one place, not three.
    fn drop_closed_ends(&mut self, left_ids: &[f64]) {
        let ends: Vec<(f64, f64)> = (0..self.session.series_count())
            .filter_map(|i| self.session.get_line_points(i as i64).filter(|p| !p.is_empty()))
            .flat_map(|p| [(p[0].x, p[0].y), (p[p.len() - 1].x, p[p.len() - 1].y)])
            .collect();
        self.extraction.places.retain(|p| {
            let near = match p.sort {
                PlaceSort::End => 12.0,
                // pieces that were left apart have their ends there; joined since, they are not apart
                PlaceSort::Split => 20.0,
                _ => return true,
            };
            if p.sort == PlaceSort::End && !p.line_ids.is_empty() && p.line_ids.iter().all(|id| left_ids.contains(id)) {
                return false;
            }
            ends.iter().any(|q| v8::hypot(&[q.0 - p.at[0], q.1 - p.at[1]]) < near)
        });
    }

    /// List the markers on these lines as the lines are now, in place of what was listed before a join.
    fn markers_again(&mut self, ink: Rgb, series: &[usize]) {
        let ids: Vec<f64> = series.iter().filter_map(|&i| self.session.found_line_id(i as i64)).collect();
        let there = |p: &LinePlace, w: &Workspace| p.line_ids.iter().any(|id| ids.contains(id)) || p.line_ids.iter().all(|&id| w.session.series_names_for_line(id).is_empty());
        let mut places = std::mem::take(&mut self.extraction.places);
        places.retain(|p| p.sort != PlaceSort::Markers || !there(p, self));
        append_places(&mut places, self.markers_seen(ink, series));
        self.extraction.places = places;
    }

    /// One ink told apart by markers, seen by the marker model, on lines or without. False where the legend does not
    /// show each entry with a marker of its own, or too few were seen: then nothing is done.
    fn auto_seen_markers(&mut self, run: &mut AutoRun, into: usize, entry: usize, colour: Rgb, shares: &[usize], lines: bool) -> bool {
        // an entry shown by a marker alone, in the ink of lines, has a sample to tell it by too
        let same_ink = |e: usize| matches!(run.plan[e], AutoExtractStep::Skip { .. }) && run.entries[e].colour.is_some_and(|c| v8::hypot(&[c[0] - colour[0], c[1] - colour[1], c[2] - colour[2]]) < SAME_INK);
        let shares: Vec<usize> = shares.iter().copied().chain((0..run.plan.len()).filter(|&e| same_ink(e))).collect();
        // a drawing says where its markers are, and a contour's or a spider's lines are not data points
        if shares.is_empty() || self.drawing().is_some() || !matches!(self.session.get_axes(), Some(AnyAxes::XY(_))) || self.session.get_config().id == "contour" {
            return false;
        }
        let group: Vec<usize> = std::iter::once(entry).chain(shares.iter().copied()).collect();
        let samples: Vec<Option<Box>> = group.iter().map(|&e| run.entries[e].sample_box).collect();
        if samples.iter().any(Option::is_none) {
            return false;
        }
        let img = run.img.clone();
        let Some(readers) = self.extraction.inputs.readers.clone() else { return false };
        let seen = match run.markers.get_or_insert_with(|| readers.markers(&img)) {
            Ok(seen) => seen,
            Err(_) => return false,
        };
        let (other_inks, other_samples): (Vec<Rgb>, Vec<Option<Box>>) = run.entries.iter().enumerate().filter(|(i, _)| !group.contains(i)).filter_map(|(_, e)| Some((e.colour?, e.sample_box))).unzip();
        let shared = Shared {
            rgba: &img.rgba,
            width: img.width,
            height: img.height,
            paper: paper_colour(&img.rgba, img.width, img.height),
            region: self.region_box(img.width, img.height),
            not_data: &self.mask_boxes(0.0),
            ink: colour,
            other_inks: &other_inks,
            samples: &samples,
            other_samples: &other_samples,
        };
        let Some(plan) = share_seen_markers(seen, &shared).filter(|p| p.empty.len() < p.per_entry.len() && !(lines && too_few_for_lines(p, &shared))) else { return false };
        let names: Vec<String> = group.iter().map(|&e| run.name(e)).collect();
        self.file_markers(run, into, &group, &names, colour, &plan, &plan.per_entry);
        true
    }

    /// The markers of an ink no line joins, seen by the marker model; None where it is a line, or where there is no telling.
    fn loose_markers(&mut self, run: &mut AutoRun, entry: usize, colour: Rgb, shares: &[usize]) -> Option<Vec<Point2D>> {
        let (known, looks) = (run.scatter_plot, self.extraction.scattered == Some(true));
        let (scatter_plot, own) = self.of_the_markers(run, entry, colour, shares, |seen, s| {
            let scatter_plot = known.unwrap_or_else(|| a_scatter_plot(seen, s));
            (scatter_plot, loose_markers(seen, s, scatter_plot, looks))
        })?;
        run.scatter_plot = Some(scatter_plot);
        note("line or markers", || json!({ "color": colour, "a scatter plot": scatter_plot, "markers no line joins": own.as_ref().map(Vec::len) }));
        own
    }

    /// Ask something about the markers seen on an XY figure, for one of its inks.
    fn of_the_markers<T>(&mut self, run: &mut AutoRun, entry: usize, colour: Rgb, shares: &[usize], ask: impl FnOnce(&[SeenMarker], &Shared) -> T) -> Option<T> {
        if self.drawing().is_some() || !matches!(self.session.get_axes(), Some(AnyAxes::XY(_))) || self.session.get_config().id == "contour" {
            return None;
        }
        let img = run.img.clone();
        let readers = self.extraction.inputs.readers.clone()?;
        let seen = run.markers.get_or_insert_with(|| readers.markers(&img)).as_ref().ok()?;
        let other_inks: Vec<Rgb> = run.entries.iter().enumerate().filter(|(i, _)| *i != entry && !shares.contains(i)).filter_map(|(_, e)| e.colour).collect();
        let shared = Shared {
            rgba: &img.rgba,
            width: img.width,
            height: img.height,
            paper: paper_colour(&img.rgba, img.width, img.height),
            region: self.region_box(img.width, img.height),
            not_data: &self.mask_boxes(0.0),
            ink: colour,
            other_inks: &other_inks,
            samples: &[],
            other_samples: &[],
        };
        Some(ask(seen, &shared))
    }

    /// One ink told apart by marker: each marker goes to the entry whose legend marker it is most like.
    #[allow(clippy::too_many_arguments)]
    fn auto_shared_markers(&mut self, run: &mut AutoRun, into: usize, entry: usize, name: &str, colour: Rgb, hex: &str, shares: &[usize]) {
        let group: Vec<usize> = std::iter::once(entry).chain(shares.iter().copied()).collect();
        let names: Vec<String> = group.iter().map(|&e| run.name(e)).collect();
        let img = run.img.clone();
        let plan = self.reading_image().map(|seen| {
            read_marker_series(&MarkerSeriesInput {
                data: &seen.rgba,
                legend_data: &img.rgba,
                width: img.width,
                height: img.height,
                target: colour,
                region: self.search_region(),
                min_diameter: self.extraction.inputs.min_blob,
                samples: group.iter().map(|&e| run.entries[e].sample_box.map(|b| SampleBox { x0: b.x0, y0: b.y0, x1: b.x1, y1: b.y1 })).collect(),
            })
        });
        let Some(plan) = plan.as_ref().filter(|p| p.told) else {
            // every marker of the ink is the first entry's, and the others' series from a press before are emptied
            file_marker_series(&mut Filing(&mut self.session), into, &names, colour, None);
            self.extraction.said.info = None;
            self.trace_color(hex, true, None);
            let points = self.points_in(&[into]);
            if points > 0 {
                run.said[entry] = Some(auto_extract_line(name, &ReadCounts { points: points as f64, lines: None, gaps: None, shapes: None }));
                run.read_any = true;
            } else {
                run.not_read(entry, format!("{name}: {}", self.extraction.said.info.clone().unwrap_or_default()));
            }
            for (k, &e) in shares.iter().enumerate() {
                let nm = run.name(e);
                let why = match plan.as_ref().filter(|p| p.unmeasured.is_empty()) {
                    None => format!("{nm}: the same color as {name}, and the markers could not be measured in the legend, so they cannot be told apart: its data was all read into {name}. Move each to its own series in the series list."),
                    Some(p) => {
                        let other = p.same_marker_as.iter().find(|x| x.0 == k + 1).map_or(0, |x| x.1);
                        format!("{nm}: the same color and the same marker as {}, so neither can tell them apart: its data was all read into {name}. Move each to its own series in the series list.", names[other])
                    }
                };
                run.not_read(e, why);
            }
            return;
        };
        let drawn = self.drawn_markers(colour, img.width, img.height).filter(|d| !d.0.is_empty());
        let per_entry = match &drawn {
            Some((markers, _)) => on_drawn_markers(&plan.per_entry, markers),
            None => plan.per_entry.clone(),
        };
        self.file_markers(run, into, &group, &names, colour, plan, &per_entry);
    }

    /// Each entry's markers into its series, and what is said of them.
    #[allow(clippy::too_many_arguments)]
    fn file_markers(&mut self, run: &mut AutoRun, into: usize, group: &[usize], names: &[String], colour: Rgb, plan: &MarkerSeriesPlan, per_entry: &[Vec<Point2D>]) {
        let filed = file_marker_series(&mut Filing(&mut self.session), into, names, colour, Some(per_entry));
        for (gi, (&e, got)) in group.iter().zip(&filed).enumerate() {
            let nm = &names[gi];
            if got.points == 0 {
                let why = if let Some(&(_, other)) = plan.same_marker_as.iter().find(|x| x.0 == gi) {
                    let other = &names[other];
                    format!("{nm}: the same color and the same marker as {other}, so the two cannot be told apart: what has that marker was read into {other}. Move {nm}'s part to its own series in the series list.")
                } else if plan.unmeasured.contains(&gi) {
                    format!("{nm}: its marker could not be measured in the legend, so no markers were given to it: they are in the other series of this color. Select them there and move them with Move selected to.")
                } else {
                    format!("{nm}: no marker of this color is like its legend marker, so it was not read.")
                };
                run.not_read(e, why);
                continue;
            }
            if let Some(refused) = &got.refused {
                let is = usize::try_from(got.at).ok().and_then(|i| self.session.all_series().get(i)).map_or(String::new(), |d| d.name.clone());
                run.at_entry(e, format!("{nm}: its markers were read, but {refused} They are in {is}."));
            }
            run.said[e] = Some(auto_extract_line(nm, &ReadCounts { points: got.points as f64, lines: None, gaps: None, shapes: None }));
            run.read_any = true;
        }
        for &(e, count, at) in &plan.unlike_any {
            let nm = &names[e];
            let (are, them) = if count == 1 { ("1 of its markers is".to_string(), "it is a point") } else { (format!("{count} of its markers are"), "they are points") };
            run.places.push(LinePlace::new(PlaceSort::Shape, [at.x, at.y], format!("{nm}: {are} like no marker in the legend. Check that {them}, and delete what is none.")));
        }
        for d in &plan.doubtful {
            let (nm, like) = (&names[d.entry], &names[d.like]);
            let (are, them) = if d.count == 1 { ("1 of its markers is".to_string(), "it") } else { (format!("{} of its markers are", d.count), "them") };
            run.places.push(LinePlace::new(PlaceSort::Shape, [d.at.x, d.at.y], format!("{nm}: {are} nearly as like {like}\u{2019}s legend marker. Check {them}, and move any that are {like}\u{2019}s with Move selected to.")));
        }
    }
}

/// One press of Auto-extract, under way.
/// What [`Workspace::bars_by_fill`] read.
struct BarsByFill {
    /// Each legend entry's bars.
    bars: Vec<Vec<BarBox>>,
    /// Those of the first entry that could be the second's.
    either: Vec<(BarBox, usize, usize)>,
    nobodys: Vec<BarBox>,
}

/// Colors whose channels are this near each other are black, gray or white.
const NO_COLOR: f64 = 40.0;
/// A line this many times as long as a piece of its color has it for a speck.
const SPECK_OF: f64 = 10.0;
/// A piece this near a line, px, both along x and along y, lies on it.
const ON_THE_LINE: f64 = 4.0;
const NO_INK: &str = "No series ink was found in the data area, and no legend is marked - pick a color with Find lines or Color trace, or mark the legend (Legend, 3).";
/// How far from the baseline a bar on it may be read, px, on a small figure; a hundredth of the plot on a large one.
const LOOSE_EDGE: f64 = 3.0;
/// Of 60 published figures, 27 of 30 scatter plots look like one by more than this, and no line chart by more than 0.1; under
/// the second, only line charts.
const A_SCATTER_PLOT: f64 = 0.5;
const A_LINE_CHART: f64 = 0.05;
/// The marker model is this sure that what stands beside a word is a marker and no letter.
const SURE_MARKER: f64 = 0.5;

/// How near a line passes a place where lines meet to be one of them, px.
const AT_THE_MEETING: f64 = 8.0;

/// Whether a line is solid on one side of a point and broken on the other, each for long enough to show it: the
/// broken side three marks, the solid side three of the other's periods.
fn style_changes_at(pts: &[[f64; 2]], i: usize, ink: &dyn Fn(f64, f64) -> bool) -> bool {
    if i == 0 || i + 1 >= pts.len() {
        return false;
    }
    let (left, right) = (&pts[..=i], &pts[i..]);
    let (a, b) = (style_along(left, ink), style_along(right, ink));
    let length = |p: &[[f64; 2]]| p.windows(2).map(|w| v8::hypot(&[w[1][0] - w[0][0], w[1][1] - w[0][1]])).sum::<f64>();
    let shown = |broken: &LineStyle, solid: &[[f64; 2]]| broken.marks >= 3 && broken.period.is_some_and(|p| length(solid) > 3.0 * p);
    match (a.solid, b.solid) {
        (true, false) => shown(&b, left),
        (false, true) => shown(&a, right),
        _ => false,
    }
}

/// The edges of a band that were found, each as a line.
fn band_edges(band: &plottracer_core::algorithms::band_find::Band) -> Vec<Vec<(f64, f64)>> {
    use plottracer_core::algorithms::error_bar_find::ErrorEnd;
    let of = |ends: &Vec<[ErrorEnd; 2]>| [0, 1].map(|k| ends.iter().filter_map(|e| if let ErrorEnd::Found { end, .. } = e[k] { Some((end.x, end.y)) } else { None }).collect());
    std::iter::once(&band.edges).chain(&band.outer).flat_map(of).filter(|e: &Vec<_>| e.len() > 1).collect()
}

/// Whether a point lies on a line, or as near as a drawn line's own width.
fn beside_line(p: (f64, f64), line: &[(f64, f64)]) -> bool {
    line.windows(2).any(|w| {
        let (d, q) = ((w[1].0 - w[0].0, w[1].1 - w[0].1), (p.0 - w[0].0, p.1 - w[0].1));
        let long = d.0 * d.0 + d.1 * d.1;
        let t = if long > 0.0 { ((q.0 * d.0 + q.1 * d.1) / long).clamp(0.0, 1.0) } else { 0.0 };
        (q.0 - t * d.0).hypot(q.1 - t * d.1) <= 4.0
    })
}

struct AutoRun {
    /// The inks of the series on the figure's other value axis.
    elsewhere: Vec<Rgb>,
    plan: Vec<AutoExtractStep>,
    entries: Vec<LegendEntry>,
    error_bars: Vec<Option<ErrorBarsSeen>>,
    /// Where each step's points go, followed through every removal.
    into_of: Vec<Option<usize>>,
    /// One short line per entry, in the legend's order.
    said: Vec<Option<String>>,
    places: Vec<LinePlace>,
    read_any: bool,
    lines_read: bool,
    /// What the marker model saw, asked once.
    markers: Option<Result<Vec<SeenMarker>, String>>,
    /// The entries from this one on were found by their markers, not by their ink.
    by_markers: usize,
    /// Whether the figure is a scatter plot by its markers, asked once.
    scatter_plot: Option<bool>,
    /// The colors nobody named that were left out: they have no markers and draw no line across such a figure.
    no_data: usize,
    any_places: bool,
    bars: Vec<DetectedBarProposal>,
    img: Arc<Raster>,
}

/// Of a line with markers on it, more than this is in the markers; of one the markers are only letters near, less.
const MOSTLY_LINE: f64 = 0.3;

impl AutoRun {
    fn name(&self, entry: usize) -> String {
        match &self.plan[entry] {
            AutoExtractStep::Read { name, .. } | AutoExtractStep::ReadWith { name, .. } | AutoExtractStep::Skip { name, .. } => name.clone(),
        }
    }

    /// A problem with an entry as a whole is placed at the entry, in the legend.
    fn at_entry(&mut self, entry: usize, text: String) {
        let b = self.entries[entry].text_box;
        self.places.push(LinePlace::new(PlaceSort::Legend, [(b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0], text));
        self.any_places = true;
    }

    fn not_read(&mut self, entry: usize, why: String) {
        let own = js::trim(&self.entries[entry].name).to_string();
        let own = if own.is_empty() { self.name(entry) } else { own };
        self.said[entry] = Some(auto_extract_not_read(&own));
        self.at_entry(entry, why);
    }
}

fn or<'a>(names: &'a str, else_: &'a str) -> &'a str {
    if names.is_empty() { else_ } else { names }
}

/// A place Find lines reported, said with its lines' names as they are when it is shown.
fn said_place(p: &Place, ids: Vec<f64>) -> LinePlace {
    let with = |names: &str| if names.is_empty() { String::new() } else { format!(" ({names})") };
    match (p.kind, p.bars) {
        (PlaceKind::Errorbars, Some(n)) if n > 0 => LinePlace::about(PlaceSort::ErrorBars, p.at, ids, move |_| {
            format!("{n} error bar{} in this color {} not read: they are not data. To capture them, use Error bars (add to a traced series).", s(n), if n == 1 { "is" } else { "are" })
        }),
        (PlaceKind::Bridge, ..) => LinePlace::about(PlaceSort::Bridge, p.at, ids, move |names| format!("Lines meet here and were joined across it{} - check each carries on the right way.", with(names))),
        (PlaceKind::Split, ..) => LinePlace::about(PlaceSort::Split, p.at, ids, move |names| {
            format!("Unsure how the lines carry on here, so the pieces were left apart{} - if they are one line, pick one in the series list and choose the other in Join with.", with(names))
        }),
        (PlaceKind::Overlap, ..) => LinePlace::about(PlaceSort::Overlap, p.at, ids, move |names| {
            format!("These lines lie on top of each other{}: the figure draws both. If they are one series, pick the one to drop in the series list and press Delete.", with(names))
        }),
        (PlaceKind::End, ..) => LinePlace::about(PlaceSort::End, p.at, ids, move |names| {
            format!("{} stops here, inside the plot - if it carries on, pick it in the series list and choose the next piece in Join with.", or(names, "A line"))
        }),
        _ => LinePlace::about(PlaceSort::Unresolved, p.at, ids, |_| "Lines run together closer than the pixels can separate - this stretch is not recorded as a line.".into()),
    }
}
