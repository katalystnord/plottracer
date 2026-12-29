//! The corners of a ternary diagram, placed from what was read. Cases: docs/v3.8-autotrace-cases.md.

use crate::raster::Raster;
use crate::workspace::Workspace;
use plottracer_core::algorithms::color_filter::FilterRegion;
use plottracer_core::algorithms::line_style::paper_colour;
use plottracer_engine::ternary_read::TernaryRead;

const NOT_FOUND: &str = "No triangle was found on this figure. Click its three corners, going round it, and name each as the figure does.";
const A_PART: &str = "The numbers along the sides do not run from nothing to all of it, so this is a part of a ternary diagram, and its corners do not stand for one component alone. Such a figure cannot be calibrated yet.";

/// A marker on a side reaches this far out of the triangle, as a share of the side.
const OUTSIDE: f64 = 0.02;

impl Workspace {
    fn triangle(&self) -> Option<[(f64, f64); 3]> {
        let placed = self.session.get_placed_points();
        if self.config_id != "ternary" || !self.session.is_calibrated() {
            return None;
        }
        let at = |k: &str| placed.get(k).map(|p| (p.px, p.py));
        Some([at("a")?, at("b")?, at("c")?])
    }

    /// Where the data of a ternary diagram is.
    pub(crate) fn ternary_region(&self) -> Option<FilterRegion> {
        let t = self.triangle()?;
        let of = |f: fn(&(f64, f64)) -> f64| (t.iter().map(f).fold(f64::MAX, f64::min), t.iter().map(f).fold(f64::MIN, f64::max));
        let ((x0, x1), (y0, y1)) = (of(|p| p.0), of(|p| p.1));
        let more = OUTSIDE * (x1 - x0);
        Some(FilterRegion { x: x0 - more, y: y0 - more, width: x1 - x0 + 2.0 * more, height: y1 - y0 + 2.0 * more })
    }

    /// The figure with nothing around its triangle but the legend, and without its sides and gridlines: the names, the
    /// numbers and those lines are no data.
    pub(crate) fn triangle_alone(&self, img: &Raster) -> Option<Raster> {
        let t = self.triangle()?;
        let more = OUTSIDE * (t[1].0 - t[0].0).hypot(t[1].1 - t[0].1);
        let c = ((t[0].0 + t[1].0 + t[2].0) / 3.0, (t[0].1 + t[1].1 + t[2].1) / 3.0);
        let sides = [0, 1, 2].map(|i| {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            let long = (b.0 - a.0).hypot(b.1 - a.1);
            let n = ((b.1 - a.1) / long, (a.0 - b.0) / long);
            let s = if (c.0 - a.0) * n.0 + (c.1 - a.1) * n.1 > 0.0 { -1.0 } else { 1.0 };
            (a, (s * n.0, s * n.1))
        });
        let legend = self.session.get_legend_region();
        let paper = paper_colour(&img.rgba, img.width, img.height);
        let mut rgba = img.rgba.clone();
        for (i, p) in rgba.chunks_exact_mut(4).enumerate() {
            let (x, y) = ((i % img.width) as f64, (i / img.width) as f64);
            let out = sides.iter().any(|(a, n)| (x - a.0) * n.0 + (y - a.1) * n.1 > more);
            if out && !legend.as_ref().is_some_and(|l| x >= l.x && y >= l.y && x <= l.x + l.width && y <= l.y + l.height) {
                (0..3).for_each(|k| p[k] = paper[k].round() as u8);
            }
        }
        let mut alone = Raster { rgba, width: img.width, height: img.height };
        plottracer_core::algorithms::triangle::without_its_lines(&mut alone.rgba, img.width, img.height, &t);
        Some(alone)
    }

    /// The three corners with their names, as clicks and typed names would place them: one press is one undo step.
    pub(crate) fn place_ternary(&mut self, read: Option<&TernaryRead>) {
        let Some(read) = read else {
            self.calib.refusal = Some(NOT_FOUND.into());
            return;
        };
        if read.part {
            self.calib.refusal = Some(A_PART.into());
            return;
        }
        self.calib.refusal = None;
        if let Some(hundred) = read.hundred {
            self.session.set_option("isRange100", &hundred.to_string());
        }
        let keys: Vec<String> = self.session.get_steps().into_iter().map(|s| s.key).collect();
        for ((key, (x, y)), name) in keys.iter().zip(read.corners).zip(&read.names) {
            self.place_values(key, x, y, &[name.clone().unwrap_or_default()]);
        }
        self.commit();
        let named = read.names.iter().filter(|n| n.is_some()).count();
        let names = match named {
            3 => "Check their names against the figure.".to_string(),
            0 if read.sides_named => "The names stand along the sides, and no numbers tell which corner each is for: type them.".to_string(),
            0 => "No names were read: type them as the figure has them.".to_string(),
            n => format!("{n} of their names were read: type the others, and check them."),
        };
        let range = if read.hundred.is_none() { " No numbers were read, so check whether it counts to 100 or to 1." } else { "" };
        self.notice = Some(format!("The three corners are placed. {names}{range}"));
    }
}
