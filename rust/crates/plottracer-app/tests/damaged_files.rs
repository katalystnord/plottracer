//! Damaged, cut, wrongly named and hostile files, opened as a person opens them. Each ends in a refusal that is said,
//! with the document in hand as it was, or in a document that saves and opens again the same.

mod broken;

use broken::*;
use plottracer_app::app::PlotTracerApp;
use plottracer_engine::base64::{base64_to_bytes, bytes_to_base64};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MOST: Duration = Duration::from_secs(20);

fn folder(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join("damaged").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn golden(file: &str) -> Vec<Value> {
    let all: Value = serde_json::from_slice(&std::fs::read(repo().join(format!("rust/golden/data/{file}.json"))).unwrap()).unwrap();
    all["cases"].as_array().unwrap().clone()
}

/// A document with work in it, saved.
fn at_work() -> PlotTracerApp {
    let mut app = PlotTracerApp::default();
    let one = json!({
        "plotTracerProject": 1,
        "image": { "dataURL": format!("data:image/png;base64,{}", bytes_to_base64(&small_png())), "fileName": "cure.png" },
        "plotData": {
            "version": [4, 2],
            "axesColl": [{ "name": "XY", "type": "XYAxes", "isLogX": false, "isLogY": false, "calibrationPoints": [
                { "px": 1, "py": 40, "dx": "0", "dy": "0", "dz": null }, { "px": 50, "py": 40, "dx": "10", "dy": "0", "dz": null },
                { "px": 1, "py": 40, "dx": "0", "dy": "0", "dz": null }, { "px": 1, "py": 10, "dx": "0", "dy": "100", "dz": null }] }],
            "datasetColl": [{ "name": "cure", "axesName": "XY", "colorRGB": [200, 0, 0, 255], "data": [{ "x": 20, "y": 30 }] }],
            "measurementColl": []
        },
        "provenance": { "source": { "name": "paper.pdf", "page": 3 } }
    });
    static AT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let at = AT.get_or_init(|| {
        let at = folder("at-work").join("one.json");
        std::fs::write(&at, one.to_string()).unwrap();
        at
    });
    app.open_path(at);
    assert!(app.w.error.is_none() && app.w.session.is_calibrated(), "{:?}", app.w.error);
    app
}

fn small_png() -> Vec<u8> {
    plottracer_app::raster::Raster { rgba: vec![200; 60 * 50 * 4], width: 60, height: 50 }.to_png().unwrap()
}

/// Open it over work in hand and say what is wrong with what came of it. `Ok(true)`: it opened.
fn opens_or_is_refused(at: &Path) -> Result<bool, String> {
    let mut app = at_work();
    let before = document(&app);
    survives("opening", MOST, || app.open_path(at))?;
    if let Some(list) = app.w.documents.picker.clone() {
        let figures = survives("listing", MOST, || list.figures())?;
        if figures.is_empty() {
            return Err("an empty list to choose from".into());
        }
        return Ok(true);
    }
    let refused = app.w.error.clone();
    let after = survives("saving", MOST, || document(&app))?;
    // a project whose picture cannot be read opens with everything else it holds, says so, and keeps the picture's bytes
    let without_picture = refused.is_some() && app.w.image.is_none();
    if let Some(why) = refused.filter(|_| !without_picture) {
        if why.trim().is_empty() {
            return Err("a refusal without words".into());
        }
        return match difference(&before, &after) {
            Some(d) => Err(format!("refused ({why}), and the document in hand changed: {d}")),
            None => Ok(false),
        };
    }
    if app.w.image.is_none() && !without_picture && app.w.notice.is_none() {
        return Err("it opened without a picture, and nothing says so".into());
    }
    // a picture alone is no project yet
    if after.is_none() {
        return Ok(true);
    }
    let again = at.with_extension("again.zip");
    std::fs::write(&again, app.w.project_to_save().unwrap().bytes().unwrap()).unwrap();
    let mut second = PlotTracerApp::default();
    survives("opening again", MOST, || second.open_path(&again))?;
    if let Some(e) = second.w.error.as_ref().filter(|_| !without_picture) {
        return Err(format!("what it saved does not open: {e}"));
    }
    let differ = difference(&after, &document(&second));
    if differ.is_some() && app.w.session.get_calibration_error().is_some() {
        // the readings of a calibration that is said to be wrong are nothing to keep
        return Ok(true);
    }
    match differ {
        Some(d) => Err(format!("saved and opened again it is another document: {d}")),
        None => Ok(true),
    }
}

/// Damage these until the time is up. Every failure is listed, one of a kind, and its file is kept.
fn damage(kind: &str, seconds: u64, files: &[(String, Vec<u8>)], how: impl Fn(&[u8], &mut Chance) -> Vec<u8>) {
    let dir = folder(kind);
    let mut wrong = std::collections::BTreeMap::<String, String>::new();
    let (mut opened, mut tried) = (0, 0);
    for seed in seeds(seconds) {
        let mut c = Chance::new(seed);
        let (name, bytes) = c.of(files);
        let at = dir.join(name);
        let bad = how(bytes, &mut c);
        std::fs::write(&at, &bad).unwrap();
        tried += 1;
        match opens_or_is_refused(&at) {
            Ok(o) => opened += usize::from(o),
            Err(why) => {
                let key: String = why.chars().filter(|c| !c.is_ascii_digit()).take(70).collect();
                if !wrong.contains_key(&key) {
                    std::fs::write(dir.join(format!("wrong-{seed}-{name}")), &bad).unwrap();
                    wrong.insert(key, format!("seed {seed}, {name}: {}", why.chars().take(900).collect::<String>()));
                }
            }
        }
    }
    eprintln!("{kind}: {tried} tried, {opened} opened");
    assert!(tried > 20, "too few were tried: {tried}");
    assert!(wrong.is_empty(), "{}", wrong.values().cloned().collect::<Vec<_>>().join("\n\n"));
}

fn read(paths: &[&str]) -> Vec<(String, Vec<u8>)> {
    paths.iter().map(|p| (Path::new(p).file_name().unwrap().to_string_lossy().into_owned(), std::fs::read(repo().join(p)).unwrap())).collect()
}

fn pictures() -> Vec<(String, Vec<u8>)> {
    use image::ImageFormat as F;
    let src = plottracer_app::raster::Raster::open(&repo().join("samples/errorbar-tensile-cure.png")).unwrap().crop(60, 60, 90, 70).unwrap();
    let img = image::DynamicImage::from(image::RgbaImage::from_raw(90, 70, src.rgba).unwrap());
    let rgb = image::DynamicImage::from(img.to_rgb8());
    let mut out: Vec<(String, Vec<u8>)> = [(F::Png, "a.png", &img), (F::Jpeg, "a.jpg", &rgb), (F::WebP, "a.webp", &img), (F::Bmp, "a.bmp", &rgb), (F::Gif, "a.gif", &img)]
        .into_iter()
        .map(|(f, name, i)| {
            let mut b = std::io::Cursor::new(Vec::new());
            i.write_to(&mut b, f).unwrap();
            (name.to_string(), b.into_inner())
        })
        .collect();
    out.extend(read(&["rust/fixtures/jpeg2000/grey.j2k", "rust/fixtures/jpeg2000/lossy.jp2"]));
    out.push(("a.svg".into(), b"<svg xmlns='http://www.w3.org/2000/svg' width='90' height='70' viewBox='0 0 90 70'><defs><linearGradient id='g'><stop offset='0' stop-color='red'/></linearGradient><path id='p' d='M1 1 L 40 40 C 1 2 3 4 5 6 Z'/></defs><rect width='90' height='70' fill='url(#g)'/><use href='#p' x='3' stroke='#123' stroke-width='2' stroke-dasharray='3 1'/><text x='4' y='30' font-size='12'>10 kPa</text></svg>".to_vec()));
    out
}

#[test]
fn damaged_pictures() {
    damage("pictures", 12, &pictures(), damaged);
}

#[test]
fn damaged_pages() {
    let v = "rust/fixtures/engine/vector";
    let mut all = read(&["samples/multipage-figures.pdf", "rust/fixtures/ui/multipage.tiff"]);
    for f in ["heatmap", "picture", "gstate", "predashed", "lines-markers", "bars-rcairo", "figverify/r_base_pdf"] {
        all.extend(read(&[&format!("{v}/{f}.pdf")]));
    }
    for e in std::fs::read_dir(repo().join("rust/golden/data/tiff")).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "tif")) {
        all.push((e.file_name().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap()));
    }
    all.sort();
    damage("pages", 20, &all, damaged);
}

