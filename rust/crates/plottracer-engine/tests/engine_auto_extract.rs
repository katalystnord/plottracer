//! Replays rust/golden/data/engine_auto_extract.json: the plan for seeded legends and series on every graph type, the
//! report lines, and the entries read from bars and inks on the repository's figures and on synthetic bar charts.
//! Exact: colors are 5-bit bin centers and boxes integer pixels.

mod common;

use common::{enc, num, read_png, replay, Case};
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::auto_extract::*;
use plottracer_engine::legend_read::{LegendEntry, SampleKind};
use plottracer_engine::tool_mode::AutoExtractKind;
use serde_json::{json, Value};

fn hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}
/// An image argument: `{w, h, hex}`, `{w, h, pal, idx}` (a palette and one base-36 index per pixel) or `{file}`.
fn image(v: &Value) -> (Vec<u8>, usize, usize) {
    if let Some(f) = v["file"].as_str() {
        let im = read_png(f);
        return (im.data, im.width, im.height);
    }
    let (w, h) = (v["w"].as_u64().unwrap() as usize, v["h"].as_u64().unwrap() as usize);
    if let Some(idx) = v["idx"].as_str() {
        let pal: Vec<Vec<u8>> = v["pal"].as_array().unwrap().iter().map(|c| c.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u8).collect()).collect();
        return (idx.chars().flat_map(|ch| pal[ch.to_digit(36).unwrap() as usize].clone()).collect(), w, h);
    }
    (hex(v["hex"].as_str().unwrap()), w, h)
}

fn config(v: &Value) -> AutoExtractConfig<'_> {
    AutoExtractConfig { id: v["id"].as_str().unwrap(), auto_extract_kind: v["autoExtractKind"].as_str().map(|s| AutoExtractKind::parse(s).unwrap()) }
}

fn sample(s: &str) -> SampleKind {
    match s {
        "swatch" => SampleKind::Swatch,
        "line" => SampleKind::Line,
        _ => SampleKind::Marker,
    }
}

fn bx(v: &Value) -> IBox {
    IBox { x0: num(&v["x0"]), y0: num(&v["y0"]), x1: num(&v["x1"]), y1: num(&v["y1"]) }
}
fn bj(b: &IBox) -> Value {
    json!({"x0": enc(b.x0), "y0": enc(b.y0), "x1": enc(b.x1), "y1": enc(b.y1)})
}
fn rgb_json(c: &[f64; 3]) -> Value {
    json!([enc(c[0]), enc(c[1]), enc(c[2])])
}

fn entry_json(e: &LegendEntry) -> Value {
    json!({
        "name": e.name,
        "colour": e.colour.as_ref().map_or(Value::Null, rgb_json),
        "sample": e.sample.map(|s| s.as_str()),
        "textBox": bj(&e.text_box),
        "sampleBox": e.sample_box.as_ref().map_or(Value::Null, bj),
    })
}

fn area(v: &Value) -> Option<AreaRect> {
    if v.is_null() {
        return None;
    }
    Some(AreaRect { x: num(&v["x"]), y: num(&v["y"]), width: num(&v["width"]), height: num(&v["height"]) })
}

