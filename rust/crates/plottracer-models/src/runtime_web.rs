//! Running a model in a browser: ONNX Runtime's own browser build (`rust/web/ort.mjs`), on the processor, in the
//! worker of `browser.rs`. The page's files were fetched before a question is put, so a model is loaded by its name.

use std::path::Path;
use std::time::Duration;
use wasm_bindgen::prelude::*;

pub const CANCELLED: &str = "cancelled";
pub const OUT_OF_TIME: &str = "out of time";

#[wasm_bindgen(raw_module = "./ort.mjs")]
extern "C" {
    #[wasm_bindgen(catch)]
    fn load(name: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    fn text(name: &str) -> Result<String, JsValue>;
    #[wasm_bindgen(catch)]
    fn run(model: &JsValue, dims: &[u32], input: &[f32]) -> Result<js_sys::Array, JsValue>;
}

fn said(e: JsValue) -> String {
    js_sys::Reflect::get(&e, &"message".into()).ok().and_then(|m| m.as_string()).unwrap_or_else(|| "the browser refused".into())
}

pub(crate) fn file_text(path: &Path) -> Result<Vec<u8>, String> {
    text(&path.to_string_lossy()).map(String::into_bytes).map_err(said)
}

pub struct Output {
    pub name: String,
    pub dims: Vec<usize>,
    pub data: Vec<f32>,
}

/// A run here is not stopped from within: whoever waits for it ends the worker (`browser.rs`).
#[derive(Clone)]
pub struct Stop(Duration);

impl Stop {
    pub fn after(limit: Duration) -> Stop {
        Stop(limit)
    }

    pub fn cancelled(&self) -> bool {
        false
    }

    pub fn limit(&self) -> Duration {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Cpu,
    Measured,
}

#[derive(Clone)]
pub struct Gpu;

impl Gpu {
    pub fn new(_: Option<&Path>) -> Gpu {
        Gpu
    }
}

pub struct Model(JsValue);

impl Model {
    pub fn load(path: &Path, _: Place, _: &Gpu, _: &Stop) -> Result<Model, String> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        load(&path.to_string_lossy()).map(Model).map_err(|e| format!("the model file {name} could not be loaded ({})", said(e)))
    }

    pub fn run(&mut self, dims: [usize; 4], input: Vec<f32>, _: &Stop) -> Result<Vec<Output>, String> {
        let out = run(&self.0, &dims.map(|d| d as u32), &input).map_err(said)?;
        let of = |v: &JsValue, k: &str| js_sys::Reflect::get(v, &k.into()).unwrap_or_default();
        Ok(out
            .iter()
            .map(|v| Output {
                name: of(&v, "name").as_string().unwrap_or_default(),
                dims: js_sys::Array::from(&of(&v, "dims")).iter().map(|d| d.as_f64().unwrap_or(0.0) as usize).collect(),
                data: js_sys::Float32Array::new(&of(&v, "data")).to_vec(),
            })
            .collect())
    }

    pub fn on_gpu(&self) -> bool {
        false
    }

    pub fn try_gpu(&mut self, _: Duration) {}
}
