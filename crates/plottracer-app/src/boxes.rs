//! The boxes of a box plot and the candles of a candlestick chart, found on the picture and recorded by their marks.
//! Cases: docs/v3.5-boxes-cases.md.

use crate::raster::Raster;
use crate::workspace::Workspace;
use plottracer_core::algorithms::box_find::{find_boxes, FoundBox};
use plottracer_core::algorithms::interval_find::find_intervals;
use plottracer_core::algorithms::box_outliers::find_outliers;
use plottracer_core::algorithms::find_lines::ink::Rgb;
use plottracer_core::algorithms::line_style::paper_colour;
use plottracer_core::algorithms::sample_pixel::PixelSource;
use plottracer_engine::auto_extract::{SAME_FILL, SAME_INK};
use plottracer_engine::axes_type_configs::AutoExtractKind;
use plottracer_engine::legend_read::{legend_samples, LegendEntry};

fn far(a: &Rgb, b: &Rgb) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

fn s(n: usize) -> &'static str {
    if n == 1 { "" } else { "es" }
}

/// What is said of the points found beyond the whiskers.
pub(crate) fn said_of_outliers(n: usize, series: &str) -> Option<String> {
    (n > 0).then(|| format!("{n} point{} beyond the whiskers {} in the series \u{201c}{series} outliers\u{201d}.", if n == 1 { "" } else { "s" }, if n == 1 { "is" } else { "are" }))
}

/// The color a box is told by: its fill, or its line where it is filled with the paper's color or with white.
fn color_of(b: &FoundBox, paper: &Rgb) -> Rgb {
    let bare = far(&b.fill, paper) < SAME_INK / 2.0 || far(&b.fill, &[255.0; 3]) < SAME_INK / 2.0;
    if bare { b.line } else { b.fill }
}

/// Every box with the color it is told by.
type Seen = Vec<(FoundBox, Rgb)>;

/// `strong`, as faint as `c` is on this paper: a thin line is drawn part ink, part paper.
fn toward(paper: &Rgb, strong: &Rgb, c: &Rgb) -> Rgb {
    let (full, part) = (far(strong, paper), far(c, paper));
    let t = if full > 0.0 { part / full } else { 0.0 };
    [0, 1, 2].map(|k| paper[k] + (strong[k] - paper[k]) * t)
}

/// The commonest color inside a legend's sample.
fn commonest(img: &Raster, b: &plottracer_core::algorithms::find_lines::ink::Box) -> Option<Rgb> {
    let inset = |a: f64, z: f64| ((a + (z - a) * 0.15).max(0.0) as usize, (z - (z - a) * 0.15).max(0.0) as usize);
    let ((x0, x1), (y0, y1)) = (inset(b.x0, b.x1), inset(b.y0, b.y1));
    let mut seen: std::collections::HashMap<[u8; 3], (usize, [f64; 3])> = Default::default();
    for y in y0..=y1.min(img.height - 1) {
        for x in x0..=x1.min(img.width - 1) {
            let p = &img.rgba[(y * img.width + x) * 4..][..3];
            let e = seen.entry([p[0] / 24, p[1] / 24, p[2] / 24]).or_default();
            e.0 += 1;
            (0..3).for_each(|k| e.1[k] += f64::from(p[k]));
        }
    }
    seen.values().max_by_key(|e| (e.0, e.1[0] as u64)).map(|e| e.1.map(|v| v / e.0 as f64))
}

impl Workspace {
    pub(crate) fn reads_boxes(&self) -> bool {
        self.session.get_config().auto_extract_kind == Some(AutoExtractKind::Boxes)
    }

    /// How many rows with a marker and both ends of an interval the data area shows, read lying down.
    pub(crate) fn rows_on(&self, img: &Raster) -> usize {
        let source = PixelSource { data: &img.rgba, width: img.width, height: img.height };
        find_intervals(&source, self.boxes_area(img), true).iter().filter(|r| r.marks[0].is_some() && r.marks[4].is_some()).count()
    }

    /// A forest plot, whose rows are read as boxes are: a line with something wider on it.
    pub(crate) fn reads_rows(&self) -> bool {
        self.config_id == "forest"
    }

