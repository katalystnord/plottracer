//! Replays golden/data/engine_guidance_tip.json: the tips bar and the empty table's hint for seeded states on
//! every graph type and tool, every sentence character for character; and the plain config record built from each
//! real `AxesTypeConfig`.

mod common;

use common::{replay, Case};
use plottracer_core::algorithms::error_bar::ErrorRole;
use plottracer_engine::axes_type_configs::all_axes_type_configs;
use plottracer_engine::canvas_overlays::CapHandle;
use plottracer_engine::guidance_tip::*;
use plottracer_engine::tool_mode::ToolMode;
use serde_json::{json, Value};

fn config(v: &Value) -> GuidanceConfig<'_> {
    GuidanceConfig {
        id: v["id"].as_str().unwrap(),
        axes_kind: v["axesKind"].as_str().unwrap(),
        auto_extract_kind: v["autoExtractKind"].as_str(),
        has_capture_labels: v["hasCaptureLabels"].as_bool().unwrap(),
    }
}

fn flag(v: &Value) -> bool {
    v.as_bool() == Some(true)
}

fn count(v: &Value) -> usize {
    v.as_u64().unwrap() as usize
}

fn run(c: &Case) -> Option<Value> {
    let i = &c.input;
    Some(match c.fn_name.as_str() {
        "configOf" => {
            let all = all_axes_type_configs();
            let cfg = all.iter().find(|x| x.id == i["id"].as_str().unwrap())?;
            let g = GuidanceConfig::from_config(cfg);
            // boxes and candles are read from the picture since 3.5
            let kind = g.auto_extract_kind.map(|k| if k == "boxes" { "none" } else { k });
            json!({"id": g.id, "axesKind": g.axes_kind, "autoExtractKind": kind, "hasCaptureLabels": g.has_capture_labels})
        }
        "guidanceTip" => {
            let caps: Option<Vec<Option<CapHandle>>> =
                i["capRoles"].as_array().map(|a| a.iter().map(|x| if x.is_null() { None } else { Some(CapHandle { role: ErrorRole::Upper, line: None }) }).collect());
            let step = if i["currentStep"].is_null() {
                None
            } else {
                let s = &i["currentStep"];
                Some(GuidanceStep { label: s["label"].as_str().unwrap(), prompt: s["prompt"].as_str().unwrap(), reused_prompt: s["reusedPrompt"].as_str() })
            };
            let input = GuidanceTipInput {
                canvas_has_image: flag(&i["canvasHasImage"]),
                marks_hidden: flag(&i["marksHidden"]),
                category_axis_unplaced: flag(&i["categoryAxisUnplaced"]),
                heatmap_has_grid: flag(&i["heatmapHasGrid"]),
                heatmap_has_cells: flag(&i["heatmapHasCells"]),
                heatmap_cell_picked: flag(&i["heatmapCellPicked"]),
                mode: ToolMode::parse(i["mode"].as_str().unwrap()).unwrap(),
                figure_captured: flag(&i["figureCaptured"]),
                eyedropper: i["eyedropper"].as_str().map(|s| Eyedropper::parse(s).unwrap()),
                crop_mode: flag(&i["cropMode"]),
                has_crop_rect: flag(&i["hasCropRect"]),
                has_active_measure: flag(&i["hasActiveMeasure"]),
                setting_scale: flag(&i["settingScale"]),
                pending_measure_count: count(&i["pendingMeasureCount"]),
                has_scale_draft: flag(&i["hasScaleDraft"]),
                measure_error: i["measureError"].as_str(),
                measure_tool: i["measureTool"].as_str().map(|s| GuidanceMeasureTool::parse(s).unwrap()),
                has_colour_key: flag(&i["hasColourKey"]),
                measure_scale_unit: i["measureScaleUnit"].as_str(),
                is_calibrated: flag(&i["isCalibrated"]),
                config: config(&i["config"]),
                is_calibrating: flag(&i["isCalibrating"]),
                has_pending_pixel: flag(&i["hasPendingPixel"]),
                current_step: step,
                pixel_reused_from: i["pixelReusedFrom"].as_str().filter(|s| *s != "__undefined__"),
                pending_value_field_count: count(&i["pendingValueFieldCount"]),
                step_index: count(&i["stepIndex"]),
                step_count: count(&i["stepCount"]),
                selected_point_count: count(&i["selectedPointCount"]),
                data_point_count: count(&i["dataPointCount"]),
                active_point_index: i["activePointIndex"].as_u64().map(|n| n as usize),
                cap_roles: caps.as_deref(),
                active_point_is_anchor: flag(&i["activePointIsAnchor"]),
                has_active_handle: flag(&i["hasActiveHandle"]),
                has_slots: flag(&i["hasSlots"]),
                current_group_label: i["currentGroupLabel"].as_str().unwrap(),
                current_tuple_index: i["currentTupleIndex"].as_u64().map(|n| n as usize),
                tuple_noun: i["tupleNoun"].as_str().unwrap(),
                capture_progress_text: i["captureProgressText"].as_str(),
            };
            json!({"tip": guidance_tip(&input), "base": guidance_tip_base(&input)})
        }
        "noPointsHint" => json!(no_points_hint(ToolMode::parse(i["mode"].as_str().unwrap()).unwrap(), &config(&i["config"]), flag(&i["heatmapHasGrid"]))),
        _ => return None,
    })
}

#[test]
fn guidance_tip_matches_the_typescript() {
    replay("engine_guidance_tip", 0.0, run);
}
