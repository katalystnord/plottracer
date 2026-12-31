//! Work off the drawing thread. In a browser there is no other thread: the work is done between two frames, after one
//! that says it is under way has been drawn, and the page stands still meanwhile.

/// Start it. What it finds goes back through a channel of the caller's.
#[cfg(not(target_arch = "wasm32"))]
pub fn start(name: &str, work: impl FnOnce() + Send + 'static) -> Result<(), String> {
    // what it finds goes into the record of the reading it works for
    let record = plottracer_core::reading_record::current();
    let work = move || {
        plottracer_core::reading_record::follow(record);
        work()
    };
    std::thread::Builder::new().name(name.into()).spawn(work).map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(target_arch = "wasm32")]
pub fn start(_: &str, work: impl FnOnce() + Send + 'static) -> Result<(), String> {
    wasm_bindgen_futures::spawn_local(async move {
        crate::web::pause(40).await;
        work();
    });
    Ok(())
}
