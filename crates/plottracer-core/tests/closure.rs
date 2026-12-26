mod common;
use common::*;
use plottracer_core::algorithms::find_lines::closure::*;
use serde_json::Value;

/// Exact: a yes or no.
#[test]
fn matches_the_typescript() {
    let img = read_png("samples/contour-potential-energy.png");
    replay("closure", 0.0, |c| {
        let i = &c.input;
        if c.fn_name != "inkClosesLoop" || i[0].as_str() != Some("samples/contour-potential-energy.png") {
            return None;
        }
        let pts: Vec<[f64; 2]> = i[1].as_array().unwrap().iter().map(|p| [num(&p[0]), num(&p[1])]).collect();
        let ink = [num(&i[2][0]), num(&i[2][1]), num(&i[2][2])];
        let max_gap = if i[3].is_null() { 60.0 } else { num(&i[3]) };
        Some(Value::Bool(ink_closes_loop(&img.data, img.width, img.height, &pts, ink, max_gap)))
    });
}
