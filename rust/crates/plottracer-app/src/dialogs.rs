//! The system's file dialogs, and work off the drawing thread. A dialog is made on the thread that draws (macOS asks
//! for that) and waited for on another, so the window goes on drawing under it.

use std::future::Future;
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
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

/// A browser's question can only be waited for on the thread that draws.
#[cfg(not(target_arch = "wasm32"))]
type Question = std::pin::Pin<Box<dyn Future<Output = Option<rfd::FileHandle>> + Send>>;
#[cfg(target_arch = "wasm32")]
type Question = std::pin::Pin<Box<dyn Future<Output = Option<PathBuf>>>>;

/// A dialog that has been put up; `wait` gives the path, or None when it was closed without one.
pub enum Asked {
    Answer(Option<PathBuf>),
    Dialog(Question),
}

impl Dialogs {
    /// From now on no dialog is shown: each takes the next answer (None: canceled).
    pub fn answer_with(&mut self, path: Option<PathBuf>) {
        self.scripted = true;
        self.answers.push_back(path);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn dialog(filters: &[Filter], window: &eframe::Frame) -> rfd::AsyncFileDialog {
        filters.iter().fold(rfd::AsyncFileDialog::new().set_parent(window), |d, (name, ext)| d.add_filter(*name, ext))
    }

    pub fn open_file(&mut self, filters: &[Filter], window: &eframe::Frame) -> Asked {
        if self.scripted {
            return Asked::Answer(self.answers.pop_front().flatten());
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = window;
            // "All Files" is always offered beside the kinds: a browser has one list, so it goes without
            let all = filters.iter().flat_map(|(_, ext)| ext).filter(|e| **e != "*").map(|e| e.to_string()).collect();
            Asked::Dialog(Box::pin(crate::web::pick(all)))
        }
        #[cfg(not(target_arch = "wasm32"))]
        Asked::Dialog(Box::pin(Self::dialog(filters, window).pick_file()))
    }

    pub fn pick_folder(&mut self, title: &str, window: &eframe::Frame) -> Asked {
        if self.scripted {
            return Asked::Answer(self.answers.pop_front().flatten());
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (title, window);
            Asked::Answer(None)
        }
        #[cfg(not(target_arch = "wasm32"))]
        Asked::Dialog(Box::pin(Self::dialog(&[], window).set_title(title).pick_folder()))
    }

    pub fn save_file(&mut self, name: &str, filters: &[Filter], window: &eframe::Frame) -> Asked {
        self.last_offered = Some(name.to_string());
        if self.scripted {
            return Asked::Answer(self.answers.pop_front().flatten());
        }
        // a download goes where the browser puts it
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (filters, window);
            Asked::Answer(Some(PathBuf::from("/download").join(name.replace('/', "_"))))
        }
        #[cfg(not(target_arch = "wasm32"))]
        Asked::Dialog(Box::pin(Self::dialog(filters, window).set_file_name(name).save_file()))
    }
}

impl Asked {
    #[cfg(target_arch = "wasm32")]
    pub async fn answer(self) -> Option<PathBuf> {
        match self {
            Asked::Answer(p) => p,
            Asked::Dialog(d) => d.await,
        }
    }

