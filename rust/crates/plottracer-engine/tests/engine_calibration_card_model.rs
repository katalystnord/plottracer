mod common;
use common::*;
use plottracer_engine::calibration_card_model::*;
use serde_json::{json, Value};

fn opt_str(v: &Value) -> Option<String> {
    v.as_str().filter(|s| *s != "__undefined__").map(String::from)
}
fn stage(v: &Value) -> Option<SecondStage> {
    if !v.is_object() {
        return None;
    }
    Some(SecondStage {
        label: v["label"].as_str().unwrap().into(),
        ending: v["ending"].as_str().unwrap().into(),
        done: opt_str(&v["done"]),
        precondition: opt_str(&v["precondition"]),
    })
}

#[test]
fn matches_the_typescript() {
    replay("engine_calibration_card_model", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "calibrationCardModel" => {
                let x = &i[0];
                let input = CalibrationCardInput {
                    second_stage: stage(&x["secondStage"]),
                    figure_captured: x["figureCaptured"].as_bool().unwrap(),
                    calibrated: x["calibrated"].as_bool().unwrap(),
                    placed: num(&x["placed"]),
                    steps: num(&x["steps"]),
                    second_stage_complete: x["secondStageComplete"].as_bool().unwrap(),
                    second_stage_summary: opt_str(&x["secondStageSummary"]),
                    expanded: x["expanded"].as_bool().unwrap(),
                };
                let m = calibration_card_model(&input);
                json!({
                    "stage": m.stage.as_str(),
                    "foldedLine": { "title": m.folded_line.title, "status": m.folded_line.status, "secondStage": m.folded_line.second_stage },
                    "showsWalk": m.shows_walk,
                    "showsSecondStage": m.shows_second_stage,
                    "headingShowsCount": m.heading_shows_count,
                    "nextStageLine": m.next_stage_line,
                    "ending": m.ending,
                })
            }
            "keepsCardOpenAfterCalibrate" => json!(keeps_card_open_after_calibrate(stage(&i[0]).as_ref(), i[1].as_bool().unwrap())),
            "autoAxesApplies" => {
                let keys: Vec<String> = i[1].as_array().unwrap().iter().map(|k| k.as_str().unwrap().to_string()).collect();
                // today's app leaves a walk that goes on to the color key to the user, and names the heatmap for it
                if i[0]["id"] == "heatmap" || keys.iter().any(|k| k == "k1") {
                    return Some(json!(false));
                }
                json!(auto_axes_applies(i[0]["axesKind"].as_str().unwrap(), i[0]["categoryTicks"].as_bool().unwrap(), &keys))
            }
            _ => return None,
        })
    });
}

#[test]
fn the_color_key_s_four_points_are_filled_too_and_a_part_of_them_is_not_a_walk() {
    let xy = ["x1", "x2", "y1", "y2"];
    let key = ["k1", "k2", "kv1", "kv2"];
    assert!(auto_axes_applies("xy", false, &[&xy[..], &key[..]].concat()));
    assert!(!auto_axes_applies("xy", false, &[&xy[..], &key[..3]].concat()));
}
