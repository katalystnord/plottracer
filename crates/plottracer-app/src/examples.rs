//! The bundled example figures (`ui/src/examples.ts`): Help's list, and the figures the Trace Challenge draws from.

use crate::app::PlotTracerApp;
use crate::icons::{graph_type_icon, Icon};
use crate::raster::Raster;
use crate::workspace::{AfterDiscard, Confirm, Workspace};
use std::sync::Arc;

pub struct Example {
    pub id: &'static str,
    pub name: &'static str,
    /// The graph type it opens as.
    pub axes: &'static str,
    /// The file itself: the app carries its examples.
    pub bytes: &'static [u8],
    /// A paged document rather than one picture.
    pub pdf: bool,
}

const fn image(id: &'static str, name: &'static str, axes: &'static str, bytes: &'static [u8]) -> Example {
    Example { id, name, axes, bytes, pdf: false }
}

macro_rules! sample {
    ($file:literal) => {
        include_bytes!(concat!("../../../samples/", $file))
    };
}

pub static EXAMPLES: [Example; 37] = [
    image("xy", "Stress-strain curve", "xy", sample!("xy-stress-strain.png")),
    image("xy-multi", "Multiseries - 4 curves", "xy", sample!("xy-multiseries-modulus.png")),
    image("scatter", "Scatter - modulus vs. crosslinker", "xy", sample!("scatter-crosslink-modulus.png")),
    image("dashed", "Dashed curves - dash-coded release", "xy", sample!("xy-dashed-release.png")),
    image("xy-two-y", "Fermentation - two Y axes", "xy", sample!("xy-two-y-axes-fermentation.png")),
    image("errorbar", "Error bars - tensile strength ± SD", "xy", sample!("errorbar-tensile-cure.png")),
    image("errorbar-asym", "Error bars - asymmetric 95% CI", "xy", sample!("errorbar-failure-time-asymmetric.png")),
    image("band", "Lines with a band - stress relaxation, 95% CI", "xy", sample!("band-stress-relaxation.png")),
    image("histogram", "Pore size distribution", "histogram", sample!("histogram-pore-size.png")),
    image("heatmap", "Weld cross-section temperature", "heatmap", sample!("heatmap-weld-temperature.png")),
    image("heatmap-log", "IC50 assay - named axes, log key", "heatmap", sample!("heatmap-assay-log.png")),
    image("heatmap-mixed", "Time course - named rows, timed columns", "heatmap", sample!("heatmap-timecourse.png")),
    image("bar", "Tensile strength", "bar", sample!("bar-tensile-strength.png")),
    image("bar-broken", "Leached metals - broken axis", "bar", sample!("bar-broken-leaching.png")),
    image("bar-hatched", "Extraction yield - hatched bars", "bar", sample!("bar-hatched-extraction-yield.png")),
    image("bar-grouped", "Cell viability - control vs. treatment", "bar", sample!("bar-grouped-viability.png")),
    image("bar-grouped-missing", "Enzyme activity - a series with a missing bar", "bar", sample!("bar-grouped-missing-assay.png")),
    image("bar-stacked", "Quarterly cost breakdown", "stacked", sample!("bar-stacked-cost.png")),
    image("bubble", "Catalyst screening - size counts", "bubble", sample!("bubble-catalyst-screening.png")),
    image("mosaic", "Packaging market - column widths count", "mosaic", sample!("mosaic-packaging-market.png")),
    image("bar-floating", "Monthly temperature range", "span", sample!("bar-floating-temperature.png")),
    image("candlestick", "Trading week", "candlestick", sample!("candlestick-trading-week.png")),
    image("categorical", "Fibre modulus", "categorical", sample!("categorical-fibre-modulus.png")),
    image("forest", "Cracking after curing - forest plot", "forest", sample!("forest-curing-additive.png")),
    image("boxplot", "Tensile strength (box plot)", "boxplot", sample!("bar-box-plot-tensile-strength.png")),
    image("boxplot-grouped", "Lap shear strength - two boxes to a category", "boxplot", sample!("bar-box-plot-lap-shear.png")),
    image("polar", "Diffusion rate", "polar", sample!("polar-diffusion-rate.png")),
    image("spider", "Material performance profile", "spider", sample!("spider-material-profile.png")),
    image("pie", "Filler composition", "pie", sample!("pie-filler-composition.png")),
    image("pie-exploded", "One slice pulled out", "pie", sample!("pie-exploded-market-share.png")),
    image("donut", "Donut flavours", "pie", sample!("donut-donut-flavours.png")),
    image("pie-tilted", "Tilted / 3D top face", "pie", sample!("pie-tilted-market-segments.png")),
    image("ternary", "Blend composition", "ternary", sample!("ternary-blend-composition.png")),
    image("map", "Collection sites", "map", sample!("map-collection-sites.png")),
    image("contour", "Potential-energy surface", "contour", sample!("contour-potential-energy.png")),
    image("ccr", "Temperature", "ccr", sample!("circular-temperature-recording.png")),
    Example { id: "multipage-pdf", name: "Multi-page PDF - 3 figures", axes: "xy", bytes: sample!("multipage-figures.pdf"), pdf: true },
];