/// Projects as JSON, of every graph type the engine's own cases hold, each with a picture that can be drawn.
fn projects() -> Vec<Value> {
    let url = format!("data:image/png;base64,{}", bytes_to_base64(&small_png()));
    let mut out = Vec::new();
    for c in golden("engine_project_file") {
        let mut p = c["input"][0].clone();
        match c["fn"].as_str().unwrap() {
            "serializeProject" => p["image"]["dataURL"] = json!(url),
            "serializeMultiFigureProject" => p["figures"].as_array_mut().into_iter().flatten().for_each(|f| f["image"]["dataURL"] = json!(url)),
            _ => continue,
        }
        out.push(p);
    }
    assert!(out.len() > 100);
    out
}

/// Whole projects of every type: what opens has to save and open again the same.
#[test]
fn every_project_saves_and_opens_the_same() {
    let dir = folder("whole");
    let mut wrong = Vec::new();
    let mut opened = 0;
    for (i, p) in projects().iter().enumerate() {
        let at = dir.join(format!("{i}.json"));
        std::fs::write(&at, p.to_string()).unwrap();
        match opens_or_is_refused(&at) {
            Ok(o) => opened += usize::from(o),
            Err(why) => wrong.push(format!("{i}: {}", why.chars().take(900).collect::<String>())),
        }
    }
    eprintln!("{opened} opened");
    assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.iter().take(6).cloned().collect::<Vec<_>>().join("\n\n"));
}