    /// What the interval of a row is called: as typed in the Error bars card, or as the figure prints it, or just that.
    fn interval_name(&self) -> String {
        let typed = self.error_bars.base_name.trim();
        let printed = self.error_bars.printed.first().map(|p| p.0.as_str());
        if typed.is_empty() { printed.unwrap_or("Interval") } else { typed }.to_string()
    }

    fn boxes_area(&self, img: &Raster) -> (f64, f64, f64, f64) {
        self.search_region().map_or((0.0, 0.0, img.width as f64, img.height as f64), |r| (r.x, r.y, r.width, r.height))
    }

    fn boxes_on(&self, img: &Raster) -> Seen {
        let source = PixelSource { data: &img.rgba, width: img.width, height: img.height };
        let paper = paper_colour(&img.rgba, img.width, img.height);
        let (area, lying) = (self.boxes_area(img), self.session.is_rotated_bar());
        let found = if self.reads_rows() { find_intervals(&source, area, lying) } else { find_boxes(&source, area, lying) };
        plottracer_core::reading_record::note("boxes seen", || serde_json::json!(found.iter().map(|b| format!("{b:?}")).collect::<Vec<_>>()));
        found.into_iter().map(|b| { let c = color_of(&b, &paper); (b, c) }).collect()
    }

    pub(crate) fn found_boxes(&self, img: &Raster) -> Vec<FoundBox> {
        self.boxes_on(img).into_iter().map(|b| b.0).collect()
    }

    /// The colors that tell the boxes apart, with no legend. Where no two boxes share a category they are one series,
    /// whatever their colors, and so are candles, whose color is their direction.
    pub(crate) fn box_colors(&self, img: &Raster) -> (Vec<Rgb>, bool) {
        let seen = self.boxes_on(img);
        let lying = self.session.is_rotated_bar();
        let mut bands: Vec<Option<usize>> = seen.iter().map(|(b, _)| {
            let (x, y) = ((b.across.0 + b.across.1) / 2.0, b.marks[1].unwrap_or(0.0));
            if lying { self.session.category_band_at(y, x) } else { self.session.category_band_at(x, y) }
        }).collect();
        let n = bands.len();
        bands.sort_unstable();
        bands.dedup();
        let one = self.session.get_config().tuple_noun == Some("candle") || (bands.len() == n && !bands.contains(&None));
        let paper = paper_colour(&img.rgba, img.width, img.height);
        let mut colors: Vec<Rgb> = Vec::new();
        let mut lines: Vec<Rgb> = Vec::new();
        for (b, c) in &seen {
            // a thin outline is drawn fainter than it is; a fill is not
            let faint = *c == b.line && lines.iter().any(|k| far(&toward(&paper, k, c), c) < SAME_INK / 2.0);
            if !faint && !colors.iter().any(|k| far(k, c) < SAME_INK) {
                if *c == b.line {
                    lines.push(*c);
                }
                colors.push(*c);
            }
        }
        if one {
            colors.truncate(1);
        }
        let one = one || colors.len() == 1;
        (colors, one)
    }

    pub(crate) fn color_of_box(&self, b: &FoundBox) -> Rgb {
        self.image.as_ref().map_or(b.fill, |i| color_of(b, &paper_colour(&i.rgba, i.width, i.height)))
    }

    /// The boxes of each legend entry, by what fills them: that tells white boxes from gray ones, whose outlines are
    /// alike. None where it cannot be asked: no legend, an entry whose sample was not seen, or two filled alike.
    pub(crate) fn boxes_by_fill(&mut self, entries: &[LegendEntry]) -> Option<Vec<Vec<FoundBox>>> {
        if !self.reads_boxes() || entries.len() < 2 {
            return None;
        }
        let l = self.session.get_legend_region()?;
        let legend = plottracer_core::algorithms::find_lines::ink::Box { x0: l.x, y0: l.y, x1: l.x + l.width, y1: l.y + l.height };
        let (parts, whole, img) = (self.parts_on_figure()?, self.image.clone()?, self.reading_image()?);
        let fills: Vec<Rgb> = legend_samples(entries, &parts, &legend, &whole.rgba, whole.width, whole.height)?.iter().map(|b| commonest(&whole, b)).collect::<Option<_>>()?;
        if (0..fills.len()).any(|i| (0..i).any(|j| far(&fills[i], &fills[j]) < SAME_FILL)) {
            return None;
        }
        let mut read = vec![Vec::new(); entries.len()];
        for (b, _) in self.boxes_on(&img) {
            let (i, off) = fills.iter().map(|f| far(f, &b.fill)).enumerate().min_by(|a, b| a.1.total_cmp(&b.1))?;
            if off <= 2.0 * SAME_INK {
                read[i].push(b);
            }
        }
        Some(read)
    }

