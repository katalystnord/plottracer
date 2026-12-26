//! What a call is answered with, and a call that takes more than one frame.

use crate::app::PlotTracerApp;
use egui::Context;
use serde_json::{json, Value};
use std::sync::mpsc::{Receiver, TryRecvError};

#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    Text(String),
    /// A PNG, as base64.
    Picture(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub content: Vec<Content>,
    pub refused: bool,
}

pub fn text(t: impl Into<String>) -> Reply {
    Reply { content: vec![Content::Text(t.into())], refused: false }
}

pub fn refuse(t: impl Into<String>) -> Reply {
    Reply { refused: true, ..text(t) }
}

impl Reply {
    pub fn to_json(&self) -> Value {
        let content: Vec<Value> = self
            .content
            .iter()
            .map(|c| match c {
                Content::Text(t) => json!({ "type": "text", "text": t }),
                Content::Picture(p) => json!({ "type": "image", "data": p, "mimeType": "image/png" }),
            })
            .collect();
        if self.refused { json!({ "isError": true, "content": content }) } else { json!({ "content": content }) }
    }
}

type Ready = Box<dyn FnMut(&mut PlotTracerApp) -> bool>;
type Then = Box<dyn FnOnce(&mut PlotTracerApp, &Context) -> Stage>;

/// Where a call is. One that waits is asked again every frame, so nothing holds the drawing up.
pub enum Stage {
    Done(Reply),
    Wait { ready: Ready, then: Then, /** Frames are what it waits for, so they must come. */ frames: bool },
}

impl From<Reply> for Stage {
    fn from(r: Reply) -> Stage {
        Stage::Done(r)
    }
}

/// Go on once this is true.
pub fn when(ready: impl FnMut(&mut PlotTracerApp) -> bool + 'static, then: impl FnOnce(&mut PlotTracerApp, &Context) -> Stage + 'static) -> Stage {
    Stage::Wait { ready: Box::new(ready), then: Box::new(then), frames: false }
}

/// Go on once the screen shows what was just done.
pub fn settled(then: impl FnOnce(&mut PlotTracerApp, &Context) -> Stage + 'static) -> Stage {
    let mut seen = 0;
    let ready = move |_: &mut PlotTracerApp| {
        seen += 1;
        seen > 2
    };
    Stage::Wait { ready: Box::new(ready), then: Box::new(then), frames: true }
}

/// Go on with what another thread makes; None when it stopped without an answer.
pub fn made<T: 'static>(rx: Receiver<T>, then: impl FnOnce(&mut PlotTracerApp, Option<T>) -> Stage + 'static) -> Stage {
    let got = std::rc::Rc::new(std::cell::RefCell::new(None));
    let put = got.clone();
    let ready = move |_: &mut PlotTracerApp| match rx.try_recv() {
        Ok(v) => {
            *put.borrow_mut() = Some(v);
            true
        }
        Err(TryRecvError::Empty) => false,
        Err(TryRecvError::Disconnected) => true,
    };
    when(ready, move |app, _| {
        let v = got.borrow_mut().take();
        then(app, v)
    })
}