fn places(v: &Value, at: &str, out: &mut Vec<String>) {
    if !at.is_empty() {
        out.push(at.to_string());
    }
    match v {
        Value::Object(m) => m.iter().for_each(|(k, v)| places(v, &format!("{at}/{}", k.replace('~', "~0").replace('/', "~1")), out)),
        Value::Array(a) => a.iter().enumerate().take(6).for_each(|(i, v)| places(v, &format!("{at}/{i}"), out)),
        _ => {}
    }
}

/// A project with some of its values gone, or of another kind, or beyond all bounds.
fn wrong_values(p: &Value, c: &mut Chance) -> Value {
    let mut p = p.clone();
    for _ in 0..1 + c.below(3) {
        let mut all = Vec::new();
        places(&p, "", &mut all);
        all.retain(|a| !a.ends_with("/dataURL"));
        if all.is_empty() {
            break;
        }
        let at = c.of(&all).clone();
        let (parent, key) = at.rsplit_once('/').unwrap();
        match c.below(8) {
            0 => {
                match p.pointer_mut(parent) {
                    Some(Value::Object(m)) => drop(m.shift_remove(key)),
                    Some(Value::Array(a)) => drop(a.remove(key.parse().unwrap())),
                    _ => {}
                };
            }
            1 => {
                if let Some(Value::Array(a)) = p.pointer_mut(parent) {
                    let i: usize = key.parse().unwrap();
                    let v = a[i].clone();
                    a.insert(i, v);
                }
            }
            _ => {
                let huge: Value = serde_json::from_str("1e308").unwrap();
                let bad = [json!(null), json!(true), json!(""), json!("NaN"), json!("x"), json!(-1), json!(0), json!(1.5), json!(1e18), huge, json!(-1e300), json!(4294967296u64), json!([]), json!({}), json!([[1]]), json!("Infinity"), json!(1e-320), json!("\u{0}\u{202e}\n")];
                if let Some(v) = p.pointer_mut(&at) {
                    *v = c.of(&bad).clone();
                }
            }
        }
    }
    p
}

#[test]
fn projects_with_wrong_values() {
    let all: Vec<(String, Vec<u8>)> = projects().iter().enumerate().map(|(i, p)| (format!("{i}.json"), p.to_string().into_bytes())).collect();
    damage("values", 15, &all, |b, c| wrong_values(&serde_json::from_slice(b).unwrap(), c).to_string().into_bytes());
}

