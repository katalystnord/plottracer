//! The boxes of a box plot and the candles of a candlestick chart, found on the picture and recorded by their marks.
//! Cases: docs/v3.5-boxes-cases.md.

use crate::raster::Raster;
use crate::workspace::Workspace;
use plottracer_core::algorithms::box_find::{find_boxes, FoundBox};
use plottracer_core::algorithms::find_lines::ink::Rgb;
use plottracer_core::algorithms::line_style::paper_colour;
use plottracer_core::algorithms::sample_pixel::PixelSource;
use plottracer_engine::auto_extract::SAME_INK;
use plottracer_engine::axes_type_configs::AutoExtractKind;

fn far(a: &Rgb, b: &Rgb) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

fn s(n: usize) -> &'static str {
    if n == 1 { "" } else { "es" }
}

/// The color a box is told by: its fill, or its line where it is filled with the paper's color or with white.
fn color_of(b: &FoundBox, paper: &Rgb) -> Rgb {
    let bare = far(&b.fill, paper) < SAME_INK / 2.0 || far(&b.fill, &[255.0; 3]) < SAME_INK / 2.0;
    if bare { b.line } else { b.fill }
}

/// Every box with the color it is told by.
type Seen = Vec<(FoundBox, Rgb)>;

impl Workspace {
    pub(crate) fn reads_boxes(&self) -> bool {
        self.session.get_config().auto_extract_kind == Some(AutoExtractKind::Boxes)
    }

    fn boxes_on(&self, img: &Raster) -> Seen {
        let source = PixelSource { data: &img.rgba, width: img.width, height: img.height };
        let r = self.search_region().map_or((0.0, 0.0, img.width as f64, img.height as f64), |r| (r.x, r.y, r.width, r.height));
        let paper = paper_colour(&img.rgba, img.width, img.height);
        find_boxes(&source, r, self.session.is_rotated_bar()).into_iter().map(|b| { let c = color_of(&b, &paper); (b, c) }).collect()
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
        let mut colors: Vec<Rgb> = Vec::new();
        for (_, c) in &seen {
            if !colors.iter().any(|k| far(k, c) < SAME_INK) {
                colors.push(*c);
            }
        }
        if one {
            colors.truncate(1);
        }
        (colors, one)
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
        let (placed, open) = self.session.add_found_boxes(&boxes);
        let plural = if noun == "box" { s(placed) } else if placed == 1 { "" } else { "s" };
        let missing = match open {
            0 => String::new(),
            1 => format!(" One {noun} has no median drawn that could be told: place it by hand."),
            n => format!(" {n} {noun}{} have no median drawn that could be told: place it by hand.", if noun == "box" { "es" } else { "s" }),
        };
        Ok((format!("Placed {placed} {noun}{plural}, each by its {} marks.{missing}", if noun == "candle" { "four" } else { "five" }), placed > 0))
    }
}
