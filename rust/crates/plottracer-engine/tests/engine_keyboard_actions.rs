//! Replays rust/golden/data/engine_keyboard_actions.json: the keydown ladder for seeded presses and states, with how
//! often each supplier was asked (they must be called only by the branch that needs them); the nudge step, the Q/W
//! walk, the digit chain. Exact: the only arithmetic is one division per nudge.

mod common;

use common::{enc, num, replay, Case};
use plottracer_engine::canvas_overlays::PointRole;
use plottracer_engine::keyboard_actions::*;
use plottracer_engine::tool_mode::ToolMode;
use serde_json::{json, Value};
use std::cell::Cell;

fn action_json(a: &KeyAction) -> Value {
    let mut o = json!({"type": a.type_name()});
    match a {
        KeyAction::NudgeHandle { handle_key, dx, dy } => {
            o["handleKey"] = json!(handle_key);
            o["dx"] = enc(*dx);
            o["dy"] = enc(*dy);
        }
        KeyAction::NudgeMeasure { dx, dy } | KeyAction::NudgeSelection { dx, dy } => {
            o["dx"] = enc(*dx);
            o["dy"] = enc(*dy);
        }
        KeyAction::NudgePoint { index, dx, dy } => {
            o["index"] = json!(index);
            o["dx"] = enc(*dx);
            o["dy"] = enc(*dy);
        }
        KeyAction::SelectPoint { index } => o["index"] = json!(index),
        KeyAction::SetMode { mode } => o["mode"] = json!(mode.as_str()),
        KeyAction::Click { selector } => o["selector"] = json!(selector),
        _ => {}
    }
    o
}

fn roles(v: &Value) -> Vec<Option<PointRole>> {
    v.as_array().unwrap().iter().map(|r| r.as_str().map(|s| PointRole::parse(s).unwrap())).collect()
}

fn b(v: &Value) -> bool {
    v.as_bool().unwrap()
}

fn run(c: &Case) -> Option<Value> {
    let i = &c.input;
    Some(match c.fn_name.as_str() {
        "resolveKeyDown" => {
            let e = &i["e"];
            let s = &i["s"];
            let press = KeyPress {
                key: e["key"].as_str().unwrap(),
                shift_key: b(&e["shiftKey"]),
                ctrl_key: b(&e["ctrlKey"]),
                meta_key: b(&e["metaKey"]),
                target_is_text_field: b(&e["targetIsTextField"]),
            };
            let role_list = roles(&s["roles"]);
            let any = b(&s["anyPoints"]);
            let (role_calls, point_calls) = (Cell::new(0), Cell::new(0));
            let roles_fn = || {
                role_calls.set(role_calls.get() + 1);
                role_list.clone()
            };
            let points_fn = || {
                point_calls.set(point_calls.get() + 1);
                any
            };
            let state = KeyboardState {
                mode: ToolMode::parse(s["mode"].as_str().unwrap()).unwrap(),
                measure_tool: s["measureTool"].as_str(),
                figure_captured: b(&s["figureCaptured"]),
                canvas_has_image: b(&s["canvasHasImage"]),
                marks_hidden: b(&s["marksHidden"]),
                is_calibrated: b(&s["isCalibrated"]),
                has_crop_rect: b(&s["hasCropRect"]),
                crop_mode: b(&s["cropMode"]),
                ctx_menu_open: b(&s["ctxMenuOpen"]),
                setting_scale: b(&s["settingScale"]),
                pending_measure_count: s["pendingMeasureCount"].as_u64().unwrap() as usize,
                selected_point_count: s["selectedPointCount"].as_u64().unwrap() as usize,
                active_point_index: s["activePointIndex"].as_u64().map(|n| n as usize),
                active_handle_key: s["activeHandleKey"].as_str(),
                has_active_measure: b(&s["hasActiveMeasure"]),
                canvas_scale: num(&s["canvasScale"]),
                data_point_roles: &roles_fn,
                has_any_points: &points_fn,
            };
            let r = resolve_key_down(&press, &state);
            let resolved = r.map_or(Value::Null, |r| {
                let pd = match r.prevent_default {
                    PreventDefault::Yes => json!(true),
                    PreventDefault::No => json!(false),
                    PreventDefault::IfPresent => json!("if-present"),
                };
                json!({"action": action_json(&r.action), "preventDefault": pd})
            });
            json!({"resolved": resolved, "calls": {"roles": role_calls.get(), "points": point_calls.get()}})
        }
        "nudgeDelta" => {
            let (dx, dy) = nudge_delta(i["key"].as_str().unwrap(), b(&i["shift"]), num(&i["scale"]));
            json!({"dx": enc(dx), "dy": enc(dy)})
        }
        "stepSelectablePoint" => {
            let dir = i["dir"].as_i64().unwrap() as i32;
            step_selectable_point(&roles(&i["roles"]), i["current"].as_u64().map(|n| n as usize), dir).map_or(Value::Null, |n| json!(n))
        }
        "resolveDigit" => {
            let s = &i["s"];
            let any = b(&s["anyPoints"]);
            let points_fn = move || any;
            let roles_fn = Vec::new;
            let state = KeyboardState {
                mode: ToolMode::Pan,
                measure_tool: None,
                figure_captured: b(&s["figureCaptured"]),
                canvas_has_image: b(&s["canvasHasImage"]),
                marks_hidden: false,
                is_calibrated: b(&s["isCalibrated"]),
                has_crop_rect: false,
                crop_mode: false,
                ctx_menu_open: false,
                setting_scale: false,
                pending_measure_count: 0,
                selected_point_count: 0,
                active_point_index: None,
                active_handle_key: None,
                has_active_measure: false,
                canvas_scale: 1.0,
                data_point_roles: &roles_fn,
                has_any_points: &points_fn,
            };
            resolve_digit(i["key"].as_str().unwrap(), &state).map_or(Value::Null, |a| action_json(&a))
        }
        "isNudgeRelease" => json!(is_nudge_release(i["key"].as_str().unwrap(), b(&i["pending"]))),
        _ => return None,
    })
}

#[test]
fn keyboard_actions_match_the_typescript() {
    replay("engine_keyboard_actions", 0.0, run);
}
