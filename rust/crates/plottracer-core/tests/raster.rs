mod common;
use common::*;
use plottracer_core::algorithms::find_lines::raster::*;
use serde_json::{json, Value};

fn fnv_ints(v: impl IntoIterator<Item = i64>) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for x in v {
        let x = x as i32 as u32;
        for k in 0..4 {
            h = (h ^ ((x >> (8 * k)) & 255)).wrapping_mul(0x01000193);
        }
    }
    h
}
fn plane_out(v: &[f64]) -> Value {
    if v.len() <= 600 {
        return Value::Array(v.iter().map(|&x| enc(x)).collect());
    }
    let s = v.iter().fold(0.0, |s, x| s + x);
    json!({ "n": v.len(), "sum": enc(s), "every": v.iter().step_by(97).map(|&x| enc(x)).collect::<Vec<_>>() })
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(num).collect()
}
fn bytes(v: &Value) -> Vec<u8> {
    v.as_array().unwrap().iter().map(|x| num(x) as u8).collect()
}
fn crop(c: &Value) -> (Vec<f64>, Vec<u8>, usize, usize) {
    let img = read_png(c[0].as_str().unwrap());
    let (x0, y0, w, h) = (num(&c[1]) as usize, num(&c[2]) as usize, num(&c[3]) as usize, num(&c[4]) as usize);
    let mut lum = vec![0.0; w * h];
    let mut dark = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let o = ((y0 + y) * img.width + x0 + x) * 4;
            let l = (img.data[o] as f64 + img.data[o + 1] as f64 + img.data[o + 2] as f64) / 3.0;
            lum[y * w + x] = l;
            dark[y * w + x] = u8::from(l < 160.0);
        }
    }
    (lum, dark, w, h)
}

/// Bit for bit (tolerance 0): the same arithmetic in the same order, and `exp` is V8's.
#[test]
fn matches_the_typescript() {
    replay("raster", 0.0, |c| {
        let i = &c.input;
        let u = |k: usize| num(&i[k]) as usize;
        Some(match c.fn_name.as_str() {
            "gaussianKernel" => Value::Array(gaussian_kernel(num(&i[0]), u(1) as u8).into_iter().map(enc).collect()),
            "gaussian" => plane_out(&gaussian(&Plane { data: nums(&i[0]), width: u(1), height: u(2) }, num(&i[3]), u(4) as u8, u(5) as u8)),
            "greyFilter" => plane_out(&grey_filter(&Plane { data: nums(&i[0]), width: u(1), height: u(2) }, u(3), i[4].as_bool().unwrap())),
            "greyClosing" => plane_out(&grey_closing(&Plane { data: nums(&i[0]), width: u(1), height: u(2) }, u(3))),
            "greyOpening" => plane_out(&grey_opening(&Plane { data: nums(&i[0]), width: u(1), height: u(2) }, u(3))),
            "distanceTransform" => plane_out(&distance_transform(&bytes(&i[0]), u(1), u(2))),
            "dilateCross" => json!(dilate_cross(&bytes(&i[0]), u(1), u(2), u(3))),
            "label" => {
                let (l, n) = label(&bytes(&i[0]), u(1), u(2), i[3].as_bool().unwrap());
                json!({ "labels": l, "count": n })
            }
            "skeletonize" => json!(skeletonize(&bytes(&i[0]), u(1), u(2))),
            f if f.starts_with("crop.") => {
                let (lum, dark, w, h) = crop(&i[0]);
                let p = Plane { data: lum, width: w, height: h };
                match f {
                    "crop.gaussian" => plane_out(&gaussian(&p, num(&i[1]), u(2) as u8, u(3) as u8)),
                    "crop.greyClosing" => plane_out(&grey_closing(&p, u(1))),
                    "crop.greyOpening" => plane_out(&grey_opening(&p, u(1))),
                    "crop.distanceTransform" => plane_out(&distance_transform(&dark, w, h)),
                    "crop.dilateCross" => json!(fnv_ints(dilate_cross(&dark, w, h, u(1)).into_iter().map(i64::from))),
                    "crop.label" => {
                        let (l, n) = label(&dark, w, h, i[1].as_bool().unwrap());
                        json!({ "fnv": fnv_ints(l.into_iter().map(i64::from)), "count": n })
                    }
                    "crop.skeletonize" => json!(fnv_ints(skeletonize(&dark, w, h).into_iter().map(i64::from))),
                    _ => return None,
                }
            }
            _ => return None,
        })
    });
}
