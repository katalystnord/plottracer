//! Files dropped on the window under Wayland, which winit 0.30 does not report. egui's clipboard library, changed in
//! `vendor/smithay-clipboard`, tells of them; here they become egui's own hovered and dropped files. Under X11 that
//! library never starts, winit reports drops itself, and nothing here ever hears of one.

use smithay_clipboard::Drag;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

const NOT_A_FILE_HERE: &str = "Can't open what was dropped - only files on this computer can be dropped here.";
const NOT_READ: &str = "Can't open what was dropped - the other program did not hand over the file.";

/// What came since the last frame.
#[derive(Default)]
struct Waiting {
    over: bool,
    files: Vec<PathBuf>,
    error: Option<&'static str>,
}

impl Waiting {
    fn take_in(&mut self, what: Drag) {
        self.over = what == Drag::Over;
        match what {
            Drag::Over | Drag::Left => {}
            Drag::Unread => self.error = Some(NOT_READ),
            Drag::Dropped(list) => {
                self.files = local_files(&list, &this_computer());
                self.error = self.files.is_empty().then_some(NOT_A_FILE_HERE);
            }
        }
    }
}

#[derive(Default)]
pub struct WaylandDrops(Arc<Mutex<Waiting>>);

impl WaylandDrops {
    pub fn listen(ctx: &egui::Context) -> Self {
        let drops = WaylandDrops::default();
        let (waiting, ctx) = (drops.0.clone(), ctx.clone());
        smithay_clipboard::on_drag(move |what| {
            waiting.lock().unwrap_or_else(PoisonError::into_inner).take_in(what);
            ctx.request_repaint();
        });
        drops
    }

    /// Put what came into the frame's input, where winit's drops are on the other systems. Gives what to say when a
    /// drop held nothing to open.
    pub(crate) fn hand_over(&self, input: &mut egui::RawInput) -> Option<String> {
        let mut waiting = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if waiting.over {
            input.hovered_files.push(egui::HoveredFile::default());
        }
        input.dropped_files.extend(waiting.files.drain(..).map(|p| Arc::new(Dropped(p)) as egui::DroppedFileHandle));
        waiting.error.take().map(str::to_owned)
    }
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

fn this_computer() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default().trim().to_owned()
}

/// The files of a `text/uri-list` (RFC 2483) that are on this computer. A line that is anything else is passed over.
fn local_files(list: &[u8], this_computer: &str) -> Vec<PathBuf> {
    // GTK ends the list with a NUL
    let list = list.strip_suffix(b"\0").unwrap_or(list);
    list.split(|b| *b == b'\n').filter_map(|l| local_file(l.strip_suffix(b"\r").unwrap_or(l), this_computer)).collect()
}

fn local_file(uri: &[u8], this_computer: &str) -> Option<PathBuf> {
    let (scheme, rest) = uri.split_at_checked(5)?;
    if !scheme.eq_ignore_ascii_case(b"file:") {
        return None;
    }
    // file:///path, file://host/path, or file:/path (RFC 8089)
    let path = match rest.strip_prefix(b"//") {
        Some(r) => {
            let (host, path) = r.split_at(r.iter().position(|b| *b == b'/')?);
            let here = host.is_empty() || host.eq_ignore_ascii_case(b"localhost") || (!this_computer.is_empty() && host.eq_ignore_ascii_case(this_computer.as_bytes()));
            here.then_some(path)?
        }
        None => rest,
    };
    let path = decoded(path)?;
    path.starts_with(b"/").then(|| PathBuf::from(OsString::from_vec(path)))
}

