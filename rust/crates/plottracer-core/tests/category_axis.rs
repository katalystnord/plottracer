mod common;
use common::*;
use plottracer_core::model::category_axis::*;
use serde_json::{json, Value};

fn undef() -> Value {
    Value::String("__undefined__".into())
}

fn pt(v: &Value) -> CategoryAxisPoint {
    CategoryAxisPoint { x: num(&v["x"]), y: num(&v["y"]) }
}

fn enc_pt(p: &CategoryAxisPoint) -> Value {
    json!({ "x": enc(p.x), "y": enc(p.y) })
}

fn nums(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(num).collect()
}

fn encs(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|x| enc(*x)).collect())
}

fn state(c: &CategoryAxis) -> Value {
    json!({
        "name": c.name,
        "categories": c.get_categories(),
        "count": c.get_category_count(),
        "edges": c.get_axis_edges().map_or(Value::Null, |e| json!([enc_pt(&e[0]), enc_pt(&e[1])])),
        "hasGeometry": c.has_geometry(),
        "marked": c.categories_marked(),
        "clicked": c.get_clicked().as_str(),
        "convention": c.get_convention().as_str(),
        "ticks": encs(c.get_tick_params()),
        "tickPoints": c.get_tick_points().iter().map(enc_pt).collect::<Vec<_>>(),
        "dividers": encs(&c.get_divider_params()),
        "dividerPoints": c.get_divider_points().iter().map(enc_pt).collect::<Vec<_>>(),
        "adjusted": c.has_adjustments(),
        "stale": c.ticks_are_stale(),
        "declared": c.has_declared_count(),
    })
}

fn s(v: &Value) -> String {
    v.as_str().unwrap().to_string()
}

fn apply(c: &mut CategoryAxis, op: &str, a: &[Value]) -> Value {
    match op {
        "addCategory" => json!(c.add_category(s(&a[0]))),
        "renameCategory" => json!(c.rename_category(num(&a[0]), s(&a[1]))),
        "getCategoryIndex" => json!(c.get_category_index(a[0].as_str().unwrap())),
        "reorderCategories" => json!(c.reorder_categories(&nums(&a[0]))),
        "removeCategory" => json!(c.remove_category(num(&a[0]))),
        "setAxisEdges" => json!(c.set_axis_edges(pt(&a[0]), pt(&a[1]))),
        "markCategories" => {
            c.mark_categories();
            undef()
        }
        "setClicked" => {
            c.set_clicked(CategoryClicks::parse(a[0].as_str().unwrap()).unwrap());
            undef()
        }
        // the TypeScript refuses a string that names no convention; the Rust type cannot hold one
        "setConvention" => match TickConvention::parse(a[0].as_str().unwrap()) {
            Some(v) => json!(c.set_convention(v)),
            None => json!(false),
        },
        "setCategoryCount" => json!(c.set_category_count(num(&a[0]))),
        "regenerateTicks" => json!(c.regenerate_ticks()),
        "restoreTickParams" => json!(c.restore_tick_params(&nums(&a[0]), a.get(1).and_then(|v| v.as_bool()).unwrap_or(false))),
        "markCountDeclared" => {
            c.mark_count_declared();
            undef()
        }
        "moveTick" => json!(c.move_tick(num(&a[0]), pt(&a[1]))),
        "bandIndexAt" => c.band_index_at(pt(&a[0])).map_or(Value::Null, |i| json!(i)),
        "bandCoordinateAt" => c.band_coordinate_at(pt(&a[0])).map_or(Value::Null, enc),
        other => panic!("unknown op {other}"),
    }
}

#[test]
fn matches_the_typescript() {
    // Exact: projections and interpolations use only + - * /, which round identically in V8 and Rust.
    replay("category_axis", 0.0, |c| {
        let ops = c.input.as_array().unwrap();
        Some(match c.fn_name.as_str() {
            "sequence" => {
                let mut ax = CategoryAxis::new();
                let mut out = vec![json!({ "ret": undef(), "state": state(&ax) })];
                for o in ops {
                    let ret = apply(&mut ax, o["op"].as_str().unwrap(), o["args"].as_array().unwrap());
                    out.push(json!({ "ret": ret, "state": state(&ax) }));
                }
                Value::Array(out)
            }
            "dragThenRestore" => {
                let mut ax = CategoryAxis::new();
                for o in ops {
                    apply(&mut ax, o["op"].as_str().unwrap(), o["args"].as_array().unwrap());
                }
                let ticks = ax.get_tick_params().to_vec();
                let mut d = CategoryAxis::new();
                let h = |x: f64| CategoryAxisPoint { x, y: 100.0 };
                d.set_axis_edges(h(0.0), h(1000.0));
                d.set_category_count(ops[1]["args"][0].as_f64().unwrap());
                let restored = d.restore_tick_params(&ticks, true);
                json!({ "ticks": encs(&ticks), "restored": restored, "after": encs(d.get_tick_params()) })
            }
            _ => return None,
        })
    });
}
