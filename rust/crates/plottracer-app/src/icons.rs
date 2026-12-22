//! The icon set (`icons/`), drawn from the same SVG files the web app uses and tinted where they are shown.

use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::HashMap;

macro_rules! icons {
    ($($name:ident = $path:literal),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Icon { $($name),+ }
        impl Icon {
            pub const ALL: &'static [Icon] = &[$(Icon::$name),+];
            fn svg(self) -> &'static str {
                match self { $(Icon::$name => include_str!(concat!("../../../../icons/", $path))),+ }
            }
        }
    };
}

icons! {
    Hand = "hand.svg", Delete = "delete.svg", Erase = "erase.svg", Open = "open.svg", Undo = "undo.svg", Redo = "redo.svg",
    Settings = "settings.svg", SelectBox = "select-rectangle.svg", SelectLasso = "select-lasso.svg", Plus = "plus.svg",
    Image = "custom/image.svg", Save = "custom/save.svg", Export = "custom/export.svg", GridRemoval = "custom/grid-removal.svg",
    CurveFit = "custom/curve-fit.svg", Geometry = "custom/geometry.svg", Help = "custom/help.svg", Measure = "custom/measure.svg",
    ImageEdit = "custom/image-edit.svg", ErrorBars = "custom/error-bars.svg", Interpolate = "custom/interpolate.svg",
    Camera = "custom/camera.svg", Warning = "custom/warning.svg", AutoTrace = "custom/auto-trace.svg", Legend = "custom/legend.svg",
    SelectSeries = "custom/select-series.svg", SelectPoint = "custom/select-point.svg", PlacePoint = "custom/place-point.svg",
    ChevronDown = "custom/chevron-down.svg", CutLine = "custom/cut-line.svg", SegmentFill = "custom/segment-fill.svg",
    MarksVisible = "custom/marks-visible.svg", MarksHidden = "custom/marks-hidden.svg", Eyedropper = "custom/eyedropper.svg",
    GraphXy = "custom/graph-xy.svg", GraphHistogram = "custom/graph-histogram.svg", GraphHeatmap = "custom/graph-heatmap.svg",
    GraphBar = "custom/graph-bar.svg", GraphLine = "custom/graph-categorical-line.svg", BoxPlot = "custom/box-plot.svg",
    GraphCandlestick = "custom/graph-candlestick.svg", GraphSpan = "custom/graph-span.svg", GraphStacked = "custom/graph-stacked.svg",
    GraphPolar = "custom/graph-polar.svg", GraphTernary = "custom/graph-ternary.svg", GraphMap = "custom/graph-map.svg",
    GraphCcr = "custom/graph-ccr.svg", GraphSpider = "custom/graph-spider.svg", GraphPie = "custom/graph-pie.svg",
    GraphContour = "custom/graph-contour.svg",
}

/// Drawn this many times the 24 px box, so an icon stays sharp on a high-density screen.
const OVERSAMPLE: u32 = 4;

/// An icon as white ink on nothing: the caller's tint is then its color, as `currentColor` is in the web app.
fn raster(icon: Icon) -> Result<ColorImage, String> {
    let svg = icon.svg().replace("currentColor", "#ffffff");
    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).map_err(|e| e.to_string())?;
    let side = 24 * OVERSAMPLE;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(side, side).ok_or("no pixmap")?;
    let k = side as f32 / tree.size().width().max(tree.size().height());
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(k, k), &mut pixmap.as_mut());
    // an icon drawn without currentColor is black: only its coverage is kept, so every icon takes the tint
    let pixels = pixmap.pixels().iter().map(|p| egui::Color32::from_white_alpha(p.alpha())).collect();
    Ok(ColorImage::new([side as usize, side as usize], pixels))
}

#[derive(Default)]
pub struct Icons(HashMap<Icon, TextureHandle>);

impl Icons {
    pub fn image(&mut self, ctx: &Context, icon: Icon, size: f32) -> egui::Image<'static> {
        let t = self.0.entry(icon).or_insert_with(|| {
            let img = raster(icon).unwrap_or_else(|_| ColorImage::filled([1, 1], egui::Color32::TRANSPARENT));
            ctx.load_texture(format!("icon-{icon:?}"), img, TextureOptions::LINEAR)
        });
        egui::Image::from_texture((t.id(), egui::vec2(size, size)))
    }
}

/// A graph type's glyph, by the type's id.
pub fn graph_type_icon(id: &str) -> Icon {
    match id {
        "histogram" => Icon::GraphHistogram,
        "heatmap" => Icon::GraphHeatmap,
        "contour" => Icon::GraphContour,
        "bar" => Icon::GraphBar,
        "categorical" => Icon::GraphLine,
        "boxplot" => Icon::BoxPlot,
        "candlestick" => Icon::GraphCandlestick,
        "stacked" => Icon::GraphStacked,
        "span" => Icon::GraphSpan,
        "polar" => Icon::GraphPolar,
        "ternary" => Icon::GraphTernary,
        "map" => Icon::GraphMap,
        "ccr" => Icon::GraphCcr,
        "spider" => Icon::GraphSpider,
        "pie" => Icon::GraphPie,
        _ => Icon::GraphXy,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_draws_something() {
        for &i in Icon::ALL {
            let img = raster(i).unwrap_or_else(|e| panic!("{i:?}: {e}"));
            assert!(img.pixels().iter().any(|p| p.a() > 128), "{i:?} is blank");
        }
    }

    #[test]
    fn every_graph_type_but_xy_has_its_own_glyph() {
        for c in plottracer_engine::axes_type_configs::all_axes_type_configs() {
            assert_eq!(graph_type_icon(c.id) == Icon::GraphXy, c.id == "xy", "{}", c.id);
        }
    }
}