#[test]
fn damaged_archives() {
    let dir = folder("whole-archives");
    let mut all = Vec::new();
    for (i, p) in projects().iter().enumerate().step_by(5) {
        let at = dir.join("a.json");
        std::fs::write(&at, p.to_string()).unwrap();
        let mut app = PlotTracerApp::default();
        app.open_path(&at);
        if app.w.error.is_none() {
            all.push((format!("{i}.zip"), app.w.project_to_save().unwrap().bytes().unwrap()));
        }
    }
    damage("archives", 12, &all, damaged);
}

/// Other programs' projects: Engauge, StarryDigitizer, WebPlotDigitizer.
#[test]
fn damaged_projects_of_other_programs() {
    let all: Vec<(String, Vec<u8>)> = golden("engine_import_registry").iter().filter(|c| c["fn"] == "identify").enumerate().map(|(i, c)| (format!("{i}.dat"), base64_to_bytes(c["input"][0].as_str().unwrap()).unwrap())).collect();
    damage("foreign", 12, &all, damaged);
}

// -------------------------------------------------------------------- files made to do harm

/// Open it over work in hand: it is refused with these words, soon, and the work is as it was.
fn is_refused(name: &str, bytes: &[u8], says: &str) {
    let at = folder(&format!("hostile-{name}")).join(name);
    std::fs::write(&at, bytes).unwrap();
    let mut app = at_work();
    let before = document(&app);
    survives(name, MOST, || app.open_path(&at)).unwrap();
    let said = app.w.error.clone().unwrap_or_default();
    assert!(said.contains(says), "{name}: {said:?}");
    assert_eq!(difference(&before, &document(&app)), None, "{name}");
}

fn chunk(kind: &[u8], data: &[u8]) -> Vec<u8> {
    let body = [kind, data].concat();
    let crc = !body.iter().fold(!0u32, |c, &b| (0..8).fold(c ^ u32::from(b), |c, _| if c & 1 == 1 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 }));
    [&(data.len() as u32).to_be_bytes()[..], &body, &crc.to_be_bytes()].concat()
}

fn png_that_says(w: u32, h: u32) -> Vec<u8> {
    let head = [&w.to_be_bytes()[..], &h.to_be_bytes(), &[8, 6, 0, 0, 0]].concat();
    [b"\x89PNG\r\n\x1a\n".to_vec(), chunk(b"IHDR", &head), chunk(b"IDAT", &[0x78, 0x9c, 0x63, 0, 0, 0, 1, 0, 1]), chunk(b"IEND", &[])].concat()
}

#[test]
fn a_picture_that_says_it_is_enormous_is_refused() {
    let large = "the picture is too large";
    is_refused("a.png", &png_that_says(60000, 60000), large);
    let mut bmp = pictures().iter().find(|p| p.0 == "a.bmp").unwrap().1.clone();
    bmp[18..22].copy_from_slice(&60000i32.to_le_bytes());
    bmp[22..26].copy_from_slice(&60000i32.to_le_bytes());
    is_refused("a.bmp", &bmp, large);
    let mut gif = pictures().iter().find(|p| p.0 == "a.gif").unwrap().1.clone();
    gif[6..10].fill(0xff);
    is_refused("a.gif", &gif, large);
    is_refused("a.svg", b"<svg xmlns='http://www.w3.org/2000/svg' width='100000' height='100000'><rect width='9' height='9'/></svg>", large);
    let pdf = String::from_utf8_lossy(&std::fs::read(repo().join("rust/fixtures/engine/vector/gstate.pdf")).unwrap()).into_owned();
    let at = pdf.find("/MediaBox").unwrap();
    let end = at + pdf[at..].find(']').unwrap() + 1;
    is_refused("a.pdf", format!("{}/MediaBox [0 0 60000 60000]{}", &pdf[..at], &pdf[end..]).as_bytes(), "Could not open that PDF.");
}

#[test]
fn a_file_of_the_wrong_name_or_none_at_all_is_told_by_what_it_holds() {
    let dir = folder("names");
    for (name, bytes) in pictures() {
        let at = dir.join(format!("{name}.csv"));
        std::fs::write(&at, bytes).unwrap();
        assert_eq!(opens_or_is_refused(&at), Ok(true), "{name}");
    }
    is_refused("empty.png", b"", "Can't open \"empty.png\"");
    is_refused("text.pdf", b"value,1\n2,3\n", "Can't open \"text.pdf\"");
    is_refused("half.pdf", b"%PDF-1.7\n", "Could not open that PDF.");
}

