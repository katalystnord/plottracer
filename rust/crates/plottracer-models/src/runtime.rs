//! Running a model: ONNX Runtime on the CPU, and the rule by which a GPU may take over (`ui/electron-ort.cjs`).
//!
//! The GPU is chosen by measuring, not by asking: a software adapter is far slower than the CPU on these models and
//! nothing says whether the adapter found is one. A model that may use the GPU starts on the CPU and answers there;
//! once that answer is out, the same input is run twice on the GPU, and the GPU is kept only if its second, warm run
//! clearly beats the CPU. A marker file stands while that trial runs: if a driver takes the program down with it, the
//! next start finds the marker and stays off the GPU.
//!
//! Without the `gpu` feature there is no GPU code in the program and every model stays on the CPU.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// A warm-up run slower than this many CPU runs cannot win, so there is no second run.
const WARMUP_LIMIT: f64 = 20.0;
/// The GPU must take less than this share of the CPU's time to be kept.
const GPU_MUST_BE: f64 = 0.8;

/// A small file that goes with a model.
pub(crate) fn file_text(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| e.to_string())
}

pub struct Output {
    pub name: String,
    pub dims: Vec<usize>,
    pub data: Vec<f32>,
}

/// One provider's session.
pub trait Run: Send {
    fn run(&mut self, dims: [usize; 4], input: Vec<f32>, stop: &Stop) -> Result<Vec<Output>, String>;
}

// ------------------------------------------------------------------------------------------------ stopping

pub const CANCELLED: &str = "cancelled";
pub const OUT_OF_TIME: &str = "out of time";

/// Stops the run in hand: when the request is given up, or when one step takes longer than `limit`.
#[derive(Clone)]
pub struct Stop(Arc<StopInner>);

struct StopInner {
    cancelled: AtomicBool,
    limit: Duration,
    /// The run in hand and when it (or the loading of a model) began.
    current: Mutex<Current>,
}

#[derive(Default)]
struct Current {
    since: Option<Instant>,
    options: Option<Arc<ort::session::RunOptions>>,
}

impl Stop {
    pub fn after(limit: Duration) -> Stop {
        Stop(Arc::new(StopInner { cancelled: AtomicBool::new(false), limit, current: Mutex::default() }))
    }

    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::SeqCst);
        self.halt();
    }

    pub fn cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::SeqCst)
    }

    pub fn limit(&self) -> Duration {
        self.0.limit
    }

    /// How long the step in hand has been going on.
    pub fn step_time(&self) -> Option<Duration> {
        self.current().since.map(|t| t.elapsed())
    }

    fn current(&self) -> std::sync::MutexGuard<'_, Current> {
        self.0.current.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn halt(&self) {
        if let Some(o) = &self.current().options {
            let _ = o.terminate();
        }
    }

    /// Do one step. The run it makes under `options` is ended when it goes past the limit.
    pub fn step<T>(&self, options: Option<Arc<ort::session::RunOptions>>, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        if self.cancelled() {
            return Err(CANCELLED.into());
        }
        *self.current() = Current { since: Some(Instant::now()), options };
        let late = AtomicBool::new(false);
        let (done, waiting) = std::sync::mpsc::channel::<()>();
        let out = std::thread::scope(|s| {
            let late = &late;
            s.spawn(move || {
                if waiting.recv_timeout(self.0.limit) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                    late.store(true, Ordering::SeqCst);
                    self.halt();
                }
            });
            let out = f();
            drop(done);
            out
        });
        *self.current() = Current::default();
        if self.cancelled() {
            return Err(CANCELLED.into());
        }
        match out {
            Err(_) if late.load(Ordering::SeqCst) => Err(OUT_OF_TIME.into()),
            out => out,
        }
    }
}

// ------------------------------------------------------------------------------------------------ ONNX Runtime

/// One environment per process: ONNX Runtime refuses a second.
fn environment() -> Result<ort::environment::Environment, String> {
    static ENV: OnceLock<Result<ort::environment::Environment, String>> = OnceLock::new();
    ENV.get_or_init(|| ort::init().with_telemetry(false).build().map_err(|e| e.to_string())).clone()
}

struct OrtSession {
    session: ort::session::Session,
    input: String,
    outputs: Vec<String>,
}

impl OrtSession {
    fn load(path: &Path, gpu: bool) -> Result<OrtSession, String> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if !path.is_file() {
            return Err(format!("the model file {name} is missing from {}", path.parent().unwrap_or(path).display()));
        }
        let say = |e: String| format!("the model file {name} could not be loaded ({e})");
        let mut builder = ort::session::Session::builder(&environment()?)
            .map_err(|e| say(e.to_string()))?
            .with_optimization_level(ort::session::builder::GraphOptimizationLevel::All)
            .map_err(|e| say(e.to_string()))?;
        if gpu {
            #[cfg(feature = "gpu")]
            {
                builder = builder.with_execution_providers([ort::ep::WebGPU::default().build().error_on_failure()]).map_err(|e| say(e.to_string()))?;
            }
            #[cfg(not(feature = "gpu"))]
            return Err("this build has no GPU support".into());
        } else {
            // working memory goes back after each run: kept for the next one it came to 500 MB, and saved no time
            // (measured 2026-12-23, examples/memory.rs)
            builder = builder.with_execution_providers([ort::ep::CPU::default().with_arena_allocator(false).build()]).map_err(|e| say(e.to_string()))?;
        }
        let session = builder.commit_from_file(path).map_err(|e| say(e.to_string()))?;
        let input = session.inputs().first().ok_or_else(|| say("it takes no input".into()))?.name().to_string();
        let outputs = session.outputs().iter().map(|o| o.name().to_string()).collect();
        Ok(OrtSession { session, input, outputs })
    }
}

