//! The graph type a figure's marks show, for the types the picture classifiers do not know: a bubble chart looks like a
//! scatter plot to them, a mosaic and a stacked bar chart like bars, a candlestick chart like a box plot. Asked once the
//! axes are read. Cases: docs/v3.5-recognized-cases.md.

use crate::workspace::Workspace;
use plottracer_core::algorithms::box_find::FoundBox;
use plottracer_core::algorithms::detected_bars::{with_detected_bars, BarBox};
use plottracer_engine::auto_extract::{entries_from_inks, AreaRect};
use plottracer_engine::legend_read::SampleKind;

/// Bubbles are told from markers by their sizes: the large ones are this many times as wide as the small.
const SIZES_APART: f64 = 1.5;
/// And the large ones are at least this share of the plot's shorter side, where a marker or a letter is less.
const LARGE: f64 = 0.05;

/// How many columns of bars there are, and in how many of them a bar stands on another. A bar's `(from, to)` across the
/// columns, and along them.
fn piled(bars: &[((f64, f64), (f64, f64))]) -> (usize, usize) {
    let wide = |b: &((f64, f64), (f64, f64))| b.0 .1 - b.0 .0;
    let mut columns: Vec<Vec<((f64, f64), (f64, f64))>> = Vec::new();
    for b in bars {
        let own = |o: &((f64, f64), (f64, f64))| {
            let off = 2.0_f64.max(0.1 * wide(b).max(wide(o)));
            (b.0 .0 - o.0 .0).abs() <= off && (b.0 .1 - o.0 .1).abs() <= off
        };
        match columns.iter_mut().find(|c| own(&c[0])) {
            Some(c) => c.push(*b),
            None => columns.push(vec![*b]),
        }
    }
    let high = columns.iter().filter(|c| c.iter().any(|b| c.iter().any(|o| b != o && (b.1 .1 - o.1 .0).abs() <= 3.0))).count();
    (columns.len(), high)
}

/// Where only one whisker is seen it is longer than this, and its box is wider, px: wider than the dash of a line.
const ONE_WHISKER: f64 = 10.0;

/// A stroke by itself, or the paper caught between two lines that cross, can pass for a box; neither has a whisker. One is
/// enough, as the other can be no longer than its cap is thick, unless all of it is as small as a dash.
fn has_whiskers(b: &FoundBox) -> bool {
    let across = b.across.1 - b.across.0;
    let [Some(lo), Some(a), _, Some(b), Some(hi)] = b.marks else { return false };
    let (one, other) = ((lo - a).abs(), (hi - b).abs());
    one.min(other) > 2.0 || (one.max(other) > ONE_WHISKER && across > ONE_WHISKER)
}

