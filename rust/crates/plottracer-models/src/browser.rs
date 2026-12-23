//! The models in a browser: a worker of the page's own holds them (`rust/web/models.js`), so that a read does not
//! stop the page. Questions wait here and go one at a time; the worker fetches a model's file when a question first
//! needs it. Nothing about a figure leaves the page.

use crate::question::{Answer, Question};
use crate::runtime::Stop;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_time::Instant;

/// How long one question may take, its downloads apart. The detector alone takes 15 seconds where a page may use one
/// thread only.
const LIMIT: Duration = Duration::from_secs(180);

type Wake = Box<dyn FnOnce()>;

struct Waiting {
    id: u64,
    question: Question,
    pixels: Arc<dyn AsRef<[u8]>>,
    size: (usize, usize),
}

#[derive(Default)]
struct Desk {
    worker: Option<web_sys::Worker>,
    last: u64,
    queue: VecDeque<Waiting>,
    /// The question the worker has, and when something was last heard of it.
    at_work: Option<(u64, Instant)>,
    /// A model's file on its way, in words.
    fetching: Option<String>,
    wakes: HashMap<u64, Wake>,
    answers: HashMap<u64, Result<Answer, String>>,
}

thread_local! {
    static DESK: RefCell<Desk> = RefCell::default();
    static REDRAW: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
}

/// The app's handle on the models.
#[derive(Clone, Copy, Default)]
pub struct Models;

impl Models {
    pub fn put<P: AsRef<[u8]> + 'static>(&self, question: Question, pixels: Arc<P>, size: (usize, usize), wake: impl FnOnce() + 'static) -> Pending {
        let id = DESK.with_borrow_mut(|d| {
            d.last += 1;
            d.wakes.insert(d.last, Box::new(wake));
            d.queue.push_back(Waiting { id: d.last, question: question.clone(), pixels, size });
            d.last
        });
        send_next();
        Pending { id, question, over: false }
    }

    /// Have the page drawn again when there is news of a fetch.
    pub fn redraw_with(&self, redraw: impl Fn() + 'static) {
        REDRAW.set(Some(Box::new(redraw)));
    }

    /// What is being fetched for the question in hand, if something is.
    pub fn fetching(&self) -> Option<String> {
        DESK.with_borrow(|d| d.fetching.clone())
    }
}

/// An answer on its way. Dropping it gives the question up.
pub struct Pending {
    id: u64,
    question: Question,
    over: bool,
}

/// A question's answer.
pub type Asked = Pending;

impl Pending {
    pub fn poll(&mut self) -> Option<Result<Answer, String>> {
        if self.over {
            return None;
        }
        let answer = DESK.with_borrow_mut(|d| {
            if let Some(a) = d.answers.remove(&self.id) {
                return Some(a.map_err(|e| if e.is_empty() { self.question.about().sentence("the reader stopped unexpectedly.", &Stop::after(LIMIT)) } else { e }));
            }
            let late = d.at_work.is_some_and(|(id, heard)| id == self.id && heard.elapsed() > LIMIT);
            late.then(|| {
                d.stop_worker();
                Err(self.question.about().late(LIMIT.as_secs_f64()))
            })
        })?;
        self.over = true;
        send_next();
        Some(answer)
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if self.over {
            return;
        }
        DESK.with_borrow_mut(|d| {
            d.queue.retain(|w| w.id != self.id);
            d.wakes.remove(&self.id);
            d.answers.remove(&self.id);
        });
    }
}

impl Desk {
    fn stop_worker(&mut self) {
        if let Some(w) = self.worker.take() {
            w.terminate();
        }
        self.at_work = None;
        self.fetching = None;
    }

    /// The question in hand is answered. A question given up is no longer waited for.
    fn answered(&mut self, id: u64, answer: Result<Answer, String>) -> Option<Wake> {
        self.at_work = None;
        self.fetching = None;
        let wake = self.wakes.remove(&id)?;
        self.answers.insert(id, answer);
        Some(wake)
    }
}