    /// Wait for the person: never on the thread that draws.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn wait(self) -> Option<PathBuf> {
        match self {
            Asked::Answer(p) => p,
            Asked::Dialog(d) => wait_for(d).map(|h| h.path().to_path_buf()),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct Unpark(std::thread::Thread);

#[cfg(not(target_arch = "wasm32"))]
impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

#[cfg(not(target_arch = "wasm32"))]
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

/// A larger file is not read: it would take the memory the open document lives in.
#[cfg(not(target_arch = "wasm32"))]
const MAX_FILE: u64 = 1 << 30;

#[cfg(target_arch = "wasm32")]
pub use crate::web::{download as write_whole, take as read_whole};

/// A file's bytes. Only a file has them: a pipe or a device would be read for ever.
#[cfg(not(target_arch = "wasm32"))]
pub fn read_whole(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    use std::io::{Error, Read};
    if !std::fs::metadata(path)?.is_file() {
        return Err(Error::other("it is not a file"));
    }
    let mut out = Vec::new();
    std::fs::File::open(path)?.take(MAX_FILE + 1).read_to_end(&mut out)?;
    if out.len() as u64 > MAX_FILE {
        return Err(Error::other("it is larger than 1 GB"));
    }
    Ok(out)
}

/// Write a file so that it is either the old one or the whole new one, never half of it: into a file beside it, then
/// renamed over it. Where the folder takes no new file but the file itself can be written, it is written in place.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_whole(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::{ErrorKind, Write};
    // a link is followed, so that the file it names is the one replaced
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    // a file that may not be written is not replaced either
    if target.is_file() {
        std::fs::OpenOptions::new().write(true).open(&target)?;
    }
    let mut beside = target.clone();
    let mut made = Err(ErrorKind::AlreadyExists.into());
    for n in 0..100 {
        beside.set_file_name(format!(".plottracer-{}-{n}.part", std::process::id()));
        made = std::fs::OpenOptions::new().write(true).create_new(true).open(&beside);
        if !matches!(&made, Err(e) if e.kind() == ErrorKind::AlreadyExists) {
            break;
        }
    }
    let mut f = match made {
        Ok(f) => f,
        Err(e) if matches!(e.kind(), ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem) && target.is_file() => return write_in_place(&target, bytes),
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

/// Write over a file. The room for it is taken first, so that a full disk is met while the old file is still whole.
#[cfg(not(target_arch = "wasm32"))]
fn write_in_place(target: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::{Seek, SeekFrom, Write};
    let mut f = std::fs::OpenOptions::new().write(true).open(target)?;
    let old = f.metadata()?.len();
    let more = (bytes.len() as u64).saturating_sub(old);
    let room = f.seek(SeekFrom::End(0)).and_then(|_| std::io::copy(&mut std::io::Read::take(std::io::repeat(0), more), &mut f)).and_then(|_| f.sync_all());
    if let Err(e) = room {
        let _ = f.set_len(old);
        return Err(e);
    }
    f.seek(SeekFrom::Start(0))?;
    f.write_all(bytes)?;
    f.set_len(bytes.len() as u64)?;
    f.sync_all()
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
    fn may(p: &std::path::Path, mode: u32) {
        std::fs::set_permissions(p, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
    }

    /// A small disk in memory of its own is more than a test may ask for: a limit on how long a file may get fails a
    /// write in the same place a full disk does. It holds for the whole program, so the writing is one of its own.
    #[cfg(target_os = "linux")]
    fn with_room_for(blocks: usize, folder: &std::path::Path) -> std::process::Output {
        let me = std::env::current_exe().unwrap();
        let run = format!("trap '' XFSZ; ulimit -f {blocks}; exec \"$0\" --exact dialogs::tests::writes_when_told --nocapture");
        std::process::Command::new("bash").args(["-c", &run]).arg(me).env("WRITE_IN", folder).output().unwrap()
    }

    /// Only for `with_room_for`.
    #[test]
    fn writes_when_told() {
        let Some(d) = std::env::var_os("WRITE_IN") else { return };
        assert!(write_whole(&PathBuf::from(d).join("project.zip"), &vec![b'n'; 100_000]).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_full_disk_leaves_the_old_file_whole() {
        let d = folder("full");
        let f = d.join("project.zip");
        std::fs::write(&f, "old work".repeat(1000)).unwrap();
        for mode in [0o755, 0o555] {
            may(&d, mode);
            let out = with_room_for(20, &d);
            may(&d, 0o755);
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
            assert_eq!(std::fs::read_to_string(&f).unwrap(), "old work".repeat(1000), "folder {mode:o}");
            assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        }
        std::fs::remove_dir_all(d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn what_may_not_be_written_is_not() {
        let d = folder("locked");
        let f = d.join("project.zip");
        std::fs::write(&f, b"kept").unwrap();
        may(&f, 0o444);
        assert_eq!(write_whole(&f, b"new").unwrap_err().kind(), std::io::ErrorKind::PermissionDenied);
        assert_eq!(std::fs::read(&f).unwrap(), b"kept");
        may(&f, 0o644);
        // a folder that takes no new file: the old one is written over, shorter or longer
        may(&d, 0o555);
        for new in ["n", "a longer one"] {
            write_whole(&f, new.as_bytes()).unwrap();
            assert_eq!(std::fs::read(&f).unwrap(), new.as_bytes());
        }
        assert!(write_whole(&d.join("other.zip"), b"x").is_err());
        may(&d, 0o755);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn the_file_beside_is_a_new_one() {
        let d = folder("beside");
        std::fs::write(d.join("mine.txt"), b"mine").unwrap();
        std::os::unix::fs::symlink(d.join("mine.txt"), d.join(format!(".plottracer-{}-0.part", std::process::id()))).unwrap();
        write_whole(&d.join("project.zip"), b"new").unwrap();
        assert_eq!(std::fs::read(d.join("mine.txt")).unwrap(), b"mine", "a link in its place is not written through");
        assert_eq!(std::fs::read(d.join("project.zip")).unwrap(), b"new");
        // a name as long as a name can be
        write_whole(&d.join("x".repeat(255)), b"long").unwrap();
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
