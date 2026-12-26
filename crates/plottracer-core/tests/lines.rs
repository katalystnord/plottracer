mod common;
use common::*;
use plottracer_core::algorithms::find_lines::dots::*;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::algorithms::find_lines::lines::*;
use serde_json::{json, Value};
use std::collections::HashMap;

type Pt = [f64; 2];

fn fnv_f64(vals: &[f64]) -> String {
    let mut h: u32 = 0x811c9dc5;
    for v in vals {
        for b in v.to_le_bytes() {
            h = (h ^ b as u32).wrapping_mul(0x01000193);
        }
    }
    format!("{h:x}")
}
fn pt(v: &Value) -> Pt {
    [num(&v[0]), num(&v[1])]
}
fn pts(v: &Value) -> Vec<Pt> {
    v.as_array().unwrap().iter().map(pt).collect()
}
fn ept(p: Pt) -> Value {
    json!([enc(p[0]), enc(p[1])])
}
fn bx(v: &Value) -> IBox {
    IBox { x0: num(&v["x0"]), y0: num(&v["y0"]), x1: num(&v["x1"]), y1: num(&v["y1"]) }
}
fn rgb(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn length(p: &[Pt]) -> f64 {
    let mut s = 0.0;
    for i in 1..p.len() {
        s += ((p[i][0] - p[i - 1][0]).powi(2) + (p[i][1] - p[i - 1][1]).powi(2)).sqrt();
    }
    s
}
fn pts_hash(ls: &[Vec<Pt>]) -> String {
    let mut v = Vec::new();
    for l in ls {
        v.push(l.len() as f64);
        for p in l {
            v.extend([p[0], p[1]]);
        }
    }
    fnv_f64(&v)
}
fn role_of(s: &str) -> PointRole {
    match s {
        "measured" => PointRole::Measured,
        "bridged" => PointRole::Bridged,
        _ => PointRole::Shared,
    }
}
fn line_in(v: &Value) -> FoundLine {
    FoundLine {
        points: pts(&v["points"]),
        roles: v["roles"].as_array().unwrap().iter().map(|r| role_of(r.as_str().unwrap())).collect(),
        closed: v["closed"].as_bool().unwrap(),
        gaps: v["gaps"].as_array().unwrap().iter().map(|g| (pt(&g[0]), pt(&g[1]))).collect(),
    }
}
fn line_out(l: &FoundLine) -> Value {
    json!({
        "points": l.points.iter().map(|&p| ept(p)).collect::<Vec<_>>(),
        "roles": l.roles.iter().map(|r| r.as_str()).collect::<Vec<_>>(),
        "closed": l.closed,
        "gaps": l.gaps.iter().map(|&(a, b)| json!([ept(a), ept(b)])).collect::<Vec<_>>(),
    })
}
fn line_summary(l: &FoundLine) -> Value {
    let mut h: Vec<f64> = l.points.iter().flat_map(|p| [p[0], p[1]]).collect();
    for (a, b) in &l.gaps {
        h.extend([a[0], a[1], b[0], b[1]]);
    }
    json!({
        "n": l.points.len(),
        "first": ept(l.points[0]),
        "last": ept(l.points[l.points.len() - 1]),
        "length": enc(length(&l.points)),
        "closed": l.closed,
        "roles": l.roles.iter().map(|r| &r.as_str()[..1]).collect::<String>(),
        "gaps": l.gaps.len(),
        "hash": fnv_f64(&h),
    })
}
fn place_out(p: &Place) -> Value {
    let mut o = json!({ "kind": p.kind.as_str(), "at": ept(p.at), "lines": p.lines });
    if let Some((a, b)) = p.counts {
        o["counts"] = json!([a, b]);
    }
    if let Some(b) = p.bars {
        o["bars"] = json!(b);
    }
    o
}
fn result(r: &FindLinesResult, full: bool) -> Value {
    let places: Vec<Value> = r.places.iter().map(place_out).collect();
    if full {
        let poly = |ls: &[Vec<Pt>]| ls.iter().map(|l| l.iter().map(|&p| ept(p)).collect::<Vec<_>>()).collect::<Vec<_>>();
        return json!({
            "lines": r.lines.iter().map(line_out).collect::<Vec<_>>(),
            "labelInk": poly(&r.label_ink),
            "unresolved": poly(&r.unresolved),
            "places": places,
            "lineWidth": enc(r.line_width),
        });
    }
    json!({
        "lines": r.lines.iter().map(line_summary).collect::<Vec<_>>(),
        "labelInk": { "n": r.label_ink.len(), "hash": pts_hash(&r.label_ink) },
        "unresolved": { "n": r.unresolved.len(), "hash": pts_hash(&r.unresolved) },
        "places": places,
        "lineWidth": enc(r.line_width),
    })
}

/// Exact (tolerance 0) on every figure: the stages' sorts are stable and V8's Math is replicated, so the lines
/// come out point for point; summarized figures are pinned by a hash over every coordinate's bits.
#[test]
fn matches_the_typescript() {
    let mut imgs: HashMap<String, Image> = HashMap::new();
    for c in load("lines") {
        if c.fn_name.starts_with("findLines") {
            let p = c.input[0].as_str().unwrap().to_string();
            imgs.entry(p.clone()).or_insert_with(|| read_png(&p));
        }
    }
    replay("lines", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "findLines" | "findLinesFull" => {
                let img = &imgs[i[0].as_str().unwrap()];
                let o = &i[3];
                let opts = FindLinesOptions {
                    contour: o["contour"].as_bool().unwrap_or(false),
                    masks: o["masks"].as_array().map_or(vec![], |m| m.iter().map(bx).collect()),
                    colours_are_levels: o["coloursAreLevels"].as_bool().unwrap_or(false),
                    residual_tolerance: o.get("residualTolerance").map(num),
                    other_inks: o["otherInks"].as_array().map_or(vec![], |m| m.iter().map(rgb).collect()),
                };
                let r = find_lines(&img.data, img.width, img.height, rgb(&i[1]), bx(&i[2]), &opts);
                result(&r, c.fn_name == "findLinesFull")
            }
            "groupPieces" => {
                let p: Vec<Vec<Pt>> = i[0].as_array().unwrap().iter().map(pts).collect();
                json!(group_pieces(&p, num(&i[1])))
            }
            "findDots" => find_dots_case(c),
            "chainDots" => {
                let dots: Vec<Dot> = pts(&i[0]).into_iter().map(|c| Dot { c, pix: vec![] }).collect();
                json!(chain_dots(&dots, num(&i[1])))
            }
            "chainToLine" => {
                let dots: Vec<Dot> = pts(&i[1]).into_iter().map(|c| Dot { c, pix: vec![] }).collect();
                let ch: Vec<usize> = i[0].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as usize).collect();
                line_out(&chain_to_line(&ch, &dots))
            }
            "uncross" => {
                let ls: Vec<FoundLine> = i[0].as_array().unwrap().iter().map(line_in).collect();
                json!(uncross(ls, num(&i[1]) as usize).iter().map(line_out).collect::<Vec<_>>())
            }
            "unspiral" => {
                let ls: Vec<FoundLine> = i[0].as_array().unwrap().iter().map(line_in).collect();
                json!(unspiral(ls, num(&i[1])).iter().map(line_out).collect::<Vec<_>>())
            }
            _ => return None,
        })
    });
}

/// The drawn mask comes as run lengths, alternating, from a run of 0s.
fn find_dots_case(c: &Case) -> Value {
    let i = &c.input;
    let (w, h) = (num(&i[2]) as usize, num(&i[3]) as usize);
    let mut mask: Vec<u8> = Vec::with_capacity(w * h);
    for (k, r) in i[4].as_array().unwrap().iter().enumerate() {
        mask.extend(std::iter::repeat_n((k % 2) as u8, r.as_u64().unwrap() as usize));
    }
    let lw = num(&i[1]);
    let in_b = |p: Pt| p[0] > 5.0 && p[1] > 5.0 && p[0] < w as f64 - 5.0 && p[1] < h as f64 - 5.0;
    let dots = find_dots(&mask, w, h, lw, &in_b, &mut |_| true);
    let mut ph = Vec::new();
    for d in &dots {
        ph.push(d.pix.len() as f64);
        ph.extend(d.pix.iter().map(|&p| p as f64));
    }
    json!({ "n": dots.len(), "c": dots.iter().map(|d| ept(d.c)).collect::<Vec<_>>(), "pix": fnv_f64(&ph) })
}
