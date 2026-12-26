mod common;
use common::*;
use plottracer_engine::canvas_view::*;
use serde_json::{json, Value};

fn view(v: &Value) -> ViewState {
    ViewState { scale: num(&v["scale"]), offset_x: num(&v["offsetX"]), offset_y: num(&v["offsetY"]) }
}
fn ev(v: ViewState) -> Value {
    json!({ "scale": enc(v.scale), "offsetX": enc(v.offset_x), "offsetY": enc(v.offset_y) })
}
fn lim(v: &Value) -> ViewLimits {
    ViewLimits { min_scale: num(&v["minScale"]), max_scale: num(&v["maxScale"]) }
}
fn xy((x, y): (f64, f64)) -> Value {
    json!({ "x": enc(x), "y": enc(y) })
}

#[test]
fn matches_the_typescript() {
    // exact: ln, exp and pow are V8's (find_lines::geom::js)
    replay("engine_canvas_view", 0.0, |c| {
        let i = &c.input;
        let n = |k: usize| num(&i[k]);
        Some(match c.fn_name.as_str() {
            "fitToContainer" => ev(fit_to_container(n(0), n(1), n(2), n(3))),
            "zoomByFactor" => ev(zoom_by_factor(view(&i[0]), n(1), n(2), n(3), lim(&i[4]))),
            "zoomAt" => ev(zoom_at(view(&i[0]), n(1), n(2), n(3), lim(&i[4]))),
            "scaleToSlider" => enc(scale_to_slider(n(0), lim(&i[1]))),
            "sliderToScale" => enc(slider_to_scale(n(0), lim(&i[1]))),
            "panBy" => ev(pan_by(view(&i[0]), n(1), n(2))),
            "screenToImage" => xy(screen_to_image(view(&i[0]), n(1), n(2))),
            "imageToScreen" => xy(image_to_screen(view(&i[0]), n(1), n(2))),
            "isClick" => json!(is_click(n(0), n(1), n(2), n(3), n(4))),
            _ => return None,
        })
    });
}