fn worker() -> Result<web_sys::Worker, JsValue> {
    let options = web_sys::WorkerOptions::new();
    options.set_type(web_sys::WorkerType::Module);
    let w = web_sys::Worker::new_with_options("./models.js", &options)?;
    let heard = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(|e: web_sys::MessageEvent| {
        let of = |k: &str| js_sys::Reflect::get(&e.data(), &k.into()).unwrap_or_default();
        let id = of("id").as_f64().unwrap_or(0.0) as u64;
        if let Some(said) = of("fetching").as_string() {
            // the wake stays for the answer
            DESK.with_borrow_mut(|d| {
                d.fetching = (!said.is_empty()).then_some(said);
                d.at_work = Some((id, Instant::now()));
            });
            REDRAW.with_borrow(|r| r.iter().for_each(|r| r()));
            return;
        }
        let answer = match of("answer").as_string() {
            Some(a) => serde_json::from_str(&a).unwrap_or_else(|e| Err(e.to_string())),
            None => Err(of("error").as_string().unwrap_or_default()),
        };
        finish(id, answer, false);
    });
    w.set_onmessage(Some(heard.as_ref().unchecked_ref()));
    heard.forget();
    // the worker itself failed: whoever waits is told, and the next question starts another
    let failed = Closure::<dyn FnMut(web_sys::Event)>::new(|_| {
        if let Some((id, _)) = DESK.with_borrow(|d| d.at_work) {
            finish(id, Err(String::new()), true);
        }
    });
    w.set_onerror(Some(failed.as_ref().unchecked_ref()));
    failed.forget();
    Ok(w)
}

fn finish(id: u64, answer: Result<Answer, String>, broken: bool) {
    let wake = DESK.with_borrow_mut(|d| {
        if broken {
            d.stop_worker();
        }
        d.answered(id, answer)
    });
    if let Some(w) = wake {
        w();
    }
    send_next();
}

/// Hand the worker the next question, if it has none.
fn send_next() {
    let wake = DESK.with_borrow_mut(|d| {
        if d.at_work.is_some() {
            return None;
        }
        let next = d.queue.pop_front()?;
        d.at_work = Some((next.id, Instant::now()));
        let sent = (|| {
            if d.worker.is_none() {
                d.worker = Some(worker()?);
            }
            let message = js_sys::Object::new();
            let set = |k: &str, v: JsValue| js_sys::Reflect::set(&message, &k.into(), &v);
            let pixels = js_sys::Uint8Array::from((*next.pixels).as_ref());
            set("id", (next.id as f64).into())?;
            set("question", serde_json::to_string(&next.question).unwrap_or_default().into())?;
            set("files", next.question.files().iter().map(|f| JsValue::from_str(f)).collect::<js_sys::Array>().into())?;
            set("pixels", pixels.clone().into())?;
            set("width", (next.size.0 as f64).into())?;
            set("height", (next.size.1 as f64).into())?;
            d.worker.as_ref().ok_or(JsValue::NULL)?.post_message_with_transfer(&message, &js_sys::Array::of1(&pixels.buffer()))
        })();
        match sent {
            Ok(()) => None,
            Err(_) => {
                d.stop_worker();
                d.answered(next.id, Err(String::new()))
            }
        }
    });
    if let Some(w) = wake {
        w();
    }
}

/// In the worker: a question and its answer, both as text. The files it needs have been fetched.
#[wasm_bindgen]
pub fn models_answer(question: &str, pixels: &[u8], width: usize, height: usize) -> String {
    use crate::reader::{ModelDirs, Reader};
    use crate::runtime::Gpu;
    thread_local! {
        static READER: RefCell<Reader> = RefCell::new(Reader::new(ModelDirs::under(std::path::Path::new("")), Gpu::new(None)));
    }
    let answer: Result<Answer, String> = match serde_json::from_str::<Question>(question) {
        Ok(q) => READER.with_borrow_mut(|r| q.put(r, pixels, width, height, &Stop::after(LIMIT))),
        Err(e) => Err(e.to_string()),
    };
    serde_json::to_string(&answer).unwrap_or_default()
}
