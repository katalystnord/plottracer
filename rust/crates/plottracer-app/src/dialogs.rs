//! The system's file dialogs, and work off the drawing thread. A dialog is made on the thread that draws (macOS asks
//! for that) and waited for on another, so the window goes on drawing under it.

use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

pub type Filter = (&'static str, Vec<&'static str>);

/// What the dialogs answer. A test has no person at the screen: it puts the answer here beforehand.
#[derive(Default)]
pub struct Dialogs {
    answers: std::collections::VecDeque<Option<PathBuf>>,
    scripted: bool,
    /// What the last save dialog offered as a name.
    pub last_offered: Option<String>,
}

/// A dialog that has been put up; `wait` gives the path, or None when it was closed without one.
pub enum Asked {
    Answer(Option<PathBuf>),
    Dialog(std::pin::Pin<Box<dyn Future<Output = Option<rfd::FileHandle>> + Send>>),
}

impl Dialogs {
    /// From now on no dialog is shown: each takes the next answer (None: canceled).
    pub fn answer_with(&mut self, path: Option<PathBuf>) {
        self.scripted = true;
        self.answers.push_back(path);
    }

    fn dialog(filters: &[Filter], window: &eframe::Frame) -> rfd::AsyncFileDialog {
        filters.iter().fold(rfd::AsyncFileDialog::new().set_parent(window), |d, (name, ext)| d.add_filter(*name, ext))
    }

    pub fn open_file(&mut self, filters: &[Filter], window: &eframe::Frame) -> Asked {
        if self.scripted {
            return Asked::Answer(self.answers.pop_front().flatten());
        }
        Asked::Dialog(Box::pin(Self::dialog(filters, window).pick_file()))
    }

    pub fn pick_folder(&mut self, title: &str, window: &eframe::Frame) -> Asked {
        if self.scripted {
            return Asked::Answer(self.answers.pop_front().flatten());
        }
        Asked::Dialog(Box::pin(Self::dialog(&[], window).set_title(title).pick_folder()))
    }

    pub fn save_file(&mut self, name: &str, filters: &[Filter], window: &eframe::Frame) -> Asked {
        self.last_offered = Some(name.to_string());
        if self.scripted {
            return Asked::Answer(self.answers.pop_front().flatten());
        }
        Asked::Dialog(Box::pin(Self::dialog(filters, window).set_file_name(name).save_file()))
    }
}

impl Asked {
    /// Wait for the person: never on the thread that draws.
    pub fn wait(self) -> Option<PathBuf> {
        match self {
            Asked::Answer(p) => p,
            Asked::Dialog(d) => wait_for(d).map(|h| h.path().to_path_buf()),
        }
    }
}

struct Unpark(std::thread::Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

fn wait_for<T>(mut f: std::pin::Pin<Box<dyn Future<Output = T> + Send>>) -> T {
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    loop {
        match f.as_mut().poll(&mut cx) {
            Poll::Ready(v) => return v,
            Poll::Pending => std::thread::park(),
        }
    }
}

/// Write a file so that it is either the old one or the whole new one, never half of it: into a file beside it, then
/// renamed over it. Where the folder takes no new file but the file itself can be written, it is written in place.
pub fn write_whole(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    // a link is followed, so that the file it names is the one replaced
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let name = target.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let beside = target.with_file_name(format!(".{name}.{}.part", std::process::id()));
    let mut f = match std::fs::File::create(&beside) {
        Ok(f) => f,
        Err(_) if target.is_file() => return std::fs::write(&target, bytes),
        Err(e) => return Err(e),
    };
    let written = f.write_all(bytes).and_then(|()| f.sync_all());
    drop(f);
    let done = written.and_then(|()| {
        if let Ok(old) = std::fs::metadata(&target) {
            std::fs::set_permissions(&beside, old.permissions())?;
        }
        std::fs::rename(&beside, &target)
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("plottracer-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_file_is_replaced_whole_and_nothing_is_left_beside_it() {
        let d = folder("write");
        let f = d.join("project.zip");
        write_whole(&f, b"first").unwrap();
        write_whole(&f, b"second").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"second");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_failed_write_leaves_the_old_file_and_says_so() {
        let d = folder("refuse");
        assert!(write_whole(&d.join("no such folder/x.zip"), b"x").is_err());
        let taken = d.join("a-folder");
        std::fs::create_dir_all(taken.join("full")).unwrap();
        assert!(write_whole(&taken, b"x").is_err());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "no part file stays behind");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_link_keeps_being_a_link() {
        let d = folder("link");
        std::fs::write(d.join("real.zip"), b"old").unwrap();
        std::os::unix::fs::symlink(d.join("real.zip"), d.join("link.zip")).unwrap();
        write_whole(&d.join("link.zip"), b"new").unwrap();
        assert!(std::fs::symlink_metadata(d.join("link.zip")).unwrap().is_symlink());
        assert_eq!(std::fs::read(d.join("real.zip")).unwrap(), b"new");
        std::fs::remove_dir_all(d).unwrap();
    }
}