impl Run for OrtSession {
    fn run(&mut self, dims: [usize; 4], input: Vec<f32>, stop: &Stop) -> Result<Vec<Output>, String> {
        let tensor = ort::value::Tensor::from_array((dims, input)).map_err(|e| e.to_string())?;
        let options = Arc::new(ort::session::RunOptions::new().map_err(|e| e.to_string())?);
        stop.step(Some(options.clone()), || {
            let out = self.session.run_with_options(ort::inputs![self.input.as_str() => tensor], &*options).map_err(|e| e.to_string())?;
            self.outputs
                .iter()
                .filter_map(|n| out.get(n).map(|v| (n, v)))
                .map(|(n, v)| {
                    let (shape, data) = v.try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
                    Ok(Output { name: n.clone(), dims: shape.iter().map(|&d| d.max(0) as usize).collect(), data: data.to_vec() })
                })
                .collect()
        })
    }
}

// ------------------------------------------------------------------------------------------------ the GPU trial

/// Where a model may run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Text reading stays here: its input shapes change from read to read, so a trial on one says nothing about the
    /// next.
    Cpu,
    /// On the GPU where the trial shows it is faster.
    Measured,
}

/// What every model of the program shares about the GPU.
#[derive(Clone)]
pub struct Gpu {
    off: Arc<AtomicBool>,
    marker: Option<PathBuf>,
}

impl Gpu {
    /// `state_dir` holds the trial's marker; without one, or without the `gpu` feature, the GPU is not tried.
    pub fn new(state_dir: Option<&Path>) -> Gpu {
        Gpu::given(cfg!(feature = "gpu") && std::env::var_os("PLOTTRACER_ORT").is_none_or(|v| v != "cpu"), state_dir)
    }

    fn given(on: bool, state_dir: Option<&Path>) -> Gpu {
        let marker = state_dir.map(|d| d.join("gpu-trial-running"));
        let died = marker.as_ref().is_none_or(|m| m.exists());
        Gpu { off: Arc::new(AtomicBool::new(!on || died)), marker }
    }

    fn is_off(&self) -> bool {
        self.off.load(Ordering::SeqCst)
    }
}

type MakeGpu = Box<dyn FnOnce() -> Result<Box<dyn Run>, String> + Send>;

/// A model that is loaded: it answers on the CPU until a trial shows the GPU is faster.
pub struct Model {
    current: Box<dyn Run>,
    on_gpu: bool,
    gpu: Gpu,
    /// Until the trial is over.
    make_gpu: Option<MakeGpu>,
    /// The first request's input and how long the CPU took, waiting for the trial.
    waiting: Option<([usize; 4], Vec<f32>, f64)>,
}

impl Model {
    pub fn load(path: &Path, place: Place, gpu: &Gpu, stop: &Stop) -> Result<Model, String> {
        let current = stop.step(None, || OrtSession::load(path, false))?;
        let path = path.to_path_buf();
        let make: MakeGpu = Box::new(move || Ok(Box::new(OrtSession::load(&path, true)?)));
        Ok(Model::over(Box::new(current), (place == Place::Measured && !gpu.is_off()).then_some(make), gpu))
    }

    fn over(cpu: Box<dyn Run>, make_gpu: Option<MakeGpu>, gpu: &Gpu) -> Model {
        Model { current: cpu, on_gpu: false, gpu: gpu.clone(), make_gpu, waiting: None }
    }

    pub fn on_gpu(&self) -> bool {
        self.on_gpu
    }

    pub fn run(&mut self, dims: [usize; 4], input: Vec<f32>, stop: &Stop) -> Result<Vec<Output>, String> {
        let keep = self.make_gpu.is_some().then(|| input.clone());
        let t = Instant::now();
        let out = self.current.run(dims, input, stop)?;
        if let Some(input) = keep {
            self.waiting = Some((dims, input, t.elapsed().as_secs_f64()));
        }
        Ok(out)
    }

