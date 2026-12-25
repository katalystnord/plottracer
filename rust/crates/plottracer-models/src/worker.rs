//! The thread the models live on, and how the app asks it for something.
//!
//! ONNX Runtime computes on the thread that calls it, so a request never runs on the one that draws. One thread, one
//! request at a time; a request can be cancelled, dropping its [`Pending`] cancels it, and each step of it (one model
//! run, or one model's loading) is bounded. A step that cannot even be stopped is answered for and its thread left
//! behind; the next request starts a fresh one.

use crate::question::{Answer, Question};
use crate::picture::Picture;
use crate::reader::{About, LastSeen, ModelDirs, Reader};
use crate::runtime::{Gpu, Stop, CANCELLED};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long one read may take before it becomes a refusal.
const STEP_LIMIT: Duration = Duration::from_secs(30);
/// How much longer a step that was told to stop is waited for.
const GRACE: Duration = Duration::from_secs(5);

type Job = Box<dyn FnOnce(&mut Reader) + Send>;

/// The app's handle on the models. Cloning it shares the thread.
#[derive(Clone)]
pub struct Models(Arc<Shared>);

struct Shared {
    dirs: ModelDirs,
    state_dir: Option<PathBuf>,
    limit: Duration,
    /// The thread's inbox, once it has been started.
    jobs: Mutex<Option<Sender<Job>>>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    seen: LastSeen,
}

impl Models {
    /// `state_dir`: the program's own folder, where a GPU trial leaves its marker.
    pub fn new(dirs: ModelDirs, state_dir: Option<PathBuf>) -> Models {
        Models::with_limit(dirs, state_dir, STEP_LIMIT)
    }

    fn with_limit(dirs: ModelDirs, state_dir: Option<PathBuf>, limit: Duration) -> Models {
        Models(Arc::new(Shared { dirs, state_dir, limit, jobs: Mutex::default(), thread: Mutex::default(), seen: LastSeen::default() }))
    }

    /// Ask for something. `wake` is called when the answer is there (egui's `request_repaint`).
    pub fn ask<T: Send + 'static>(
        &self,
        about: About,
        job: impl FnOnce(&mut Reader, &Stop) -> Result<T, String> + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
    ) -> Pending<T> {
        let stop = Stop::after(self.0.limit);
        let (tx, rx) = channel();
        let inner = stop.clone();
        let mut job: Job = Box::new(move |reader| {
            let answer = if inner.cancelled() { Err(CANCELLED.into()) } else { job(reader, &inner) };
            let _ = tx.send(answer);
            wake();
        });
        let mut jobs = self.jobs();
        for _ in 0..2 {
            if jobs.is_none() {
                *jobs = self.start();
            }
            match jobs.as_ref().map(|j| j.send(job)) {
                Some(Ok(())) => break,
                // the thread is gone: a new one, once
                Some(Err(back)) => {
                    job = back.0;
                    *jobs = None;
                }
                None => break,
            }
        }
        Pending { rx, stop, about, models: self.clone(), over: false }
    }

    /// Ask one of the questions the models know, about the pixels of a picture of this size.
    pub fn put<P: AsRef<[u8]> + Send + Sync + 'static>(&self, question: Question, pixels: Arc<P>, size: (usize, usize), wake: impl FnOnce() + Send + 'static) -> Asked {
        // what the detector has seen already is not waited for behind other work
        let known = (question == Question::Elements).then(|| self.0.seen.on(&Picture::new((*pixels).as_ref(), size.0, size.1)?)).flatten();
        if let Some(found) = known {
            let (tx, rx) = channel();
            let _ = tx.send(Ok(Answer::Elements(found)));
            wake();
            return Pending { rx, stop: Stop::after(self.0.limit), about: question.about(), models: self.clone(), over: false };
        }
        self.ask(question.about(), move |reader, stop| question.put(reader, (*pixels).as_ref(), size.0, size.1, stop), wake)
    }

    fn jobs(&self) -> std::sync::MutexGuard<'_, Option<Sender<Job>>> {
        self.0.jobs.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn start(&self) -> Option<Sender<Job>> {
        let (tx, rx) = channel::<Job>();
        let (dirs, state, limit, seen) = (self.0.dirs.clone(), self.0.state_dir.clone(), self.0.limit, self.0.seen.clone());
        let thread = std::thread::Builder::new()
            .name("models".into())
            .spawn(move || {
                let mut reader = Reader::sharing(dirs, Gpu::new(state.as_deref()), seen);
                while let Ok(job) = rx.recv() {
                    // a fault in one request loses its answer, not the reader's thread
                    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&mut reader))).is_err() {
                        break;
                    }
                    reader.idle(limit);
                }
            })
            .ok()?;
        *self.0.thread.lock().unwrap_or_else(|e| e.into_inner()) = Some(thread);
        Some(tx)
    }

    /// Before the program ends: let the thread finish and give the graphics card back, waiting no longer than this.
    /// A program that ends while the card is being given back can crash inside the card's driver.
    pub fn close(&self, longest: Duration) {
        *self.jobs() = None;
        let Some(thread) = self.0.thread.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
        let since = std::time::Instant::now();
        while !thread.is_finished() && since.elapsed() < longest {
            std::thread::sleep(Duration::from_millis(2));
        }
        if thread.is_finished() {
            let _ = thread.join();
        }
    }
}

/// A question's answer.
pub type Asked = Pending<Answer>;

/// An answer on its way. Dropping it cancels the request.
pub struct Pending<T> {
    rx: Receiver<Result<T, String>>,
    stop: Stop,
    about: About,
    models: Models,
    over: bool,
}

