mod common;
use common::*;
use plottracer_core::algorithms::find_lines::graph::*;
use plottracer_core::algorithms::find_lines::ink::{ink_coverage_of, line_mask, Box};
use plottracer_core::algorithms::find_lines::raster::skeletonize;
use serde_json::{json, Map, Value};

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
fn enc_yx(p: &[Yx]) -> Value {
    Value::Array(p.iter().map(|q| json!([enc(q[0]), enc(q[1])])).collect())
}
fn enc_graph(nodes: &[GraphNode], edges: &[GraphEdge]) -> Value {
    let nodes: Vec<Value> = nodes.iter().map(|n| json!({ "pix": enc_yx(&n.pix), "kind": n.kind.as_str(), "c": [enc(n.c[0]), enc(n.c[1])] })).collect();
    let edges: Vec<Value> = edges
        .iter()
        .map(|e| {
            let mut m = Map::new();
            m.insert("a".into(), json!(e.a));
            m.insert("b".into(), json!(e.b));
            m.insert("pix".into(), enc_yx(&e.pix));
            if e.is_loop {
                m.insert("loop".into(), json!(true));
            }
            Value::Object(m)
        })
        .collect();
    json!({ "nodes": nodes, "edges": edges })
}

/// Exact (tolerance 0): integers, and centers that are means of integers.
#[test]
fn matches_the_typescript() {
    replay("graph", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "skeletonGraph" => {
                let skel: Vec<u8> = i[0].as_array().unwrap().iter().map(|v| num(v) as u8).collect();
                let (n, e) = skeleton_graph(&skel, num(&i[1]) as usize, num(&i[2]) as usize);
                enc_graph(&n, &e)
            }
            "figure" => {
                let img = read_png(i[0].as_str().unwrap());
                let (w, h) = (img.width, img.height);
                let ink = [num(&i[1][0]), num(&i[1][1]), num(&i[1][2])];
                let b = &i[2];
                let bx = Box { x0: num(&b["x0"]), y0: num(&b["y0"]), x1: num(&b["x1"]), y1: num(&b["y1"]) };
                let cov = ink_coverage_of(&img.data, w, h, ink);
                let skel = skeletonize(&line_mask(&cov, w, h, &bx, &[], 0.3, 70.0, 3.0), w, h);
                let (nodes, edges) = skeleton_graph(&skel, w, h);
                json!({
                    "nodes": nodes.len(),
                    "kinds": nodes.iter().map(|n| &n.kind.as_str()[..1]).collect::<String>(),
                    "nodePix": fnv_ints(nodes.iter().flat_map(|n| n.pix.iter().flat_map(|p| [p[0] as i64, p[1] as i64]))),
                    "cSum": enc(nodes.iter().fold(0.0, |s, n| s + n.c[0] * 3.0 + n.c[1])),
                    "edges": edges.len(),
                    "loops": edges.iter().filter(|e| e.is_loop).count(),
                    "ends": fnv_ints(edges.iter().flat_map(|e| [e.a.map_or(-1, |v| v as i64), e.b.map_or(-1, |v| v as i64)])),
                    "edgePix": fnv_ints(edges.iter().flat_map(|e| e.pix.iter().flat_map(|p| [p[0] as i64, p[1] as i64]))),
                })
            }
            _ => return None,
        })
    });
}
