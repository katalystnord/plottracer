mod common;
use common::*;
use plottracer_core::model::axes::bar::BarAxes;
use plottracer_core::model::axes::image::ImageAxes;
use plottracer_core::model::axes::xy::XYAxes;
use plottracer_core::model::calibration::Calibration;
use plottracer_core::model::date_conversion::EPOCH_UTC;
use plottracer_core::model::export_precision::*;
use serde_json::{json, Value};

fn calibration(points: &Value) -> Calibration {
    let mut cal = Calibration::new(Some(2));
    for p in points.as_array().unwrap() {
        cal.add_point(num(&p[0]), num(&p[1]), Some(p[2].as_str().unwrap().into()), Some(p[3].as_str().unwrap().into()), None);
    }
    cal
}

fn axes(desc: &Value) -> Box<dyn DataMappableAxes> {
    match desc["kind"].as_str().unwrap() {
        "xy" => {
            let mut a = XYAxes::new();
            a.calibrate(&calibration(&desc["points"]), desc["logX"].as_bool().unwrap(), desc["logY"].as_bool().unwrap(), false, &EPOCH_UTC);
            Box::new(a)
        }
        "bar" => {
            let mut a = BarAxes::new();
            a.calibrate(&calibration(&desc["points"]), desc["log"].as_bool().unwrap(), false);
            Box::new(a)
        }
        _ => Box::new(ImageAxes::new()),
    }
}

fn encs(xs: Vec<f64>) -> Value {
    Value::Array(xs.into_iter().map(enc).collect())
}

/// 1e-12 relative: resolutions pass through log10 and pow from the platform's libm. A rounding that lands on a
/// different decimal count would differ by far more than that.
#[test]
fn matches_the_typescript() {
    replay("export_precision", 1e-12, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "roundToResolution" => enc(round_to_resolution(num(&i[0]), num(&i[1]))),
            "axes" => {
                let a = axes(&i["axes"]);
                let a = a.as_ref();
                let pixels: Vec<(f64, f64)> = i["pixels"].as_array().unwrap().iter().map(|p| (num(&p[0]), num(&p[1]))).collect();
                let coords: Vec<Vec<f64>> =
                    i["coords"].as_array().unwrap().iter().map(|cs| cs.as_array().unwrap().iter().map(num).collect()).collect();
                let rounder = make_rounder(a, PrecisionMode::Auto);
                let full = make_rounder(a, PrecisionMode::Full);
                json!({
                    "half": pixels.iter().map(|&(x, y)| encs(half_pixel_resolution(a, x, y))).collect::<Vec<_>>(),
                    "atData": coords.iter().map(|cs| encs(resolution_at_data(a, cs))).collect::<Vec<_>>(),
                    "at": coords.iter().map(|cs| (0..2).map(|d| if cs.len() > d { enc(rounder.at(cs, d)) } else { Value::Null }).collect::<Vec<_>>()).collect::<Vec<_>>(),
                    "scalarAt": coords.iter().map(|cs| json!([enc(rounder.scalar_at(1.23456789, cs, 0)), enc(rounder.scalar_at(-0.000123456, cs, 1))])).collect::<Vec<_>>(),
                    "full": coords.iter().map(|cs| if cs.is_empty() { Value::Null } else {
                        json!([enc(full.at(cs, 0)), enc(full.scalar_at(7.123456789, cs, 0)), enc(FULL_PRECISION_ROUNDER.at(cs, 0))])
                    }).collect::<Vec<_>>(),
                })
            }
            _ => return None,
        })
    });
}