/// A drawing can name other files; one from somebody else must not show, or wait for, what is on this computer.
#[test]
fn a_drawing_brings_in_no_other_file() {
    let dir = folder("links");
    std::fs::write(dir.join("secret.png"), plottracer_app::raster::Raster { rgba: [255, 0, 0, 255].repeat(100), width: 10, height: 10 }.to_png().unwrap()).unwrap();
    let svg = |href: &str| format!("<svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'><rect width='10' height='10' fill='white'/><image width='10' height='10' href='{href}'/></svg>");
    let secret = plottracer_app::raster::Raster::decode(svg(&dir.join("secret.png").display().to_string()).as_bytes()).unwrap();
    assert!(secret.rgba.iter().all(|&b| b == 255), "the other file is in the picture");
    // a picture inside it is its own, unless that one is enormous
    let own = |b: &[u8]| plottracer_app::raster::Raster::decode(svg(&format!("data:image/png;base64,{}", bytes_to_base64(b))).as_bytes()).unwrap();
    assert_eq!(own(&std::fs::read(dir.join("secret.png")).unwrap()).rgba[..4], [255, 0, 0, 255]);
    assert!(own(&png_that_says(60000, 60000)).rgba.iter().all(|&b| b == 255));
}

#[cfg(unix)]
#[test]
fn what_is_no_file_is_refused_at_once() {
    let dir = folder("pipe");
    let pipe = dir.join("pipe.png");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    for at in [pipe, PathBuf::from("/dev/zero"), dir.clone()] {
        let (tx, rx) = std::sync::mpsc::channel();
        let path = at.clone();
        std::thread::spawn(move || {
            let mut app = at_work();
            app.open_path(&path);
            let _ = tx.send(app.w.error.clone());
        });
        let said = rx.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| panic!("{} is waited for", at.display()));
        assert_eq!(said.as_deref(), Some("Could not open the image - it is not a file"), "{}", at.display());
    }
}

#[test]
fn a_file_too_large_to_hold_is_not_read() {
    let at = folder("large").join("large.png");
    std::fs::File::create(&at).unwrap().set_len(20 << 30).unwrap();
    let mut app = at_work();
    survives("large", MOST, || app.open_path(&at)).unwrap();
    std::fs::remove_file(&at).unwrap();
    assert_eq!(app.w.error.as_deref(), Some("Could not open the image - it is larger than 1 GB"));
    assert!(app.w.session.is_calibrated(), "the work in hand is still there");
}

/// An archive as somebody with bad intent makes one: each entry's name, method, stored bytes' place and sizes.
struct Archive {
    data: Vec<u8>,
    list: Vec<u8>,
    count: u32,
}

impl Archive {
    fn new() -> Self {
        Archive { data: Vec::new(), list: Vec::new(), count: 0 }
    }
    /// Put bytes in; where they are.
    fn put(&mut self, bytes: &[u8]) -> u32 {
        let at = self.data.len() as u32;
        self.data.extend_from_slice(b"PK\x03\x04");
        self.data.extend_from_slice(&[0; 26]);
        self.data.extend_from_slice(bytes);
        at
    }
    fn name(&mut self, name: &str, method: u16, at: u32, packed: u32, says: u32) {
        let mut h = vec![0u8; 46];
        h[..4].copy_from_slice(b"PK\x01\x02");
        h[10..12].copy_from_slice(&method.to_le_bytes());
        h[20..24].copy_from_slice(&packed.to_le_bytes());
        h[24..28].copy_from_slice(&says.to_le_bytes());
        h[28..30].copy_from_slice(&(name.len() as u16).to_le_bytes());
        h[42..46].copy_from_slice(&at.to_le_bytes());
        self.list.extend_from_slice(&h);
        self.list.extend_from_slice(name.as_bytes());
        self.count += 1;
    }
    fn bytes(self) -> Vec<u8> {
        let mut end = b"PK\x05\x06\0\0\0\0".to_vec();
        end.extend_from_slice(&[(self.count as u16).to_le_bytes(), (self.count as u16).to_le_bytes()].concat());
        end.extend_from_slice(&(self.list.len() as u32).to_le_bytes());
        end.extend_from_slice(&(self.data.len() as u32).to_le_bytes());
        end.extend_from_slice(&[0, 0]);
        [self.data, self.list, end].concat()
    }
}

