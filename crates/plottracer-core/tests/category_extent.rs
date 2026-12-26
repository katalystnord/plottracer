mod common;
use common::*;
use plottracer_core::algorithms::blob_detect::{Blob, BlobBox};
use plottracer_core::algorithms::category_extent::*;
use plottracer_core::algorithms::segment_fill::Point2D;
use serde_json::{json, Value};

fn blob(b: &Value) -> Blob {
    Blob {
        centroid: Point2D { x: 0.0, y: 0.0 },
        area: 1.0,
        diameter: 1.0,
        bbox: BlobBox { min_x: num(&b["minX"]), min_y: num(&b["minY"]), max_x: num(&b["maxX"]), max_y: num(&b["maxY"]) },
        members: None,
    }
}

fn axis(v: &Value) -> CategoryAxis {
    CategoryAxis::parse(v.as_str().unwrap()).unwrap()
}

#[test]
fn matches_the_typescript() {
    replay("category_extent", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "SAME_CATEGORY_OVERLAP" => enc(SAME_CATEGORY_OVERLAP),
            "sameCategoryExtent" => json!(same_category_extent(&blob(&i[0]), &blob(&i[1]), axis(&i[2]))),
            "extentReaders" => {
                let (b, e) = (blob(&i[0]), extent_readers(axis(&i[1])));
                json!([enc(e.value_lo(&b)), enc(e.value_hi(&b)), enc(e.cat_lo(&b)), enc(e.cat_hi(&b))])
            }
            _ => return None,
        })
    });
}