impl Example {
    /// Its graph type's glyph, or that of what it is there to show.
    pub fn icon(&self) -> Icon {
        match self.id {
            "errorbar" | "errorbar-asym" | "band" => Icon::ErrorBars,
            "donut" => Icon::GraphDonut,
            _ => graph_type_icon(self.axes),
        }
    }
}

pub fn example(id: &str) -> Option<&'static Example> {
    EXAMPLES.iter().find(|e| e.id == id)
}

impl Workspace {
    /// Open a bundled example, asking first when that would lose unsaved work.
    pub fn request_example(&mut self, id: &'static str) {
        if self.is_dirty() {
            self.confirm = Some(Confirm::Discard(Box::new(AfterDiscard::OpenExample(id))));
        } else {
            self.open_example(id);
        }
    }

    /// A fresh document over the example, under the graph type it is there to show.
    pub fn open_example(&mut self, id: &str) {
        let Some(e) = example(id) else { return };
        if e.pdf {
            // the window draws its pages (`open_pdf_example`)
            self.pdf_example = Some(e);
            return;
        }
        match Raster::decode(e.bytes) {
            Ok(r) => {
                self.config_id = e.axes.to_string();
                self.suggestion.picked_by_hand();
                self.open_image(Arc::new(r), e.name.to_string());
            }
            Err(_) => self.error = Some("Could not open that example.".into()),
        }
    }
}

impl PlotTracerApp {
    /// Once a frame: an example that is a PDF goes in through the same door as a PDF of the user's own.
    pub(crate) fn open_pdf_example(&mut self, ctx: &egui::Context) {
        if let Some(e) = self.w.pdf_example.take() {
            self.send_out(ctx, move || crate::paged::open(e.bytes.to_vec(), e.name.to_string()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_example_opens_clean_under_its_own_type() {
        for e in EXAMPLES.iter().filter(|e| !e.pdf) {
            let mut w = Workspace::default();
            w.request_example(e.id);
            assert_eq!((w.error.clone(), w.session.get_config().id, w.image_name.as_str()), (None, e.axes, e.name), "{}", e.id);
            assert!(w.image.is_some() && !w.figure_captured && !w.is_dirty() && !w.can_undo());
        }
    }

    #[test]
    fn an_example_asks_before_it_takes_unsaved_work() {
        let mut w = crate::workspace::tests::calibrated();
        w.request_example("pie");
        assert!(matches!(w.confirm, Some(Confirm::Discard(_))) && w.config_id == "xy");
        w.answer(true);
        assert_eq!(w.config_id, "pie");
        assert!(!w.session.is_calibrated());
    }
}
