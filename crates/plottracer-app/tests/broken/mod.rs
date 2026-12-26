//! What the tests that try to break the program share: chance from a seed, and a document compared with another.
#![allow(dead_code)]

use plottracer_app::app::PlotTracerApp;
use plottracer_engine::zip_read::{unzip_bounded, MAX_TOTAL_UNCOMPRESSED};
use serde_json::Value;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Chance that comes out the same each time (xorshift).
pub struct Chance(u64);

impl Chance {
    pub fn new(seed: u64) -> Chance {
        Chance(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    /// From 0 up to, not including, `n`.
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { ((self.next() >> 33) as usize) % n }
    }
    pub fn part(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn of<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[self.below(list.len())]
    }
}

/// The first seed and how long a loop runs: longer, or from another seed, when asked (`BREAK_SEED`, `BREAK_SECONDS`).
pub fn seeds(seconds: u64) -> impl Iterator<Item = u64> {
    let n = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<u64>().ok());
    let (first, time) = (n("BREAK_SEED").unwrap_or(1), Duration::from_secs(n("BREAK_SECONDS").unwrap_or(seconds)));
    let one = n("BREAK_ONE").is_some();
    let start = Instant::now();
    (first..).enumerate().take_while(move |(i, _)| start.elapsed() < time && !(one && *i > 0)).map(|(_, s)| s)
}

/// Bytes as a bad disk, a cut download or a wrong hand leaves them.
pub fn damaged(from: &[u8], c: &mut Chance) -> Vec<u8> {
    let mut b = from.to_vec();
    for _ in 0..1 + c.below(3) {
        if b.is_empty() {
            break;
        }
        // the heads of files are where their sizes are
        let near = if c.below(2) == 0 { b.len().min(256) } else { b.len() };
        let at = c.below(near);
        match c.below(7) {
            0 => b.truncate(at),
            1 | 2 => b[at] ^= 1 << c.below(8),
            3 => {
                let v = *c.of(&[0u8, 0xff, 0x7f, 0x80]);
                let end = (at + 1 + c.below(4)).min(b.len());
                b[at..end].fill(v);
            }
            4 => {
                let end = (at + 1 + c.below(64)).min(b.len());
                b.drain(at..end);
            }
            5 => {
                let end = (at + 1 + c.below(64)).min(b.len());
                let again = b[at..end].to_vec();
                b.splice(at..at, again);
            }
            _ => b[at] = c.next() as u8,
        }
    }
    b
}

/// Everything a saved project holds, but for when it was saved; None when there is nothing to save.
pub fn document(app: &PlotTracerApp) -> Option<Vec<(String, Vec<u8>)>> {
    let bytes = app.w.project_to_save().ok()?.bytes().unwrap();
    Some(contents(&bytes))
}

pub fn contents(zip: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut files = unzip_bounded(zip, MAX_TOTAL_UNCOMPRESSED).unwrap();
    for (name, data) in &mut files {
        if name == "project.json" {
            let mut j: Value = serde_json::from_slice(data).unwrap();
            j.as_object_mut().unwrap().shift_remove("savedAt");
            // a series without points takes the axes' own slots when it is opened: nothing of the person's
            let one = j.get("plotData").is_some();
            let figures: Vec<&mut Value> = if one { vec![&mut j] } else { j["figures"].as_array_mut().into_iter().flatten().collect() };
            for d in figures.into_iter().flat_map(|f| f["plotData"]["datasetColl"].as_array_mut().into_iter().flatten()) {
                if d["data"].as_array().is_some_and(Vec::is_empty) {
                    d.as_object_mut().unwrap().shift_remove("groupNames");
                }
            }
            *data = serde_json::to_vec_pretty(&j).unwrap();
        }
    }
    files
}

/// A file that names no data area opens with the box round its calibration points: said by neither, it is the same.
fn without_a_box_of_its_own(saved: &[u8], opened: &[u8]) -> Vec<u8> {
    let (Ok(x), Ok(mut y)) = (serde_json::from_slice::<Value>(saved), serde_json::from_slice::<Value>(opened)) else { return opened.to_vec() };
    let without = |x: &Value, y: &mut Value| {
        if x["plotData"]["dataArea"].is_null() {
            if let Some(p) = y.get_mut("plotData").and_then(Value::as_object_mut) {
                p.shift_remove("dataArea");
            }
        }
    };
    // a project of several figures has them in a list, each with its own
    match (x["figures"].as_array(), y.get_mut("figures").and_then(Value::as_array_mut)) {
        (Some(x), Some(y)) => x.iter().zip(y).for_each(|(x, y)| without(x, y)),
        _ => without(&x, &mut y),
    }
    serde_json::to_vec_pretty(&y).unwrap()
}

/// Where two documents part, in words short enough to read.
pub fn difference(a: &Option<Vec<(String, Vec<u8>)>>, b: &Option<Vec<(String, Vec<u8>)>>) -> Option<String> {
    let (a, b) = match (a, b) {
        (Some(a), Some(b)) => (a, b),
        (None, None) => return None,
        _ => return Some("only one of them can be saved".into()),
    };
    if a.iter().map(|f| &f.0).ne(b.iter().map(|f| &f.0)) {
        return Some("they hold other files".into());
    }
    for ((name, x), (_, y)) in a.iter().zip(b) {
        let y = &if name == "project.json" { without_a_box_of_its_own(x, y) } else { y.clone() };
        if x != y {
            let (x, y) = (String::from_utf8_lossy(x), String::from_utf8_lossy(y));
            let at = x.lines().zip(y.lines()).position(|(p, q)| p != q).unwrap_or(0);
            let some = |t: &str| t.lines().skip(at.saturating_sub(4)).take(8).map(|l| l.chars().take(120).collect::<String>()).collect::<Vec<_>>().join("\n");
            return Some(format!("{name}, line {at}:\n{}\n--- and ---\n{}", some(&x), some(&y)));
        }
    }
    None
}

/// Do it, and tell what it panicked with and whether it took too long.
pub fn survives<T>(what: &str, most: Duration, f: impl FnOnce() -> T) -> Result<T, String> {
    let start = Instant::now();
    let r = catch_unwind(AssertUnwindSafe(f)).map_err(|p| {
        let why = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
        format!("{what}: panicked: {why}")
    })?;
    if start.elapsed() > most {
        return Err(format!("{what}: took {:?}", start.elapsed()));
    }
    Ok(r)
}
