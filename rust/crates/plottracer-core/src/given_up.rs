//! Work that nobody waits for any more ends. A reader of a figure can run for minutes; whoever gives it up raises its
//! flag, and the reader's long loops look at it.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

thread_local! {
    static FLAG: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

/// What a thread that was given up ends with.
pub struct GivenUp;

/// From here on, this thread's work ends when `flag` is raised.
pub fn watch(flag: Arc<AtomicBool>) {
    FLAG.set(Some(flag));
}

/// End this thread's work if nobody waits for it. It unwinds, so what it holds is given back; it is no fault, and
/// nothing is said of it.
#[inline]
pub fn check() {
    if FLAG.with_borrow(|f| f.as_ref().is_some_and(|f| f.load(Ordering::Relaxed))) {
        std::panic::resume_unwind(Box::new(GivenUp));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_read_ends_when_it_is_given_up() {
        let flag = Arc::new(AtomicBool::new(false));
        let seen = flag.clone();
        let work = std::thread::spawn(move || {
            watch(seen);
            // far longer than any test waits
            let pts: Vec<[f64; 2]> = (0..4000).map(|i| [i as f64, 0.0]).collect();
            loop {
                crate::algorithms::find_lines::geom::nearest_distances(&pts, &pts);
            }
        });
        flag.store(true, Ordering::Relaxed);
        assert!(work.join().unwrap_err().is::<GivenUp>());
    }

    #[test]
    fn work_that_is_waited_for_goes_on() {
        check();
        watch(Arc::new(AtomicBool::new(false)));
        check();
    }
}