const TOO_MUCH: &str = "the archive expands to far more data than a project should contain";

#[test]
fn an_archive_that_unfolds_without_end_is_refused() {
    // a thousand entries that are all the same 20 MB, each said to be empty
    let mut z = Archive::new();
    let at = z.put(&vec![b' '; 20 << 20]);
    let project = z.put(b"{}");
    for i in 0..1000 {
        z.name(&format!("{i}"), 0, at, 20 << 20, 0);
    }
    z.name("project.json", 0, project, 2, 2);
    is_refused("same.zip", &z.bytes(), TOO_MUCH);
    // a thousand figures that all show the same picture
    let figures: Vec<Value> = (0..1000).map(|i| json!({ "name": format!("{i}"), "image": { "path": "a", "mime": "image/png" }, "plotData": {} })).collect();
    let text = json!({ "plotTracerProject": 1, "figures": figures }).to_string();
    let mut z = Archive::new();
    let at = z.put(&vec![7; 20 << 20]);
    let project = z.put(text.as_bytes());
    z.name("a", 0, at, 20 << 20, 20 << 20);
    z.name("project.json", 0, project, text.len() as u32, text.len() as u32);
    is_refused("figures.zip", &z.bytes(), TOO_MUCH);
    // four billion entries, says a file of a hundred bytes
    let mut b = Archive::new().bytes();
    let mut end = b.split_off(b.len() - 22);
    let mut more = vec![0u8; 56];
    more[..4].copy_from_slice(b"PK\x06\x06");
    more[32..36].fill(0xff);
    more[48..52].copy_from_slice(&500u32.to_le_bytes());
    let mut find = vec![0u8; 20];
    find[..4].copy_from_slice(b"PK\x06\x07");
    end[8] = 1;
    find[8..12].copy_from_slice(&4u32.to_le_bytes());
    is_refused("many.zip", &[b"PK\x03\x04".to_vec(), more, find, end].concat(), "no project.json");
}

/// Names in an archive are only names: nothing is written, and nothing outside it is read.
#[test]
fn an_archive_reaches_no_file_outside_it() {
    let dir = folder("outside");
    std::fs::write(dir.join("secret.png"), small_png()).unwrap();
    let secret = dir.join("secret.png").display().to_string();
    let text = json!({ "plotTracerProject": 1, "image": { "path": secret, "mime": "image/png" }, "plotData": {} }).to_string();
    let mut z = Archive::new();
    let (a, b) = (z.put(text.as_bytes()), z.put(b"gone"));
    z.name("project.json", 0, a, text.len() as u32, text.len() as u32);
    z.name("../../../secret.png", 0, b, 4, 4);
    is_refused("names.zip", &z.bytes(), "Project archive is missing its image");
    assert_eq!(std::fs::read(dir.join("secret.png")).unwrap(), small_png());
}

#[test]
fn a_changed_digit_in_a_saved_project_is_told() {
    let dir = folder("digit");
    let app = at_work();
    let bytes = app.w.project_to_save().unwrap().bytes().unwrap();
    let text = contents(&bytes).into_iter().find(|f| f.0 == "project.json").unwrap().1;
    let text = serde_json::from_slice::<Value>(&text).unwrap().to_string();
    let picture = small_png();
    let mut z = Archive::new();
    let (a, b) = (z.put(text.as_bytes()), z.put(&picture));
    z.name("project.json", 0, a, text.len() as u32, text.len() as u32);
    z.name("image.png", 0, b, picture.len() as u32, picture.len() as u32);
    // its checksum is left at 0, as good as any wrong one
    std::fs::write(dir.join("a.zip"), z.bytes()).unwrap();
    let mut app = PlotTracerApp::default();
    app.open_path(&dir.join("a.zip"));
    assert_eq!(app.w.session.get_data_points().len(), 1, "what can be read is there");
    assert!(app.w.notice.as_deref().unwrap_or_default().starts_with("This project file is damaged"), "{:?}", app.w.notice);
    std::fs::write(dir.join("b.zip"), bytes).unwrap();
    app.open_path(&dir.join("b.zip"));
    assert_eq!(app.w.notice, None);
}

