//! The icon set (`icons/`), drawn from the same SVG files the web app uses and tinted where they are shown.

use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::HashMap;

macro_rules! icons {
    ($($name:ident = $path:literal),+ $(,)?; inline { $($own:ident = $svg:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Icon { $($name,)+ $($own),+ }
        impl Icon {
            pub const ALL: &'static [Icon] = &[$(Icon::$name,)+ $(Icon::$own),+];
            fn svg(self) -> &'static str {
                match self {
                    $(Icon::$name => include_str!(concat!("../../../icons/", $path)),)+
                    $(Icon::$own => concat!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">"#, $svg, "</svg>")),+
                }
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
    GraphXy = "custom/graph-xy.svg", GraphHistogram = "custom/graph-histogram.svg", GraphMosaic = "custom/graph-mosaic.svg", GraphBubble = "custom/graph-bubble.svg", GraphHeatmap = "custom/graph-heatmap.svg",
    GraphBar = "custom/graph-bar.svg", GraphLine = "custom/graph-categorical-line.svg", GraphForest = "custom/graph-forest.svg", BoxPlot = "custom/box-plot.svg",
    GraphCandlestick = "custom/graph-candlestick.svg", GraphSpan = "custom/graph-span.svg", GraphStacked = "custom/graph-stacked.svg",
    GraphPolar = "custom/graph-polar.svg", GraphTernary = "custom/graph-ternary.svg", GraphMap = "custom/graph-map.svg",
    GraphCcr = "custom/graph-ccr.svg", GraphSpider = "custom/graph-spider.svg", GraphPie = "custom/graph-pie.svg", GraphDonut = "custom/graph-donut.svg",
    GraphContour = "custom/graph-contour.svg";
    // the small glyphs the web app draws inside its cards (`MeasureCard.tsx`, `ImageEditCard.tsx`), in a 16 px box
    inline {
        MeasureDistance = r#"<line x1="3" y1="13" x2="13" y2="3"/><circle cx="3" cy="13" r="1.4" fill="currentColor" stroke="none"/><circle cx="13" cy="3" r="1.4" fill="currentColor" stroke="none"/>"#,
        MeasureAngle = r#"<path d="M3 3 L3 13 L13 13"/><path d="M3 9 A6 6 0 0 0 9 13"/>"#,
        MeasureArea = r#"<polygon points="3,6 8,3 13,7 11,13 5,12"/>"#,
        MeasureSlope = r#"<path d="M3 13 L3 3"/><path d="M3 13 L13 13"/><line x1="4" y1="12" x2="12" y2="4"/>"#,
        SetScale = r#"<line x1="2" y1="8" x2="14" y2="8"/><line x1="2" y1="5" x2="2" y2="11"/><line x1="14" y1="5" x2="14" y2="11"/><line x1="6" y1="6.5" x2="6" y2="9.5"/><line x1="10" y1="6.5" x2="10" y2="9.5"/>"#,
        Cross = r#"<path d="M4 4 L12 12 M12 4 L4 12"/>"#,
        Copy = r#"<rect x="5" y="5" width="8" height="8" rx="1.5"/><path d="M3 11 V3.5 A1.5 1.5 0 0 1 4.5 2 H11"/>"#,
        RotateCcw = r#"<path d="M3 8a5 5 0 1 1 1.5 3.6"/><path d="M3 5v3h3"/>"#,
        RotateCw = r#"<path d="M13 8a5 5 0 1 0-1.5 3.6"/><path d="M13 5v3h-3"/>"#,
        FlipH = r#"<path d="M8 2v12"/><path d="M6 5 3 8l3 3"/><path d="M10 5l3 3-3 3"/>"#,
        // the light bulb before a tip, in the colors of the one the web app prints
        Bulb = r##"<path d="M8 1.2a4.6 4.6 0 0 0-2.7 8.3c.5.4.7.9.7 1.4v.3h4v-.3c0-.5.2-1 .7-1.4A4.6 4.6 0 0 0 8 1.2z" fill="#fcc21b" stroke="#e0a10a" stroke-width="0.8"/><path d="M6.3 12.8h3.4M6.8 14.6h2.4" stroke="#82888d"/>"##,
        Target = r##"<circle cx="8" cy="8" r="7" fill="#dd2e44" stroke="none"/><circle cx="8" cy="8" r="4.8" fill="#ffffff" stroke="none"/><circle cx="8" cy="8" r="2.6" fill="#dd2e44" stroke="none"/>"##,
        FlipV = r#"<path d="M2 8h12"/><path d="M5 6 8 3l3 3"/><path d="M5 10l3 3 3-3"/>"#,
    }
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
    // an icon drawn without currentColor is black: only its coverage is kept, so every icon takes the tint. The two that
    // stand for a colored sign keep their own
    let own_colors = matches!(icon, Icon::Bulb | Icon::Target);
    let pixel = |p: &resvg::tiny_skia::PremultipliedColorU8| if own_colors { egui::Color32::from_rgba_premultiplied(p.red(), p.green(), p.blue(), p.alpha()) } else { egui::Color32::from_white_alpha(p.alpha()) };
    let pixels = pixmap.pixels().iter().map(pixel).collect();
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
        "mosaic" => Icon::GraphMosaic,
        "bubble" => Icon::GraphBubble,
        "heatmap" => Icon::GraphHeatmap,
        "contour" => Icon::GraphContour,
        "bar" => Icon::GraphBar,
        "categorical" => Icon::GraphLine,
        "forest" => Icon::GraphForest,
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