/// The bytes an address stands for. None when a `%` is not followed by two hexadecimal digits, and for what no file
/// name on this system can hold or no address may (a NUL, a bare `#`).
fn decoded(s: &[u8]) -> Option<Vec<u8>> {
    let digit = |b: Option<&u8>| (*b? as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(s.len());
    let mut rest = s;
    while let Some((&b, after)) = rest.split_first() {
        rest = after;
        let b = match b {
            b'%' => {
                let byte = digit(rest.first())? << 4 | digit(rest.get(1))?;
                rest = &rest[2..];
                byte
            }
            b'#' => return None,
            b => b,
        };
        if b == 0 {
            return None;
        }
        out.push(b);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(list: &str) -> Vec<PathBuf> {
        local_files(list.as_bytes(), "brick")
    }

    #[test]
    fn a_list_of_files_is_read_in_its_order() {
        assert_eq!(files("# from a file manager\r\nfile:///a/one.png\r\nfile:///a/two.pdf\r\n"), [Path::new("/a/one.png"), Path::new("/a/two.pdf")]);
        assert_eq!(files("file:///a/one.png\nfile:///b"), [Path::new("/a/one.png"), Path::new("/b")]);
        assert_eq!(files("file:///a/one.png\0"), [Path::new("/a/one.png")], "GTK's NUL at the end");
    }

    #[test]
    fn a_name_is_decoded_byte_by_byte() {
        assert_eq!(files("file:///m%C3%A4tt%20v%c3%a4rde%25%23.png"), [Path::new("/m\u{e4}tt v\u{e4}rde%#.png")]);
        let raw = local_files(b"file:///%ff.png", "brick");
        assert_eq!(raw, [PathBuf::from(OsString::from_vec(b"/\xff.png".to_vec()))], "a name need not be UTF-8");
    }

    #[test]
    fn an_address_that_is_not_right_is_no_file() {
        for bad in ["file:///a%2", "file:///a%", "file:///a%zz.png", "file:///a%+1", "file:///a%00b", "file:///a\0b", "file:///a#b", "file://", "file:", "file:a", "/a/one.png", "", "file://brick"] {
            assert_eq!(files(bad), Vec::<PathBuf>::new(), "{bad:?}");
        }
    }

    #[test]
    fn only_files_on_this_computer() {
        for here in ["file:///a", "file:/a", "file://localhost/a", "FILE://LocalHost/a", "file://brick/a"] {
            assert_eq!(files(here), [Path::new("/a")], "{here}");
        }
        for elsewhere in ["file://beast/a", "https://localhost/a", "smb://brick/a", "file://brick.example/a"] {
            assert_eq!(files(elsewhere), Vec::<PathBuf>::new(), "{elsewhere}");
        }
        assert_eq!(local_files(b"file://x/a", ""), Vec::<PathBuf>::new());
    }

    #[test]
    fn a_drag_becomes_eguis_hovered_and_dropped_files() {
        let drops = WaylandDrops::default();
        let frame = |what: Option<Drag>| {
            if let Some(w) = what {
                drops.0.lock().unwrap().take_in(w);
            }
            let mut input = egui::RawInput::default();
            let error = drops.hand_over(&mut input);
            (input.hovered_files.len(), input.dropped_files.iter().map(|f| f.path().to_path_buf()).collect::<Vec<_>>(), error)
        };
        assert_eq!(frame(Some(Drag::Over)), (1, vec![], None));
        assert_eq!(frame(None), (1, vec![], None), "for as long as it is held there");
        assert_eq!(frame(Some(Drag::Left)), (0, vec![], None));
        frame(Some(Drag::Over));
        assert_eq!(frame(Some(Drag::Dropped(b"file:///a.png\r\n".to_vec()))), (0, vec!["/a.png".into()], None));
        assert_eq!(frame(None), (0, vec![], None), "opened once");
        assert_eq!(frame(Some(Drag::Dropped(b"https://a.example/b.png".to_vec()))), (0, vec![], Some(NOT_A_FILE_HERE.into())));
        assert_eq!(frame(Some(Drag::Unread)), (0, vec![], Some(NOT_READ.into())));
        assert_eq!(frame(None), (0, vec![], None), "said once");
    }
}