    /// Records these boxes in the active series, and the points beyond their whiskers in one beside it: how many boxes,
    /// how many of them with a mark that could not be told, and how many points.
    pub(crate) fn record_boxes(&mut self, img: &Raster, boxes: &[FoundBox]) -> (usize, usize, usize) {
        if self.reads_rows() {
            let name = self.interval_name();
            let (placed, open) = self.session.add_found_rows(boxes, &name);
            return (placed, open, 0);
        }
        let (placed, open) = self.session.add_found_boxes(boxes);
        if self.session.get_config().id != "boxplot" {
            return (placed, open, 0);
        }
        // every box of the figure has a say in what is one of its markers, and what a label
        let all: Vec<FoundBox> = self.boxes_on(img).into_iter().map(|b| b.0).collect();
        let source = PixelSource { data: &img.rgba, width: img.width, height: img.height };
        let far = find_outliers(&source, self.boxes_area(img), self.session.is_rotated_bar(), &all);
        let mine: Vec<(f64, f64)> = all.iter().zip(far).filter(|(b, _)| boxes.contains(b)).flat_map(|(_, o)| o).collect();
        (placed, open, self.session.add_found_outliers(&mine))
    }

    /// The boxes of a color, each by its marks. In Auto-extract the other series' colors are known, and where one series
    /// holds every box the color is not asked.
    pub(crate) fn trace_boxes(&mut self, img: &Raster, target: Rgb) -> Result<(String, bool), String> {
        let noun = self.session.get_config().tuple_noun.unwrap_or("box");
        let (tolerance, every, others) = (self.extraction.inputs.tolerance, self.extraction.every_bubble, self.extraction.other_bubbles.clone());
        let mine = |b: &FoundBox, c: &Rgb| {
            let off = far(c, &target).min(far(&b.line, &target)).min(far(&b.fill, &target));
            every || (off <= tolerance && others.iter().all(|o| far(c, o) >= far(c, &target)))
        };
        let boxes: Vec<FoundBox> = self.boxes_on(img).into_iter().filter(|(b, c)| mine(b, c)).map(|(b, _)| b).collect();
        if boxes.is_empty() {
            return Err(format!("No {noun} of this color was found - pick the color inside a {noun} or on its outline, or place its marks by hand with Place points."));
        }
        let (placed, open, far) = self.record_boxes(img, &boxes);
        if noun == "row" {
            let ends = match open {
                0 => String::new(),
                1 => " One has an end that is not drawn on the figure.".into(),
                n => format!(" {n} have an end that is not drawn on the figure."),
            };
            return Ok((format!("Placed {placed} marker{} with the ends of {} interval{}.{ends}", if placed == 1 { "" } else { "s" }, if placed == 1 { "its" } else { "their" }, if placed == 1 { "" } else { "s" }), placed > 0));
        }
        let plural = if noun == "box" { s(placed) } else if placed == 1 { "" } else { "s" };
        let missing = match open {
            0 => String::new(),
            1 => format!(" One {noun} has no median drawn that could be told: place it by hand."),
            n => format!(" {n} {noun}{} have no median drawn that could be told: place it by hand.", if noun == "box" { "es" } else { "s" }),
        };
        let beyond = said_of_outliers(far, &self.session.get_dataset().name).map_or_else(String::new, |t| format!(" {t}"));
        Ok((format!("Placed {placed} {noun}{plural}, each by its {} marks.{missing}{beyond}", if noun == "candle" { "four" } else { "five" }), placed > 0))
    }
}
