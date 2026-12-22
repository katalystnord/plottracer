mod common;
use common::*;
use plottracer_core::algorithms::line_style::LineStyle;
use plottracer_engine::style_series::*;
use serde_json::{json, Value};

fn style(v: &Value) -> Option<LineStyle> {
    if v.is_null() {
        return None;
    }
    Some(LineStyle {
        solid: v["solid"].as_bool().unwrap(),
        two_kinds: v["twoKinds"].as_bool(),
        period: if v["period"].is_null() { None } else { Some(num(&v["period"])) },
        duty: if v["duty"].is_null() { None } else { Some(num(&v["duty"])) },
        marks: v["marks"].as_u64().unwrap() as usize,
    })
}

#[test]
fn matches_the_typescript() {
    replay("engine_style_series", 0.0, |c| match c.fn_name.as_str() {
        "planStyleSeries" => {
            let lines: Vec<StyledLine> = c.input[0]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| StyledLine { style: style(&l["style"]).unwrap(), x_min: num(&l["xMin"]), x_max: num(&l["xMax"]) })
                .collect();
            let entries: Vec<Option<LineStyle>> = c.input[1].as_array().unwrap().iter().map(style).collect();
            Some(match plan_style_series(&lines, &entries) {
                None => Value::Null,
                Some(p) => json!({
                    "perEntry": p.per_entry,
                    "left": p.left.iter().map(|l| match *l {
                        LeftLine::Unmatched { line } => json!({ "line": line, "why": "unmatched" }),
                        LeftLine::Overlaps { line, entry } => json!({ "line": line, "why": "overlaps", "entry": entry }),
                    }).collect::<Vec<_>>(),
                    "empty": p.empty,
                    "sameStyleAs": p.same_style_as.iter().map(|&(entry, a)| json!({ "entry": entry, "as": a })).collect::<Vec<_>>(),
                }),
            })
        }
        _ => None,
    });
}
