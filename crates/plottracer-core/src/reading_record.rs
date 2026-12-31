//! How a figure was read, step by step: what each step found, what it chose, and what it left out and why. The values
//! say what came out; this says how. It is kept only while someone asks for it (`read --record`), and changes nothing
//! of what is read.

use serde_json::Value;
use std::cell::RefCell;
use std::sync::{Arc, Mutex, MutexGuard};

/// The record of one reading. A thread that works for the reading is given it with [`follow`].
#[derive(Clone, Debug, Default)]
pub struct Record(Arc<Mutex<Vec<Value>>>);

impl Record {
    fn steps(&self) -> MutexGuard<'_, Vec<Value>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

thread_local! {
    /// Of the reading this thread works for, so two figures read at once do not write in each other's.
    static RECORD: RefCell<Option<Record>> = const { RefCell::new(None) };
}

/// Start a new record on this thread; an earlier one is dropped.
pub fn start() {
    follow(Some(Record::default()));
}

/// The record this thread writes in, to hand to a thread that works for it.
pub fn current() -> Option<Record> {
    RECORD.with_borrow(|r| r.clone())
}

/// From here on, this thread writes in `record`.
pub fn follow(record: Option<Record>) {
    RECORD.set(record);
}

/// End the record and take its steps, in the order they were made.
pub fn take() -> Vec<Value> {
    RECORD.take().map(|r| std::mem::take(&mut *r.steps())).unwrap_or_default()
}

/// One step: its name, and what it found. `what` is not worked out where no record is kept.
pub fn note(step: &str, what: impl FnOnce() -> Value) {
    if let Some(record) = current() {
        let said = serde_json::json!({ "step": step, "what": what() });
        record.steps().push(said);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reading_on_another_thread_does_not_write_in_this_one_unless_it_works_for_it() {
        start();
        let mine = current();
        std::thread::spawn(|| note("another figure", || Value::Null)).join().unwrap();
        std::thread::spawn(move || {
            follow(mine);
            note("this figure", || Value::Null);
        })
        .join()
        .unwrap();
        let steps = take();
        assert_eq!(steps.iter().map(|s| s["step"].as_str().unwrap()).collect::<Vec<_>>(), ["this figure"]);
        note("nobody asked", || panic!("not worked out"));
        assert!(take().is_empty());
    }
}