    /// The trial, once an answer is out and nothing else is asked for.
    pub fn try_gpu(&mut self, limit: Duration) {
        let Some((dims, input, cpu_s)) = self.waiting.take() else { return };
        let Some(make) = self.make_gpu.take() else { return };
        if self.gpu.is_off() {
            return;
        }
        // the marker stands from before the driver is touched: creating the session can take the program down too
        if self.gpu.marker.as_ref().is_some_and(|m| std::fs::write(m, "").is_err()) {
            return;
        }
        // a driver that never answers must not hold this thread: the session is made on one of its own
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(make());
        });
        let stop = Stop::after(limit);
        let verdict = match rx.recv_timeout(limit) {
            Ok(Ok(mut gpu)) => {
                let mut timed = |input: Vec<f32>| {
                    let t = Instant::now();
                    gpu.run(dims, input, &stop).map(|_| t.elapsed().as_secs_f64())
                };
                timed(input.clone())
                    .and_then(|warm| if warm < WARMUP_LIMIT * cpu_s { timed(input).map(|t| t < GPU_MUST_BE * cpu_s) } else { Ok(false) })
                    .map(|keep| keep.then_some(gpu))
            }
            Ok(Err(e)) => Err(e),
            Err(_) => Err("the GPU did not answer".into()),
        };
        match verdict {
            Ok(Some(gpu)) => {
                self.current = gpu;
                self.on_gpu = true;
            }
            Ok(None) => {}
            Err(_) => self.gpu.off.store(true, Ordering::SeqCst),
        }
        if let Some(m) = &self.gpu.marker {
            let _ = std::fs::remove_file(m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in session that takes a set time: first (warm-up) run, then the others.
    struct Fake {
        by: &'static str,
        first: u64,
        then: u64,
        runs: usize,
    }

    impl Run for Fake {
        fn run(&mut self, _: [usize; 4], _: Vec<f32>, _: &Stop) -> Result<Vec<Output>, String> {
            std::thread::sleep(Duration::from_millis(if self.runs == 0 { self.first } else { self.then }));
            self.runs += 1;
            Ok(vec![Output { name: self.by.into(), dims: vec![], data: vec![] }])
        }
    }

    fn cpu(ms: u64) -> Box<dyn Run> {
        Box::new(Fake { by: "cpu", first: ms, then: ms, runs: 0 })
    }

    fn gpu(first: u64, then: u64) -> MakeGpu {
        Box::new(move || Ok(Box::new(Fake { by: "gpu", first, then, runs: 0 })))
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("plottracer-gpu-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn who(m: &mut Model) -> String {
        m.run([1; 4], vec![0.0], &Stop::after(Duration::from_secs(5))).unwrap()[0].name.clone()
    }

    fn after_trial(name: &str, cpu_ms: u64, make: MakeGpu, limit_ms: u64) -> (String, Gpu) {
        let d = dir(name);
        let g = Gpu::given(true, Some(&d));
        let mut m = Model::over(cpu(cpu_ms), Some(make), &g);
        assert_eq!(who(&mut m), "cpu", "the first request is answered on the CPU");
        m.try_gpu(Duration::from_millis(limit_ms));
        assert!(!d.join("gpu-trial-running").exists(), "a finished trial takes its marker away");
        (who(&mut m), g)
    }

    #[test]
    fn a_real_gpu_takes_over() {
        assert_eq!(after_trial("real", 60, gpu(200, 5), 2000).0, "gpu");
    }

    #[test]
    fn a_software_adapter_is_dropped() {
        assert_eq!(after_trial("software", 20, gpu(100, 60), 2000).0, "cpu");
    }

    #[test]
    fn a_gpu_only_a_little_faster_is_not_worth_it() {
        assert_eq!(after_trial("little", 50, gpu(60, 45), 2000).0, "cpu");
    }

    #[test]
    fn a_driver_that_never_answers_turns_the_gpu_off() {
        let never: MakeGpu = Box::new(|| {
            std::thread::sleep(Duration::from_secs(3));
            Err("late".into())
        });
        let (by, g) = after_trial("never", 5, never, 50);
        assert_eq!((by.as_str(), g.is_off()), ("cpu", true));
    }

    #[test]
    fn a_marker_left_behind_keeps_the_gpu_off() {
        let d = dir("died");
        std::fs::write(d.join("gpu-trial-running"), "").unwrap();
        assert!(Gpu::given(true, Some(&d)).is_off());
        assert!(Gpu::given(true, None).is_off(), "nowhere to put the marker");
    }

    #[test]
    fn a_step_past_its_limit_is_out_of_time_and_a_cancelled_one_is_cancelled() {
        let stop = Stop::after(Duration::from_millis(20));
        let slow = stop.step(None, || {
            std::thread::sleep(Duration::from_millis(60));
            Err::<(), _>("ended".into())
        });
        assert_eq!(slow, Err(OUT_OF_TIME.to_string()));
        stop.cancel();
        assert_eq!(stop.step(None, || Ok(())), Err(CANCELLED.to_string()));
    }

    #[test]
    fn a_missing_and_a_damaged_model_are_said() {
        let d = dir("models");
        let stop = Stop::after(Duration::from_secs(20));
        let g = Gpu::given(false, None);
        let e = Model::load(&d.join("det.onnx"), Place::Cpu, &g, &stop).err().unwrap();
        assert!(e.starts_with("the model file det.onnx is missing"), "{e}");
        std::fs::write(d.join("det.onnx"), b"not a model").unwrap();
        let e = Model::load(&d.join("det.onnx"), Place::Cpu, &g, &stop).err().unwrap();
        assert!(e.starts_with("the model file det.onnx could not be loaded"), "{e}");
    }
}
