//! Rust port of `ui/electron-figdet.cjs`: the chart-element detector, RF-DETR Nano fine-tuned on charts.
//!
//! RF-DETR's own `predict()` to the letter: RGB in 0..1, resized to the square input by bilinear sampling without
//! antialiasing, normalized; then a sigmoid over every query's class scores, the 300 best (query, class) pairs, and
//! each box from normalized center, width and height to pixel corners held to the image.

use crate::picture::Picture;
use crate::runtime::{Model, Stop};
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::algorithms::find_lines::geom::js::exp;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::picture_axes::Detection;

pub const SIZE: usize = 768;
const MEAN: [f64; 3] = [0.485, 0.456, 0.406];
const STD: [f64; 3] = [0.229, 0.224, 0.225];
const NUM_SELECT: usize = 300;
/// The training set's classes, in its order. The model carries one output more, which is no class.
pub const CLASSES: [&str; 14] = [
    "plot_area", "x_tick", "y_tick", "x_tick_label", "y_tick_label", "x_title", "y_title", "chart_title", "legend_area", "legend_marker",
    "legend_label", "key_tick", "key_tick_label", "bar",
];

/// One axis of the sampling: the two source indices and the weight of the second.
fn taps(size: usize) -> Vec<(usize, usize, f64)> {
    let s = size as f64 / SIZE as f64;
    (0..SIZE)
        .map(|i| {
            let f = ((i as f64 + 0.5) * s - 0.5).max(0.0);
            let a = (f.floor() as usize).min(size - 1);
            (a, (a + 1).min(size - 1), f - a as f64)
        })
        .collect()
}

pub fn to_input(img: &Picture) -> Vec<f32> {
    let px = img.as_canvas();
    let (xs, ys) = (taps(img.width), taps(img.height));
    let unit: Vec<f64> = (0..256).map(|v| v as f64 / 255.0).collect();
    let mut out = vec![0f32; 3 * SIZE * SIZE];
    let (r, gb) = out.split_at_mut(SIZE * SIZE);
    let (g, b) = gb.split_at_mut(SIZE * SIZE);
    let mut planes = [r, g, b];
    for (yy, &(y0, y1, wy)) in ys.iter().enumerate() {
        let top = &px[y0 * img.width * 4..(y0 + 1) * img.width * 4];
        let bottom = &px[y1 * img.width * 4..(y1 + 1) * img.width * 4];
        for (xx, &(x0, x1, wx)) in xs.iter().enumerate() {
            for (c, plane) in planes.iter_mut().enumerate() {
                let (a, b) = (unit[top[x0 * 4 + c] as usize], unit[top[x1 * 4 + c] as usize]);
                let (d, e) = (unit[bottom[x0 * 4 + c] as usize], unit[bottom[x1 * 4 + c] as usize]);
                let t = a + (b - a) * wx;
                let u = d + (e - d) * wx;
                plane[yy * SIZE + xx] = ((t + (u - t) * wy - MEAN[c]) / STD[c]) as f32;
            }
        }
    }
    out
}

/// The model's two outputs to boxes, best first. A model trained with N classes carries N + 1 outputs, so only the
/// first N names apply.
pub fn postprocess(logits: &[f32], boxes: &[f32], n_classes: usize, width: usize, height: usize) -> Vec<Detection> {
    if n_classes == 0 {
        return Vec::new();
    }
    let names = &CLASSES[..CLASSES.len().min(n_classes - 1)];
    let prob: Vec<f64> = logits.iter().map(|&l| 1.0 / (1.0 + exp(-(l as f64)))).collect();
    let mut order: Vec<usize> = (0..prob.len()).collect();
    order.sort_by(|&a, &b| prob[b].total_cmp(&prob[a]).then(a.cmp(&b)));
    let hold = |v: f64, hi: usize| js::min(js::max(v, 0.0), hi as f64);
    let mut out = Vec::new();
    for &i in order.iter().take(NUM_SELECT) {
        let (q, cls) = (i / n_classes, i % n_classes);
        let (Some(name), Some(b)) = (names.get(cls), boxes.get(q * 4..q * 4 + 4)) else { continue };
        let [cx, cy, w, h] = [b[0] as f64, b[1] as f64, b[2] as f64, b[3] as f64];
        out.push(Detection {
            cls: name.to_string(),
            r#box: IBox {
                x0: hold((cx - w / 2.0) * width as f64, width),
                y0: hold((cy - h / 2.0) * height as f64, height),
                x1: hold((cx + w / 2.0) * width as f64, width),
                y1: hold((cy + h / 2.0) * height as f64, height),
            },
            score: prob[i],
        });
    }
    out
}

pub fn detect(model: &mut Model, img: &Picture, stop: &Stop) -> Result<Vec<Detection>, String> {
    let out = model.run([1, 3, SIZE, SIZE], to_input(img), stop)?;
    let named = |name: &str, at: usize| out.iter().find(|o| o.name == name).or(out.get(at));
    let bad = "the detector answered in a shape it should not";
    let (Some(logits), Some(boxes)) = (named("labels", 1), named("dets", 0)) else { return Err(bad.into()) };
    let n = *logits.dims.get(2).ok_or(bad)?;
    Ok(postprocess(&logits.data, &boxes.data, n, img.width, img.height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_come_out_in_pixels_best_first_without_the_extra_class() {
        // two queries of three outputs: classes 0 and 1, and the one that is no class
        let logits = [-9.0, 2.0, 9.0, 3.0, -9.0, -9.0];
        let boxes = [0.5, 0.5, 0.5, 0.5, 0.1, 0.1, 0.4, 0.4];
        let d = postprocess(&logits, &boxes, 3, 100, 200);
        assert_eq!((d[0].cls.as_str(), d[1].cls.as_str()), ("plot_area", "x_tick"));
        assert_eq!((d[0].r#box.x0, d[0].r#box.y0), (0.0, 0.0));
        assert_eq!((d[1].r#box.x0, d[1].r#box.y0, d[1].r#box.x1, d[1].r#box.y1), (25.0, 50.0, 75.0, 150.0));
        assert!(d.iter().all(|d| d.score < 0.999), "the output that is no class is left out: {d:?}");
    }

    #[test]
    fn an_older_model_has_no_bars() {
        assert!(postprocess(&[9.0; 14], &[0.5; 4], 14, 10, 10).iter().all(|d| d.cls != "bar"));
    }
}
