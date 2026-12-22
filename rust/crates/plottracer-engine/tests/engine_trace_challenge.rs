mod common;
use common::*;
use plottracer_core::algorithms::challenge_score::{AxisRanges, Pt, RoundScore};
use plottracer_engine::trace_challenge::*;
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

fn opt_num(v: &Value) -> Option<f64> {
    if v.is_null() || v.as_str() == Some("__undefined__") { None } else { Some(num(v)) }
}
fn anchor(v: &Value) -> ChallengeAnchor {
    ChallengeAnchor { px: num(&v["px"]), py: num(&v["py"]), value: opt_num(&v["value"]), name: v["name"].as_str().map(str::to_string) }
}
fn anchor_j(a: &ChallengeAnchor) -> Value {
    let mut m = Map::new();
    m.insert("px".into(), enc(a.px));
    m.insert("py".into(), enc(a.py));
    if let Some(v) = a.value {
        m.insert("value".into(), enc(v));
    }
    if let Some(n) = &a.name {
        m.insert("name".into(), json!(n));
    }
    Value::Object(m)
}
fn pxy(v: &Value) -> (f64, f64) {
    (num(&v["px"]), num(&v["py"]))
}
fn axis(v: &Value) -> ChallengeTruthAxis {
    ChallengeTruthAxis { label: v["label"].as_str().unwrap_or("").to_string(), min: num(&v["min"]), max: num(&v["max"]) }
}
/// A ChallengeTruth as the TypeScript writes it.
fn truth_of(v: &Value) -> ChallengeTruth {
    let c = &v["calibration"];
    ChallengeTruth {
        graph_type: v["graphType"].as_str().unwrap_or("").to_string(),
        axes: v["axes"].as_object().map(|a| (a.get("x").filter(|x| x.is_object()).map(axis), axis(&a["y"]))),
        spokes: v["spokes"].as_array().map(|s| s.iter().map(|k| (num(&k["centre"]), num(&k["max"]))).collect()),
        total: opt_num(&v["total"]),
        calibration: ChallengeCalibration {
            image_width: num(&c["imageWidth"]),
            image_height: num(&c["imageHeight"]),
            anchors: c["anchors"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, a)| (k.clone(), if let Some(list) = a.as_array() { AnchorEntry::Many(list.iter().map(anchor).collect()) } else { AnchorEntry::One(anchor(a)) }))
                .collect(),
            slices: c["slices"].as_array().map(|s| {
                s.iter().map(|sl| ChallengePieSlice { apex: pxy(&sl["apex"]), start_edge: pxy(&sl["startEdge"]), end_edge: pxy(&sl["endEdge"]) }).collect()
            }),
        },
        series: v["series"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| ChallengeTruthSeries {
                name: s["name"].as_str().unwrap_or("").to_string(),
                points: s["points"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| {
                        p.as_object()
                            .unwrap()
                            .iter()
                            .map(|(k, f)| (k.clone(), if let Some(s) = f.as_str() { TruthField::Str(s.to_string()) } else { TruthField::Num(num(f)) }))
                            .collect()
                    })
                    .collect(),
            })
            .collect(),
    }
}
fn pts_j(ps: &[Pt]) -> Value {
    Value::Array(ps.iter().map(|p| json!({ "x": enc(p.x), "y": enc(p.y) })).collect())
}
fn xy_j(p: (f64, f64)) -> Value {
    json!({ "x": enc(p.0), "y": enc(p.1) })
}
fn vv_j(v: &[Vec<f64>]) -> Value {
    Value::Array(v.iter().map(|r| Value::Array(r.iter().map(|x| enc(*x)).collect())).collect())
}
fn ranges_j(r: &AxisRanges) -> Value {
    json!({ "xRange": enc(r.x_range), "yRange": enc(r.y_range) })
}
fn score_j(s: &RoundScore) -> Value {
    let b = &s.breakdown;
    json!({
        "rawSeconds": enc(s.raw_seconds), "penaltySeconds": enc(s.penalty_seconds), "adjustedSeconds": enc(s.adjusted_seconds),
        "breakdown": {
            "matchedCount": b.matched_count, "misses": b.misses, "extras": b.extras, "meanErrorFrac": enc(b.mean_error_frac),
            "errorSeconds": enc(b.error_seconds), "coverageSeconds": enc(b.coverage_seconds), "missSeconds": enc(b.miss_seconds), "extraSeconds": enc(b.extra_seconds),
        },
    })
}
fn rows_of(v: &Value) -> Vec<ChallengeTupleRow> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|r| ChallengeTupleRow {
            points: r["points"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| if p.is_null() { None } else { Some((num(&p["px"]), p["data"].as_array().map(|d| d.iter().map(num).collect()))) })
                .collect(),
            derived: opt_num(&r["derived"]),
        })
        .collect()
}
fn reads_of(v: &Value) -> RoundReads {
    RoundReads {
        datasets: v["datasets"].as_array().unwrap().iter().map(|ds| ds.as_array().unwrap().iter().map(|d| d.as_array().map(|d| d.iter().map(num).collect())).collect()).collect(),
        histogram_bins: v["bins"].as_array().unwrap().iter().map(|b| b.as_array().map(|b| (num(&b[0]), num(&b[1]), num(&b[2])))).collect(),
        spider_values: v["spider"].as_array().map(|s| s.iter().map(opt_num).collect()),
        tuple_rows: rows_of(&v["rows"]),
    }
}
fn plan_of(v: &Value) -> GradePlan {
    GradePlan { easy: num(&v["easy"]), medium: num(&v["medium"]), hard: num(&v["hard"]) }
}
fn grades(v: &Value) -> Vec<ChallengeGrade> {
    v.as_array().unwrap().iter().map(|g| ChallengeGrade::parse(g.as_str().unwrap()).unwrap()).collect()
}