fn run(c: &Case) -> Option<Value> {
    let i = &c.input;
    Some(match c.fn_name.as_str() {
        "constants" => json!({"AUTO_EXTRACT_ALL_GREYED": AUTO_EXTRACT_ALL_GREYED}),
        "autoExtractTools" => json!(auto_extract_tools(&config(&i["config"])).iter().map(|t| t.as_str()).collect::<Vec<_>>()),
        "autoExtractAllGreyed" => json!(auto_extract_all_greyed(&config(&i["config"]), i["byHand"].as_bool().unwrap())),
        "planAutoExtract" => {
            let entries: Vec<LegendEntry> = i["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| LegendEntry {
                    name: e["name"].as_str().unwrap().to_string(),
                    colour: e["colour"].as_array().map(|a| [num(&a[0]), num(&a[1]), num(&a[2])]),
                    sample: e["sample"].as_str().map(sample),
                    text_box: bx(&e["textBox"]),
                    sample_box: None,
                })
                .collect();
            let series: Vec<PlanSeries> = i["series"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| PlanSeries {
                    index: s["index"].as_u64().unwrap() as usize,
                    name: s["name"].as_str().unwrap().to_string(),
                    point_count: s["pointCount"].as_u64().unwrap() as usize,
                    color: s["color"].as_array().map(|a| a.iter().map(num).collect()),
                })
                .collect();
            let steps = plan_auto_extract(&config(&i["config"]), &entries, &series);
            Value::Array(
                steps
                    .iter()
                    .map(|st| match st {
                        AutoExtractStep::Read { entry, name, colour, tool, into, shares } => {
                            let mut o = json!({"entry": entry, "name": name, "colour": rgb_json(colour), "tool": tool.as_str(),
                                "into": match into { ReadInto::Series(k) => json!(k), ReadInto::New => json!("new") }});
                            if let Some(s) = shares {
                                o["shares"] = json!(s);
                            }
                            o
                        }
                        AutoExtractStep::ReadWith { entry, name, read_with } => json!({"entry": entry, "name": name, "readWith": read_with}),
                        AutoExtractStep::Skip { entry, name, skip } => json!({"entry": entry, "name": name, "skip": skip}),
                    })
                    .collect(),
            )
        }
        "shapesCounted" => json!(shapes_counted(num(&i["n"]), i["noun"].as_str().unwrap())),
        "autoExtractNotRead" => json!(auto_extract_not_read(i["name"].as_str().unwrap())),
        "errorBarsSeenText" => json!(error_bars_seen_text(i["name"].as_str().unwrap(), num(&i["count"]))),
        "autoExtractFooter" => json!(auto_extract_footer(i["b"].as_bool().unwrap())),
        "autoExtractLine" => {
            let r = &i["read"];
            let noun = r["shapes"]["noun"].as_str().map(str::to_string);
            let read = ReadCounts {
                points: num(&r["points"]),
                lines: if r["lines"].is_null() { None } else { Some(num(&r["lines"])) },
                gaps: if r["gaps"].is_null() { None } else { Some(num(&r["gaps"])) },
                shapes: if r["shapes"].is_null() { None } else { Some((num(&r["shapes"]["count"]), noun.as_deref().unwrap())) },
            };
            json!(auto_extract_line(i["name"].as_str().unwrap(), &read))
        }
        "checksum" => {
            let im = read_png(i["file"].as_str().unwrap());
            let (mut sum, mut xor) = (0i64, 0i32);
            for (k, &v) in im.data.iter().enumerate() {
                sum = (sum + v as i64 * ((k % 251) as i64 + 1)) % 2147483647;
                xor ^= (v as i32) << (k % 24);
            }
            json!({"width": im.width, "height": im.height, "sum": sum, "xor": xor})
        }
        "entriesFromBars" => {
            let (data, w, h) = image(&i["image"]);
            let bars: Vec<ScoredBox> = i["bars"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| ScoredBox { x0: num(&b["x0"]), y0: num(&b["y0"]), x1: num(&b["x1"]), y1: num(&b["y1"]), score: if b["score"].is_null() { None } else { Some(num(&b["score"])) } })
                .collect();
            Value::Array(entries_from_bars(&bars, &data, w, h, area(&i["dataArea"])).iter().map(entry_json).collect())
        }
        "entriesFromInks" => {
            let (data, w, h) = image(&i["image"]);
            Value::Array(
                entries_from_inks(&data, w, h, area(&i["dataArea"]).unwrap())
                    .iter()
                    .map(|e| {
                        let mut o = entry_json(&e.entry);
                        if let Some(b) = e.error_bars {
                            o["errorBars"] = json!({"count": b.count, "at": [enc(b.at[0]), enc(b.at[1])]});
                        }
                        o
                    })
                    .collect(),
            )
        }
        _ => return None,
    })
}

#[test]
fn auto_extract_matches_the_typescript() {
    replay("engine_auto_extract", 0.0, run);
}