impl<T> Pending<T> {
    /// The answer, once: a result, or the sentence that says why there is none.
    pub fn poll(&mut self) -> Option<Result<T, String>> {
        if self.over {
            return None;
        }
        let answer = match self.rx.try_recv() {
            Ok(a) => a,
            Err(TryRecvError::Disconnected) => Err(self.about.sentence("the reader stopped unexpectedly.", &self.stop)),
            Err(TryRecvError::Empty) if self.stop.step_time().is_some_and(|t| t > self.stop.limit() + GRACE.min(self.stop.limit())) => {
                *self.models.jobs() = None;
                Err(self.about.late(self.stop.limit().as_secs_f64()))
            }
            Err(TryRecvError::Empty) => return None,
        };
        self.over = true;
        Some(answer)
    }

    /// Wait for the answer (for a test, or a program without a window).
    pub fn wait(mut self) -> Result<T, String> {
        loop {
            if let Some(a) = self.poll() {
                return a;
            }
            plottracer_core::given_up::check();
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    pub fn cancel(&self) {
        self.stop.cancel();
    }
}

impl<T> Drop for Pending<T> {
    fn drop(&mut self) {
        if !self.over {
            self.stop.cancel();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Picture;

    fn models(limit_ms: u64) -> Models {
        Models::with_limit(ModelDirs::under(std::path::Path::new("/nowhere")), None, Duration::from_millis(limit_ms))
    }

    #[test]
    fn closing_waits_for_the_thread_and_no_longer_than_told() {
        let m = models(5000);
        let done = Arc::new(Mutex::new(false));
        let d = done.clone();
        let _asked = m.ask(About::Text, move |_, _| { std::thread::sleep(Duration::from_millis(100)); *d.lock().unwrap() = true; Ok(()) }, || {});
        m.close(Duration::from_secs(5));
        assert!(*done.lock().unwrap());
        let _asked = m.ask(About::Text, |_, _| { std::thread::sleep(Duration::from_secs(2)); Ok(()) }, || {});
        let t = std::time::Instant::now();
        m.close(Duration::from_millis(20));
        assert!(t.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn without_its_files_every_request_is_a_said_refusal() {
        let m = models(5000);
        let white = vec![255u8; 40 * 40 * 4];
        let px = white.clone();
        let e = m.ask(About::Axes, move |r, s| r.detect_elements(&Picture::new(&px, 40, 40).unwrap(), s), || {}).wait().unwrap_err();
        assert!(e.starts_with("Could not find the chart's axes: the model file detector.onnx is missing"), "{e}");
        let e = m.ask(About::GraphType, move |r, s| r.suggest_type(&Picture::new(&white, 40, 40).unwrap(), s), || {}).wait().unwrap_err();
        assert!(e.starts_with("Could not read the graph type: the model file own.onnx is missing"), "{e}");
    }

    /// The axes and the legend are looked for on one picture: the detector looks once, and what it saw is told at once,
    /// other work waiting or not. Another picture is looked at afresh.
    #[test]
    fn a_picture_the_detector_has_seen_is_not_looked_at_again() {
        let m = Models::new(ModelDirs::find(), None);
        let read = |name: &str| image::open(format!("{}/../../../samples/{name}.png", env!("CARGO_MANIFEST_DIR"))).unwrap().to_rgba8();
        let put = |img: &image::RgbaImage| m.put(Question::Elements, Arc::new(img.as_raw().clone()), (img.width() as usize, img.height() as usize), || {});
        let (bars, lines) = (read("bar-grouped-viability"), read("xy-multiseries-modulus"));
        let first = put(&bars).wait().unwrap();
        let busy = m.ask(About::Text, |_, _| { std::thread::sleep(Duration::from_secs(1)); Ok(()) }, || {});
        assert_eq!(put(&bars).poll(), Some(Ok(first.clone())), "known, and not behind the work before it");
        busy.wait().unwrap();
        let other = put(&lines).wait().unwrap();
        assert_ne!(other, first);
        let mut touched = lines.clone();
        touched.put_pixel(0, 0, image::Rgba([1, 2, 3, 255]));
        assert_eq!(put(&touched).poll(), None, "one pixel changed is another picture");
    }

    #[test]
    fn a_step_that_cannot_be_stopped_is_answered_for_and_the_next_request_runs() {
        let m = models(50);
        let hang = m.ask(About::Text, |_, s| s.step(None, || { std::thread::sleep(Duration::from_secs(2)); Ok(1) }), || {});
        let e = hang.wait().unwrap_err();
        assert!(e.contains("so it was stopped"), "{e}");
        let t = std::time::Instant::now();
        assert_eq!(m.ask(About::Text, |_, _| Ok(2), || {}).wait(), Ok(2));
        assert!(t.elapsed() < Duration::from_secs(1), "a fresh thread answers");
    }

    #[test]
    fn a_dropped_request_is_cancelled_before_it_runs() {
        let m = models(5000);
        let first = m.ask(About::Text, |_, _| { std::thread::sleep(Duration::from_millis(50)); Ok(()) }, || {});
        let ran = Arc::new(Mutex::new(false));
        let r = ran.clone();
        drop(m.ask(About::Text, move |_, _| { *r.lock().unwrap() = true; Ok(()) }, || {}));
        first.wait().unwrap();
        m.ask(About::Text, |_, _| Ok(()), || {}).wait().unwrap();
        assert!(!*ran.lock().unwrap());
    }

    #[test]
    fn a_fault_in_one_request_leaves_the_next_one_answered() {
        let m = models(5000);
        let e = m.ask(About::Text, |_, _| -> Result<(), String> { panic!("a fault") }, || {}).wait().unwrap_err();
        assert!(e.contains("stopped unexpectedly"), "{e}");
        assert_eq!(m.ask(About::Text, |_, _| Ok(3), || {}).wait(), Ok(3));
    }
}
