//! The ONNX models of today's app (`ui/electron-*.cjs`, `ui/src/ocrClient.ts`), run in this process: PP-OCRv6 text
//! reading, the chart-element detector, and the two graph type classifiers.
//!
//! - [`worker::Models`] is what the app holds: one thread that owns every model, loads each on first use, and answers
//!   one request at a time. A request can be cancelled, and is bounded.
//! - [`reader::Reader`] is what runs on that thread: the calls the app makes, each a sentence when it is refused.
//! - `paddle`, `figdet`, `figtype`: pixels to tensors and back, ported number for number. `markers` is our own.

#[cfg(target_arch = "wasm32")]
pub mod browser;
#[cfg(all(feature = "gpu", target_os = "linux", target_arch = "x86_64"))]
mod dawn;
pub mod figdet;
pub mod figtype;
pub mod markers;
pub mod paddle;
pub mod picture;
pub mod question;
pub mod reader;
#[cfg_attr(target_arch = "wasm32", path = "runtime_web.rs")]
pub mod runtime;
#[cfg(not(target_arch = "wasm32"))]
pub mod worker;

#[cfg(target_arch = "wasm32")]
pub use browser::{Asked, Models};
pub use picture::Picture;
pub use question::{Answer, Question};
pub use reader::Reader;
#[cfg(not(target_arch = "wasm32"))]
pub use worker::{Asked, Models, Pending};
