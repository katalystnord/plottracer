mod common;
use common::*;
use plottracer_core::algorithms::challenge_score::*;
use serde_json::{json, Value};

fn pts(v: &Value) -> Vec<Pt> {
    v.as_array().unwrap().iter().map(|p| Pt { x: num(&p["x"]), y: num(&p["y"]) }).collect()
}
fn series(v: &Value) -> Vec<Vec<Pt>> {
    v.as_array().unwrap().iter().map(pts).collect()
}
fn items(v: &Value) -> Vec<Vec<f64>> {
    v.as_array().unwrap().iter().map(|a| a.as_array().unwrap().iter().map(num).collect()).collect()
}
fn score_json(s: &RoundScore) -> Value {
    let b = &s.breakdown;
    json!({
        "rawSeconds": enc(s.raw_seconds), "penaltySeconds": enc(s.penalty_seconds), "adjustedSeconds": enc(s.adjusted_seconds),
        "breakdown": { "matchedCount": b.matched_count, "misses": b.misses, "extras": b.extras,
            "meanErrorFrac": enc(b.mean_error_frac), "errorSeconds": enc(b.error_seconds),
            "coverageSeconds": enc(b.coverage_seconds), "missSeconds": enc(b.miss_seconds), "extraSeconds": enc(b.extra_seconds) },
    })
}

#[test]
fn matches_the_typescript() {
    replay("challenge_score", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "constants" => json!([
                ERROR_SECONDS_PER_UNIT, COVERAGE_PENALTY_S, MISS_POINT_S, EXTRA_POINT_S, MISS_SERIES_S, EXTRA_SERIES_S,
                SCATTER_MATCH_THRESHOLD
            ]),
            "interpY" => interp_y(&pts(&i[0]), num(&i[1])).map_or(Value::Null, enc),
            "scoreRound" => {
                let family = if i[0] == "scatter" { ScoreFamily::Scatter } else { ScoreFamily::Curve };
                let r = AxisRanges { x_range: num(&i[3]["xRange"]), y_range: num(&i[3]["yRange"]) };
                score_json(&score_round(family, &series(&i[1]), &series(&i[2]), &r, num(&i[4])))
            }
            "scoreOrderedRound" => score_json(&score_ordered_round(&items(&i[0]), &items(&i[1]), num(&i[2]), num(&i[3]))),
            _ => return None,
        })
    });
}
