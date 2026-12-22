mod common;
use common::*;
use plottracer_engine::drawing_placement::{page_to_image, Placement};
use plottracer_engine::image_edit::{CropRect, ImageEdit, ImageEditOp};
use plottracer_engine::pdf_drawing::*;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;

fn b4(b: &Box4) -> Value {
    json!([enc(b[0]), enc(b[1]), enc(b[2]), enc(b[3])])
}
fn drawing_json(d: &PageDrawing) -> Value {
    json!({
        "shapes": d.shapes.iter().map(|s| json!({
            "subs": s.subs.iter().map(|sp| sp.iter().map(|p| json!([enc(p[0]), enc(p[1])])).collect::<Vec<_>>()).collect::<Vec<_>>(),
            "stroked": s.stroked,
            "filled": s.filled,
            "stroke": s.stroke.map(enc),
            "fill": s.fill.map(enc),
            "lineWidth": enc(s.line_width),
            "dash": s.dash.as_ref().map_or(Value::Null, |d| Value::Array(d.iter().map(|&x| enc(x)).collect())),
            "clip": s.clip.as_ref().map_or(Value::Null, b4),
        })).collect::<Vec<_>>(),
        "pictures": d.pictures.iter().map(|p| json!({ "box": b4(&p.r#box) })).collect::<Vec<_>>(),
    })
}
pub fn edit(v: &Value) -> ImageEdit {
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
fn kind_json(k: &FigureKind) -> Value {
    json!({ "kind": k.kind.as_str(), "shapes": k.shapes, "pictureCover": enc(k.picture_cover) })
}
fn kind_name(s: &str) -> FigureKindName {
    match s {
        "drawn" => FigureKindName::Drawn,
        "picture" => FigureKindName::Picture,
        "partly" => FigureKindName::Partly,
        _ => FigureKindName::None,
    }
}

#[test]
fn matches_the_typescript() {
    let drawings: RefCell<HashMap<u64, PageDrawing>> = RefCell::new(HashMap::new());
    replay("engine_pdf_drawing", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "readDrawing" => {
                let ops = PdfOperatorList {
                    fn_array: i[1]["fnArray"].as_array().unwrap().iter().map(num).collect(),
                    args_array: i[1]["argsArray"].as_array().unwrap().clone(),
                };
                let table: PdfOps = i[2].as_object().unwrap().iter().map(|(k, v)| (k.clone(), num(v))).collect();
                let d = read_drawing(&ops, &table);
                let out = drawing_json(&d);
                drawings.borrow_mut().insert(i[0].as_u64().unwrap(), d);
                out
            }
            "figureKind" => {
                let ds = drawings.borrow();
                let d = &ds[&i[0].as_u64().unwrap()];
                let m: Vec<f64> = i[1].as_array().unwrap().iter().map(num).collect();
                let prov = Placement {
                    page_transform: Some([m[0], m[1], m[2], m[3], m[4], m[5]]),
                    edits: i[2].as_array().unwrap().iter().map(edit).collect(),
                };
                let k = figure_kind(d, |q| page_to_image(&prov, q), num(&i[3]), num(&i[4]), num(&i[5]));
                json!({ "kind": kind_json(&k), "line": figure_kind_line(Some(&k)) })
            }
            "figureKindLine" => {
                if i[0].is_null() {
                    json!(figure_kind_line(None))
                } else {
                    let k = FigureKind { kind: kind_name(i[0]["kind"].as_str().unwrap()), shapes: i[0]["shapes"].as_u64().unwrap() as usize, picture_cover: num(&i[0]["pictureCover"]) };
                    json!(figure_kind_line(Some(&k)))
                }
            }
            "readTextItems" => {
                let items: Vec<PdfTextItem> = i[0]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|t| {
                        let m: Vec<f64> = t["transform"].as_array().unwrap().iter().map(num).collect();
                        PdfTextItem { str: t["str"].as_str().unwrap().to_string(), transform: [m[0], m[1], m[2], m[3], m[4], m[5]], width: num(&t["width"]) }
                    })
                    .collect();
                Value::Array(read_text_items(&items).iter().map(|t| json!({ "str": t.str, "box": b4(&t.r#box), "size": enc(t.size) })).collect())
            }
            _ => return None,
        })
    });
}
