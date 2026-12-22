//! The ONNX models of today's app (`ui/electron-*.cjs`, `ui/src/ocrClient.ts`), run in this process: PP-OCRv6 text
//! reading, the chart-element detector, and the two graph type classifiers.
//!
//! - [`worker::Models`] is what the app holds: one thread that owns every model, loads each on first use, and answers
//!   one request at a time. A request can be cancelled, and is bounded.
//! - [`reader::Reader`] is what runs on that thread: the calls the app makes, each a sentence when it is refused.
//! - `paddle`, `figdet`, `figtype`: pixels to tensors and back, ported number for number.

pub mod figdet;
pub mod figtype;
pub mod paddle;
pub mod picture;
pub mod reader;
pub mod runtime;
pub mod worker;

pub use picture::Picture;
pub use reader::Reader;
pub use worker::{Models, Pending};