impl Workspace {
    /// The type the marks show, where it is another than the one the figure is read as and one of the four above.
    pub(crate) fn type_by_marks(&mut self) -> Option<&'static str> {
        if self.drawing().is_some() {
            return None;
        }
        let img = self.reading_image()?;
        if !self.session.is_calibrated() {
            // numbers along the bottom and none up the side: rows with a name, and an interval on each
            let rows = matches!(self.config_id.as_str(), "xy" | "boxplot") && self.rows_on(&img) >= 3;
            if rows {
                return Some("forest");
            }
            // names along the bottom: boxes stand over them, or lines run
            return self.calib.names_along_the_bottom.then(|| if self.found_boxes(&img).iter().filter(|b| has_whiskers(b)).count() >= 3 { "boxplot" } else { "categorical" });
        }
        match self.config_id.as_str() {
            "xy" => {
                let mut widths: Vec<f64> = self.bubbles_read(&img).iter().map(|c| c.r).collect();
                widths.sort_by(f64::total_cmp);
                let at = |share: f64| widths[((widths.len() - 1) as f64 * share).round() as usize];
                let side = self.search_region().map_or(img.width.min(img.height) as f64, |r| r.width.min(r.height));
                (widths.len() >= 5 && at(0.85) > SIZES_APART * at(0.15) && 2.0 * at(0.85) > LARGE * side).then_some("bubble")
            }
            "bar" => {
                if self.is_a_mosaic(&img) {
                    return Some("mosaic");
                }
                let lying = self.session.is_rotated_bar();
                let bars = with_detected_bars(&[], &self.bars_on_figure()?, |_| true, |_| true, |b: &BarBox| *b);
                let sides: Vec<_> = bars
                    .iter()
                    .map(|b| {
                        let (x, y) = ((b.start.x.min(b.end.x), b.start.x.max(b.end.x)), (b.start.y.min(b.end.y), b.start.y.max(b.end.y)));
                        if lying { (y, x) } else { (x, y) }
                    })
                    .collect();
                let (columns, high) = piled(&sides);
                (columns >= 2 && high * 5 >= columns * 3).then_some("stacked")
            }
            "boxplot" => {
                let boxes = self.found_boxes(&img);
                if !boxes.iter().any(has_whiskers) && !self.session.is_rotated_bar() && self.lines_run(&img) {
                    return Some("categorical");
                }
                let bare = boxes.iter().filter(|b| b.marks[2].is_none()).count();
                (boxes.len() >= 3 && bare * 5 >= boxes.len() * 4).then_some("candlestick")
            }
            _ => None,
        }
    }

    /// Whether an ink in the plot runs on as a line does.
    fn lines_run(&self, img: &crate::raster::Raster) -> bool {
        let Some(area) = self.session.get_data_area() else { return false };
        let inks = entries_from_inks(&img.rgba, img.width, img.height, AreaRect { x: area.x, y: area.y, width: area.width, height: area.height });
        inks.iter().any(|i| i.entry.sample == Some(SampleKind::Line))
    }

    /// Columns of several tiles, of different widths, that fill the plot.
    fn is_a_mosaic(&self, img: &crate::raster::Raster) -> bool {
        let Some(area) = self.search_region() else { return false };
        let tiles = self.tiles_on(img);
        let mut strips: Vec<(f64, f64, usize, f64)> = Vec::new();
        let across = |t: &plottracer_core::algorithms::mosaic_read::MosaicTile, lying: bool| if lying { (t.y0, t.y1, t.x1 - t.x0) } else { (t.x0, t.x1, t.y1 - t.y0) };
        // the tiles of one strip share its sides
        let lying = tiles.iter().filter(|t| tiles.iter().any(|o| o != *t && (o.y0 - t.y0).abs() < 1.5 && (o.y1 - t.y1).abs() < 1.5)).count()
            > tiles.iter().filter(|t| tiles.iter().any(|o| o != *t && (o.x0 - t.x0).abs() < 1.5 && (o.x1 - t.x1).abs() < 1.5)).count();
        for t in &tiles {
            let (a, b, long) = across(t, lying);
            match strips.iter_mut().find(|s| (s.0 - a).abs() < 1.5 && (s.1 - b).abs() < 1.5) {
                Some(s) => {
                    s.2 += 1;
                    s.3 += long;
                }
                None => strips.push((a, b, 1, long)),
            }
        }
        let (wide, long) = if lying { (area.height, area.width) } else { (area.width, area.height) };
        let widths = || strips.iter().map(|s| s.1 - s.0);
        strips.len() >= 2
            && strips.iter().all(|s| s.2 >= 2 && s.3 > 0.93 * long)
            && widths().sum::<f64>() > 0.9 * wide
            && widths().fold(0.0, f64::max) > 1.15 * widths().fold(f64::INFINITY, f64::min)
    }
}

#[cfg(test)]
mod tests {
    use super::{has_whiskers, piled};
    use plottracer_core::algorithms::box_find::FoundBox;

    #[test]
    fn a_box_has_whiskers_where_a_stroke_and_a_sliver_between_lines_have_none() {
        let wide = |by: f64, m: [f64; 5]| has_whiskers(&FoundBox { across: (186.0, 186.0 + by), marks: m.map(Some), fill: [255.0; 3], line: [0.0; 3] });
        let marked = |m| wide(10.0, m);
        assert!(marked([100.0, 120.0, 130.0, 150.0, 170.0]));
        assert!(wide(130.0, [41.5, 41.5, 47.6, 64.4, 352.5]), "one of them is hardly there");
        assert!(!wide(7.0, [349.0, 364.0, 370.0, 370.0, 370.0]), "the dash of a line");
        assert!(!marked([160.0; 5]));
        assert!(!marked([160.2, 160.2, 163.7, 167.3, 167.3]));
    }

    #[test]
    fn bars_side_by_side_are_not_piled_and_bars_on_bars_are() {
        let bar = |x: f64, y: (f64, f64)| ((x, x + 20.0), y);
        assert_eq!(piled(&[bar(10.0, (50.0, 200.0)), bar(31.0, (80.0, 200.0)), bar(70.0, (20.0, 200.0))]), (3, 0));
        assert_eq!(piled(&[bar(10.0, (120.0, 200.0)), bar(10.5, (60.0, 119.0)), bar(70.0, (100.0, 200.0)), bar(70.0, (40.0, 100.5)), bar(130.0, (90.0, 200.0))]), (3, 2));
    }
}
