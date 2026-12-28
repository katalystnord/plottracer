mod common;
use common::*;
use plottracer_core::model::date_conversion::{Clock, Utc};
use plottracer_engine::base64::{base64_to_bytes, bytes_to_base64};
use plottracer_engine::project_container::*;
use plottracer_engine::project_file::*;
use plottracer_engine::zip_read::{unzip_bounded, MAX_TOTAL_UNCOMPRESSED};
use serde_json::{json, Value};

fn clock(v: &Value) -> Clock<'static> {
    Clock::new(num(v), &Utc)
}

fn b64(v: &Value) -> Vec<u8> {
    base64_to_bytes(v.as_str().unwrap()).unwrap()
}

fn u16_at(b: &[u8], o: usize) -> usize {
    u16::from_le_bytes([b[o], b[o + 1]]) as usize
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn describe_zip(bytes: &[u8]) -> Value {
    let mut entries = Vec::new();
    let mut o = 0;
    while o + 30 <= bytes.len() && u32_at(bytes, o) == 0x0403_4b50 {
        let csize = u32_at(bytes, o + 18) as usize;
        let (nl, el) = (u16_at(bytes, o + 26), u16_at(bytes, o + 28));
        entries.push(json!({
            "name": String::from_utf8(bytes[o + 30..o + 30 + nl].to_vec()).unwrap(),
            "method": u16_at(bytes, o + 8),
            "flags": u16_at(bytes, o + 6),
            "time": u16_at(bytes, o + 10),
            "date": u16_at(bytes, o + 12),
        }));
        o += 30 + nl + el + csize;
    }
    let files = unzip_bounded(bytes, MAX_TOTAL_UNCOMPRESSED).unwrap();
    json!({ "entries": entries, "files": files.iter().map(|(n, d)| json!([n, bytes_to_base64(d)])).collect::<Vec<_>>() })
}

fn source_json(s: &Option<SourceDocument>) -> Value {
    s.as_ref().map_or(Value::Null, |s| json!({ "mime": s.mime, "name": s.name, "bytes": bytes_to_base64(&s.bytes) }))
}

fn project_text(res: &DeserializedProject) -> String {
    let measures = Measures { measurements: res.measurements.clone(), scale: res.measure_scale.clone() };
    let stamp = ProjectStamp { app_version: res.app_version.clone(), saved_at: res.saved_at.clone() };
    serialize_project(res, &res.image_data_url, res.image_file_name.as_deref(), Some(&measures), Some(&res.provenance), None, Some(&stamp))
        .unwrap()
        .to_json()
        .stringify()
}

fn describe_project(res: Result<DeserializedProject, String>) -> Value {
    match res {
        Err(e) => json!({ "error": e }),
        Ok(r) => json!({ "configId": r.config_id, "notice": r.notice, "text": project_text(&r), "source": source_json(&r.source_document) }),
    }
}

fn describe_multi(res: Result<DeserializedMultiFigureProject, String>) -> Value {
    match res {
        Err(e) => json!({ "error": e }),
        Ok(m) => json!({
            "figures": m.figures.into_iter().map(|f| json!({ "name": f.name, "figure": describe_project(Ok(f.project)) })).collect::<Vec<_>>(),
            "activeFigure": m.active_figure,
            "source": source_json(&m.source_document),
        }),
    }
}

fn source_given(v: &Value) -> Option<SourceDocument> {
    (!v.is_null()).then(|| SourceDocument {
        name: v["name"].as_str().map(str::to_string),
        mime: v["mime"].as_str().unwrap().to_string(),
        bytes: b64(&v["bytes"]),
    })
}

fn stamp_given(v: &Value) -> Option<ProjectStamp> {
    (!v.is_null()).then(|| ProjectStamp {
        app_version: v.get("appVersion").and_then(Value::as_str).map(str::to_string),
        saved_at: v.get("savedAt").and_then(Value::as_str).map(str::to_string),
    })
}

fn thrown(e: GunzipError) -> Value {
    json!({ "__throws__": if e == GunzipError::TooLarge { "TooLarge" } else { "Damaged" } })
}

#[test]
fn matches_the_typescript() {
    // Exact: entry names, order, flags, DOS stamps and uncompressed bytes; loader answers and written text.
    replay("engine_project_container", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "serializeProjectZip" => {
                let ck = clock(&i[3]);
                let base = deserialize_project(&i[0], &ck).unwrap();
                let file = serialize_project(
                    &base,
                    i[0]["image"]["dataURL"].as_str().unwrap(),
                    i[0]["image"].get("fileName").and_then(Value::as_str),
                    None,
                    Some(&base.provenance),
                    source_given(&i[1]).as_ref(),
                    stamp_given(&i[2]).as_ref(),
                )
                .unwrap();
                match serialize_project_zip(&file, &ck) {
                    Err(e) => json!({ "error": e }),
                    Ok(z) => json!({
                        "zip": describe_zip(&z),
                        "read": describe_project(deserialize_project_zip(&z, &ck)),
                        "multi": is_multi_figure_container(&z),
                    }),
                }
            }
            "serializeProjectZipUrl" => {
                let ck = clock(&i[2]);
                let base = deserialize_project(&i[0], &ck).unwrap();
                let file = serialize_project(&base, i[1].as_str().unwrap(), None, None, None, None, None).unwrap();
                match serialize_project_zip(&file, &ck) {
                    Err(e) => json!({ "error": e }),
                    Ok(z) => json!({ "zip": describe_zip(&z), "read": describe_project(deserialize_project_zip(&z, &ck)) }),
                }
            }
            "readArchive" => {
                let (a, ck) = (b64(&i[0]), clock(&i[1]));
                json!({
                    "single": describe_project(deserialize_project_zip(&a, &ck)),
                    "multi": describe_multi(deserialize_multi_figure_zip(&a, &ck)),
                    "isMulti": is_multi_figure_container(&a),
                    "isZip": is_zip_container(&a),
                })
            }
            "serializeMultiFigureZip" => {
                let ck = clock(&i[4]);
                let res = deserialize_multi_figure_project(&i[0], &ck).unwrap();
                let to_save: Vec<FigureToSave> = res
                    .figures
                    .iter()
                    .map(|f| FigureToSave {
                        graph: None,
                        source: Default::default(),
                        name: f.name.clone(),
                        session: &f.project,
                        image_data_url: f.project.image_data_url.clone(),
                        image_file_name: f.project.image_file_name.clone(),
                        measures: Some(Measures { measurements: f.project.measurements.clone(), scale: f.project.measure_scale.clone() }),
                        provenance: Some(f.project.provenance.clone()),
                    })
                    .collect();
                let mut file = serialize_multi_figure_project(&to_save, res.active_figure, source_given(&i[1]).as_ref(), stamp_given(&i[2]).as_ref()).unwrap();
                if i[3].as_bool().unwrap() {
                    file.figures.last_mut().unwrap().image_data_url = "not a data url".into();
                }
                match serialize_multi_figure_zip(&file, &ck) {
                    Err(e) => json!({ "error": e }),
                    Ok(z) => json!({
                        "zip": describe_zip(&z),
                        "read": describe_multi(deserialize_multi_figure_zip(&z, &ck)),
                        "isMulti": is_multi_figure_container(&z),
                    }),
                }
            }
            "sniff" => {
                let s = b64(&i[0]);
                json!({
                    "isGzip": is_gzip(&s),
                    "isTar": is_tar_archive(&s),
                    "isTarOrGz": is_tar_or_gzipped_tar(&s),
                    "isZip": is_zip_container(&s),
                    "ifGzip": gunzip_if_gzip(&s).map_or_else(thrown, |b| json!(bytes_to_base64(&b))),
                })
            }
            "gunzipBounded" => {
                let (s, limit) = (b64(&i[0]), num(&i[1]));
                if i[2] == "stopAt" {
                    gunzip_bounded(&s, limit, GunzipMode::StopAt).map_or_else(thrown, |b| {
                        let n = (limit as usize).min(b.len());
                        json!({ "head": bytes_to_base64(&b[..n]), "more": b.len() > limit as usize })
                    })
                } else {
                    gunzip_bounded(&s, limit, GunzipMode::RefuseOver).map_or_else(thrown, |b| json!(bytes_to_base64(&b)))
                }
            }
            _ => return None,
        })
    });
}
