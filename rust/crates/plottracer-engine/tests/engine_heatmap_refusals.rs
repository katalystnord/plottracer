mod common;
use common::*;
use plottracer_core::algorithms::color_bar::ColorBarRefusal;
use plottracer_engine::heatmap_refusals::*;
use serde_json::json;

#[test]
fn matches_the_typescript() {
    replay("engine_heatmap_refusals", 0.0, |c| {
        Some(match c.fn_name.as_str() {
            "stripRefusalSentence" => {
                let r = [ColorBarRefusal::NotALine, ColorBarRefusal::OffImage, ColorBarRefusal::NoPixels, ColorBarRefusal::NoRamp, ColorBarRefusal::Discrete]
                    .into_iter()
                    .find(|r| r.code() == c.input[0])
                    .unwrap();
                json!(strip_refusal_sentence(r))
            }
            "constants" => json!({
                "DISCRETE_KEY_REFUSAL": DISCRETE_KEY_REFUSAL,
                "DECLARED_CATEGORY_KEY_REFUSAL": DECLARED_CATEGORY_KEY_REFUSAL,
                "STRIP_NOT_A_LINE_REFUSAL": STRIP_NOT_A_LINE_REFUSAL,
            }),
            _ => return None,
        })
    });
}