#[test]
fn matches_the_typescript() {
    let truths: RefCell<HashMap<u64, Rc<ChallengeTruth>>> = RefCell::new(HashMap::new());
    let truth = |v: &Value| truths.borrow()[&v["truthRef"].as_u64().unwrap()].clone();
    replay("engine_trace_challenge", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "truth" => {
                let t = truth_of(&i[1]);
                let n = t.series.len();
                truths.borrow_mut().insert(i[0].as_u64().unwrap(), Rc::new(t));
                json!(n)
            }
            "truthValueRange" => enc(truth_value_range(&truth(&i[0]))),
            "truthAxisRanges" => ranges_j(&truth_axis_ranges(&truth(&i[0]))),
            "truthSeriesPoints" => Value::Array(truth_series_points(&truth(&i[0])).iter().map(|s| pts_j(s)).collect()),
            "truthHistogramPoints" => pts_j(&truth_histogram_points(&truth(&i[0]))),
            "truthBarValues" => vv_j(&truth_bar_values(&truth(&i[0]))),
            "truthBoxValues" => vv_j(&truth_box_values(&truth(&i[0]))),
            "truthSpiderPoints" => pts_j(&truth_spider_points(&truth(&i[0]))),
            "spiderAxisRanges" => ranges_j(&spider_axis_ranges(&truth(&i[0]))),
            "truthPieValues" => vv_j(&truth_pie_values(&truth(&i[0]))),
            "calibrationInputsFromAnchors" => {
                let a = calibration_inputs_from_anchors(&truth(&i[0]).calibration);
                let placed: Map<String, Value> = a.placed.iter().map(|(k, p)| (k.clone(), json!({ "px": enc(p.px), "py": enc(p.py), "values": p.values }))).collect();
                json!({ "placed": placed, "optionValues": {}, "globalValues": {}, "repeatCount": a.repeat_count })
            }
            "pieRevealRays" => {
                let t = truth(&i[0]);
                Value::Array(pie_reveal_rays(t.calibration.slices.as_deref().unwrap_or(&[])).iter().map(|r| json!([xy_j(r[0]), xy_j(r[1])])).collect())
            }
            "singleAnchor" => single_anchor(&truth(&i[0]).calibration, i[1].as_str().unwrap()).map_or(Value::Null, anchor_j),
            "anchorList" => Value::Array(anchor_list(&truth(&i[0]).calibration, i[1].as_str().unwrap()).iter().map(anchor_j).collect()),
            "valueToPy" => enc(value_to_py(&truth(&i[0]).calibration, num(&i[1]))),
            "spiderPointAt" => {
                let t = truth(&i[0]);
                spider_point_at(&t.calibration, &t, i[1].as_u64().unwrap() as usize, num(&i[2])).map_or(Value::Null, xy_j)
            }
            "challengeRevealFor" => {
                let t = truth(&i[0]);
                let f = ChallengeFamily::parse(i[1].as_str().unwrap()).unwrap();
                let m: Vec<f64> = i[2].as_array().map(|a| a.iter().map(num).collect()).unwrap_or_default();
                let map = |x: f64, y: f64| (m[0] * x + m[1] * y + m[4], m[2] * x + m[3] * y + m[5]);
                let xy: Option<&dyn Fn(f64, f64) -> (f64, f64)> = if m.is_empty() { None } else { Some(&map) };
                challenge_reveal_for(f, &t, xy).map_or(Value::Null, |r| {
                    json!({
                        "curves": r.curves.iter().map(|c| c.iter().map(|p| xy_j(*p)).collect::<Vec<_>>()).collect::<Vec<_>>(),
                        "markers": r.markers.iter().map(|p| xy_j(*p)).collect::<Vec<_>>(),
                    })
                })
            }
            "scoreCompletedRound" => {
                let t = truth(&i[2]);
                score_j(&score_completed_round(&reads_of(&i[0]), ChallengeFamily::parse(i[1].as_str().unwrap()).unwrap(), &t, num(&i[3])))
            }
            "spiderUserPoints" => {
                let values: Vec<Option<f64>> = i[0].as_array().unwrap().iter().map(opt_num).collect();
                pts_j(&spider_user_points(&values, &truth(&i[1])))
            }
            "derivedTupleItems" => {
                let order = if i[1].as_str() == Some("capture") { TupleOrder::Capture } else { TupleOrder::LeftToRight };
                vv_j(&derived_tuple_items(&rows_of(&i[0]), order))
            }
            "seededRng" => {
                let mut s = seeded_rng(num(&i[0]));
                Value::Array((0..i[1].as_u64().unwrap()).map(|_| enc(s())).collect())
            }
            "drawGradedRounds" => {
                let gs = grades(&i[0]);
                json!(draw_graded_rounds(gs.len(), |k| gs[k], &plan_of(&i[1]), &mut seeded_rng(num(&i[2]))))
            }
            "drawRounds" => json!(draw_rounds(i[0].as_u64().unwrap() as usize, num(&i[1]), &mut seeded_rng(num(&i[2])))),
            "roundsPerGame" => enc(rounds_per_game(&plan_of(&i[0]))),
            _ => return None,
        })
    });
}
