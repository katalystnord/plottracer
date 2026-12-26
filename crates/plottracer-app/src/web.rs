//! What a browser has instead of a disk: a file the person picks or drops is read into memory and has a path there, and
//! a file that is written is a download. Nothing is sent anywhere.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

thread_local! {
    static FILES: RefCell<HashMap<PathBuf, Vec<u8>>> = RefCell::default();
    static PICKED: Cell<u64> = const { Cell::new(0) };
    static PASTED: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static UNSAVED: Cell<bool> = const { Cell::new(false) };
}

fn js(e: JsValue) -> Error {
    Error::other(e.as_string().or_else(|| js_sys::Reflect::get(&e, &"message".into()).ok()?.as_string()).unwrap_or_else(|| "the browser refused".into()))
}

/// Keep a file the person gave, under a path of its own.
pub fn keep(name: &str, bytes: Vec<u8>) -> PathBuf {
    let n = PICKED.with(|p| p.replace(p.get() + 1));
    let path = Path::new("/picked").join(n.to_string()).join(name.replace('/', "_"));
    FILES.with_borrow_mut(|f| f.insert(path.clone(), bytes));
    path
}

/// A kept file's bytes. It is read once, and its memory is given back.
pub fn take(path: &Path) -> std::io::Result<Vec<u8>> {
    FILES.with_borrow_mut(|f| f.remove(path)).ok_or_else(|| ErrorKind::NotFound.into())
}

/// Where the app's own small files (settings, panel width, best scores) are kept between visits, in this browser only.
pub const OWN_FILES: &str = "/plottracer";

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// A small file written on this visit or an earlier one.
pub fn remembered(path: &Path) -> Option<String> {
    storage()?.get_item(path.to_str()?).ok()?
}

/// Keep one. A browser that keeps nothing (a private window, storage refused) forgets it with the page.
pub fn remember(path: &Path, text: &str) {
    if let (Some(s), Some(key)) = (storage(), path.to_str()) {
        let _ = s.set_item(key, text);
    }
}

/// Let the browser draw and answer for a while.
pub async fn pause(ms: i32) {
    let wait = js_sys::Promise::new(&mut |done, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&done, ms);
        }
    });
    let _ = JsFuture::from(wait).await;
}

/// The browser's own file dialog. None: closed without a file.
pub async fn pick(extensions: Vec<String>) -> Option<PathBuf> {
    let document = web_sys::window()?.document()?;
    let input: web_sys::HtmlInputElement = document.create_element("input").ok()?.dyn_into().ok()?;
    input.set_type("file");
    if !extensions.is_empty() {
        input.set_accept(&extensions.iter().map(|e| format!(".{e}")).collect::<Vec<_>>().join(","));
    }
    let answered = js_sys::Promise::new(&mut |done, _| {
        for event in ["change", "cancel"] {
            let _ = input.add_event_listener_with_callback(event, &done);
        }
        input.click();
    });
    JsFuture::from(answered).await.ok()?;
    let file = input.files()?.get(0)?;
    let bytes = JsFuture::from(file.array_buffer()).await.ok()?;
    Some(keep(&file.name(), js_sys::Uint8Array::new(&bytes).to_vec()))
}

/// Hand a file to the browser's downloads.
pub fn download(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = path.file_name().map_or_else(|| "plottracer".into(), |n| n.to_string_lossy().into_owned());
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let kind = web_sys::BlobPropertyBag::new();
    kind.set_type("application/octet-stream");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &kind).map_err(js)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(js)?;
    let document = web_sys::window().and_then(|w| w.document()).ok_or(ErrorKind::Unsupported)?;
    let link: web_sys::HtmlAnchorElement = document.create_element("a").map_err(js)?.unchecked_into();
    link.set_href(&url);
    link.set_download(&name);
    link.click();
    wasm_bindgen_futures::spawn_local(async move {
        pause(60_000).await;
        let _ = web_sys::Url::revoke_object_url(&url);
    });
    Ok(())
}

/// A picture or file pasted since the last look.
pub fn pasted() -> Option<PathBuf> {
    PASTED.take()
}

/// egui's browser side takes pasted text only, so pictures and files are taken here.
pub fn take_pastes(ctx: egui::Context) {
    let took = Closure::<dyn FnMut(web_sys::ClipboardEvent)>::new(move |e: web_sys::ClipboardEvent| {
        let Some(file) = e.clipboard_data().and_then(|d| d.files()).and_then(|f| f.get(0)) else { return };
        e.prevent_default();
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok(bytes) = JsFuture::from(file.array_buffer()).await {
                PASTED.set(Some(keep(&file.name(), js_sys::Uint8Array::new(&bytes).to_vec())));
                ctx.request_repaint();
            }
        });
    });
    if let Some(d) = web_sys::window().and_then(|w| w.document()) {
        let _ = d.add_event_listener_with_callback("paste", took.as_ref().unchecked_ref());
    }
    took.forget();
}

pub fn set_unsaved(unsaved: bool) {
    UNSAVED.set(unsaved);
}

/// Closing or reloading the page asks first while work is unsaved, in the browser's own words.
pub fn ask_before_leaving() {
    let ask = Closure::<dyn FnMut(web_sys::BeforeUnloadEvent)>::new(|e: web_sys::BeforeUnloadEvent| {
        if UNSAVED.get() {
            e.prevent_default();
            e.set_return_value("unsaved");
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.add_event_listener_with_callback("beforeunload", ask.as_ref().unchecked_ref());
    }
    ask.forget();
}