/// Each `use` draws the one before it twice: thirty lines that are a thousand million shapes.
#[test]
fn a_drawing_that_doubles_itself_ends() {
    let mut svg = String::from("<svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'><defs><g id='a0'><rect width='1' height='1'/></g>");
    for i in 1..30 {
        svg += &format!("<g id='a{i}'><use href='#a{0}'/><use href='#a{0}'/></g>", i - 1);
    }
    svg += "</defs><use href='#a29'/></svg>";
    is_refused("double.svg", svg.as_bytes(), "Can't open");
}

fn pdf(content: &str, more: &str) -> Vec<u8> {
    let mut out = String::from("%PDF-1.7\n");
    let mut at = Vec::new();
    for (i, body) in ["<</Type/Catalog/Pages 2 0 R>>".to_string(), "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(), "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]/Contents 4 0 R/Resources<</XObject<</F 5 0 R>>>>>>".into(), format!("<</Length {}>>stream\n{content}\nendstream", content.len()), more.to_string()].into_iter().enumerate() {
        at.push(out.len());
        out += &format!("{} 0 obj\n{body}\nendobj\n", i + 1);
    }
    let xref = out.len();
    out += &format!("xref\n0 6\n0000000000 65535 f \n{}trailer<</Size 6/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF", at.iter().map(|a| format!("{a:010} 00000 n \n")).collect::<String>());
    out.into_bytes()
}

/// Things inside things inside things: read by going down each time, they would use the stack up and end the program.
#[test]
fn what_is_nested_without_end_ends() {
    let dir = folder("nested");
    let deep = |open: &str, close: &str, n: usize| format!("{}{}", open.repeat(n), close.repeat(n));
    let n = 200_000;
    let form = |c: &str| format!("<</Type/XObject/Subtype/Form/BBox[0 0 200 200]/Resources<</XObject<</F 5 0 R>>>>/Length {}>>stream\n{c}\nendstream", c.len());
    let files: Vec<(&str, Vec<u8>)> = vec![
        ("groups.svg", format!("<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'>{}</svg>", deep("<g opacity='.9'>", "</g>", n)).into_bytes()),
        ("few-groups.svg", format!("<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'>{}<rect width='3' height='3'/>{}</svg>", "<g opacity='.9'>".repeat(900), "</g>".repeat(900)).into_bytes()),
        ("a.dig", format!("<?xml version='1.0'?><!DOCTYPE engauge><Document>{}</Document>", deep("<CoordSystem>", "</CoordSystem>", n)).into_bytes()),
        ("a.json", format!("{{\"plotTracerProject\":1,\"plotData\":{}}}", deep("[", "]", n)).into_bytes()),
        ("arrays.pdf", pdf(&format!("{} TJ", deep("[", "]", n)), "null")),
        ("dicts.pdf", pdf("0 0 9 9 re f", &deep("<</A", ">>", n))),
        ("states.pdf", pdf(&format!("{} 0 0 9 9 re f", "q ".repeat(n)), "null")),
        ("itself.pdf", pdf("/F Do", &form("/F Do 0 0 9 9 re f"))),
        ("twice-itself.pdf", pdf("/F Do", &form("/F Do /F Do 0 0 9 9 re f"))),
    ];
    for (name, bytes) in files {
        eprintln!("{name}");
        let at = dir.join(name);
        std::fs::write(&at, bytes).unwrap();
        // as the window reads it: on a thread of its own, which has less stack than the first one
        let r = std::thread::spawn(move || opens_or_is_refused(&at)).join().unwrap();
        assert!(r.is_ok(), "{name}: {r:?}");
        if let (true, Ok(true)) = (name.ends_with("pdf"), &r) {
            let file = plottracer_pdf::PdfFile::open(std::fs::read(dir.join(name)).unwrap()).unwrap();
            std::thread::spawn(move || survives(name, MOST, || file.read(1, &|| false).map(|_| ()))).join().unwrap().unwrap().unwrap();
        }
    }
}
