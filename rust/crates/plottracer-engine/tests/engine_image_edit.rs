mod common;
use common::*;
use plottracer_engine::image_edit::*;
use serde_json::{json, Value};

fn fnv(values: &[u8]) -> u32 {
    let mut h: u32 = 2166136261;
    for &v in values {
        h ^= v as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}
fn hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}
fn to_hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}
fn pix(d: &[u8]) -> Value {
    if d.len() <= 4096 { json!({ "hex": to_hex(d) }) } else { json!({ "hash": fnv(d), "len": d.len() }) }
}
/// An image argument: `{w, h, hex}` or `{file}`.
fn image(v: &Value) -> (Vec<u8>, usize, usize) {
    if let Some(f) = v["file"].as_str() {
        let im = read_png(f);
        (im.data, im.width, im.height)
    } else {
        (hex(v["hex"].as_str().unwrap()), v["w"].as_u64().unwrap() as usize, v["h"].as_u64().unwrap() as usize)
    }
}
fn rect(v: &Value) -> CropRect {
    CropRect { x: num(&v["x"]), y: num(&v["y"]), width: num(&v["width"]), height: num(&v["height"]) }
}
fn rect_json(c: &CropRect) -> Value {
    json!({ "x": enc(c.x), "y": enc(c.y), "width": enc(c.width), "height": enc(c.height) })
}
fn pt(p: (f64, f64)) -> Value {
    json!({ "x": enc(p.0), "y": enc(p.1) })
}
const PROBES: [(f64, f64); 5] = [(0.0, 0.0), (0.5, 0.5), (3.25, 1.75), (-2.0, 7.0), (10.5, 4.0)];
fn summary(r: Option<ImageEditResult>) -> Value {
    match r {
        None => Value::Null,
        Some(r) => json!({
            "width": r.width, "height": r.height, "data": pix(&r.data),
            "map": PROBES.iter().map(|&(x, y)| pt(r.map_point(x, y))).collect::<Vec<_>>(),
        }),
    }
}
fn edit(v: &Value) -> ImageEdit {
    let (w, h) = (num(&v["fromWidth"]), num(&v["fromHeight"]));
    match v["kind"].as_str().unwrap() {
        "crop" => ImageEdit::Crop { from_width: w, from_height: h, rect: rect(&v["rect"]) },
        "rotate" => ImageEdit::Rotate { deg: num(&v["deg"]), from_width: w, from_height: h },
        k => ImageEdit::Op { op: ImageEditOp::parse(k).unwrap(), from_width: w, from_height: h },
    }
}

#[test]
fn matches_the_typescript() {
    replay("engine_image_edit", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "pngChecksum" => {
                let im = read_png(i[0].as_str().unwrap());
                json!({ "width": im.width, "height": im.height, "hash": fnv(&im.data) })
            }
            "clampCropRect" => match clamp_crop_rect(&rect(&i[0]), num(&i[1]), num(&i[2])) {
                None => Value::Null,
                Some(c) => rect_json(&c),
            },
            "applyImageEditOp" => {
                let (d, w, h) = image(&i[1]);
                summary(Some(apply_image_edit_op(ImageEditOp::parse(i[0].as_str().unwrap()).unwrap(), &d, w, h)))
            }
            "cropImage" => {
                let (d, w, h) = image(&i[0]);
                summary(crop_image(&d, w, h, &rect(&i[1])))
            }
            "rotateImageByAngle" => {
                let (d, w, h) = image(&i[0]);
                summary(Some(rotate_image_by_angle(&d, w, h, num(&i[1]))))
            }
            "paperColourAround" => {
                let (d, w, h) = image(&i[0]);
                let ring = if i[2].is_string() { 3 } else { i[2].as_u64().unwrap() as usize };
                json!(paper_colour_around(&d, w, h, &rect(&i[1]), ring))
            }
            "maskRegion" => {
                let (d, w, h) = image(&i[0]);
                summary(mask_region(&d, w, h, &rect(&i[1])))
            }
            "withMasksBlanked" => {
                let (d, w, h) = image(&i[0]);
                let regions: Vec<CropRect> = i[1].as_array().unwrap().iter().map(rect).collect();
                pix(&with_masks_blanked(&d, w, h, &regions))
            }
            "rotatedSize" => {
                let (w, h) = rotated_size(num(&i[0]), num(&i[1]), num(&i[2]));
                json!({ "width": w, "height": h })
            }
            "editPointMap" => pt(edit_point_map(&edit(&i[0]), num(&i[1][0]), num(&i[1][1]))),
            "straightenAngleFromPoints" => enc(straighten_angle_from_points(
                (num(&i[0]["x"]), num(&i[0]["y"])),
                (num(&i[1]["x"]), num(&i[1]["y"])),
            )),
            _ => return None,
        })
    });
}
