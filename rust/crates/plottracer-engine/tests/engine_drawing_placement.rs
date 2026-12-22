mod common;
use common::*;
use plottracer_core::algorithms::find_lines::from_drawing::PlacedDrawing;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::drawing_placement::*;
use plottracer_engine::image_edit::{CropRect, ImageEdit, ImageEditOp};
use plottracer_engine::pdf_drawing::{Box4, DrawnShape, PageDrawing, PageText};
use serde_json::{json, Value};

fn edit(v: &Value) -> ImageEdit {
    let (w, h) = (num(&v["fromWidth"]), num(&v["fromHeight"]));
    match v["kind"].as_str().unwrap() {
        "crop" => ImageEdit::Crop {
            from_width: w,
            from_height: h,
            rect: CropRect { x: num(&v["rect"]["x"]), y: num(&v["rect"]["y"]), width: num(&v["rect"]["width"]), height: num(&v["rect"]["height"]) },
        },
        "rotate" => ImageEdit::Rotate { deg: num(&v["deg"]), from_width: w, from_height: h },
        k => ImageEdit::Op { op: ImageEditOp::parse(k).unwrap(), from_width: w, from_height: h },
    }
}
fn arr<const N: usize>(v: &Value) -> [f64; N] {
    std::array::from_fn(|i| num(&v[i]))
}
fn placement(t: &Value, e: &Value) -> Placement {
    Placement { page_transform: if t.is_null() { None } else { Some(arr::<6>(t)) }, edits: e.as_array().unwrap().iter().map(edit).collect() }
}
fn xy(p: (f64, f64)) -> Value {
    json!({ "x": enc(p.0), "y": enc(p.1) })
}
fn ibox(b: &IBox) -> Value {
    json!({ "x0": enc(b.x0), "y0": enc(b.y0), "x1": enc(b.x1), "y1": enc(b.y1) })
}
fn page_drawing(v: &Value) -> PageDrawing {
    PageDrawing {
        shapes: v["shapes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| DrawnShape {
                subs: s["subs"].as_array().unwrap().iter().map(|sp| sp.as_array().unwrap().iter().map(arr::<2>).collect()).collect(),
                stroked: s["stroked"].as_bool().unwrap(),
                filled: s["filled"].as_bool().unwrap(),
                stroke: arr::<3>(&s["stroke"]),
                fill: arr::<3>(&s["fill"]),
                line_width: num(&s["lineWidth"]),
                dash: s["dash"].as_array().map(|d| d.iter().map(num).collect()),
                clip: if s["clip"].is_array() { Some(arr::<4>(&s["clip"])) } else { None },
            })
            .collect(),
        pictures: Vec::new(),
    }
}
fn placed_json(d: &PlacedDrawing) -> Value {
    json!({
        "shapes": d.shapes.iter().map(|s| json!({
            "subs": s.subs.iter().map(|sp| sp.iter().map(|p| json!([enc(p[0]), enc(p[1])])).collect::<Vec<_>>()).collect::<Vec<_>>(),
            "stroked": s.stroked,
            "filled": s.filled,
            "stroke": s.stroke.map(enc),
            "fill": s.fill.map(enc),
            "lineWidth": enc(s.line_width),
            "dash": s.dash.as_ref().map_or(Value::Null, |d| Value::Array(d.iter().map(|&x| enc(x)).collect())),
            "clip": s.clip.as_ref().map_or(Value::Null, ibox),
        })).collect::<Vec<_>>(),
        "text": d.text.iter().map(ibox).collect::<Vec<_>>(),
        "pxPerPt": enc(d.px_per_pt),
    })
}

#[test]
fn matches_the_typescript() {
    replay("engine_drawing_placement", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "pageToImage" => page_to_image(&placement(&i[0], &i[1]), arr::<2>(&i[2])).map_or(Value::Null, xy),
            "placeThroughEdits" => {
                let edits: Vec<ImageEdit> = i[0].as_array().unwrap().iter().map(edit).collect();
                xy(place_through_edits(&edits, (num(&i[1]["x"]), num(&i[1]["y"]))))
            }
            "placeDrawing" => {
                let text: Vec<Box4> = i[3].as_array().unwrap().iter().map(arr::<4>).collect();
                place_drawing(&placement(&i[0], &i[1]), &page_drawing(&i[2]), &text).as_ref().map_or(Value::Null, placed_json)
            }
            "placeTextItems" => {
                let items: Vec<PageText> = i[2]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|t| PageText { str: t["str"].as_str().unwrap().to_string(), r#box: arr::<4>(&t["box"]), size: num(&t["size"]) })
                    .collect();
                Value::Array(
                    place_text_items(&placement(&i[0], &i[1]), &items)
                        .iter()
                        .map(|t| json!({ "str": t.str, "box": ibox(&t.r#box), "size": enc(t.size) }))
                        .collect(),
                )
            }
            "sharpRenderTransform" => {
                let r = &i[3];
                sharp_render_transform(&placement(&i[0], &i[1]), arr::<6>(&i[2]), (num(&r["x"]), num(&r["y"]), num(&r["width"]), num(&r["height"])), num(&i[4]))
                    .map_or(Value::Null, |m| json!(m.map(enc)))
            }
            _ => return None,
        })
    });
}
