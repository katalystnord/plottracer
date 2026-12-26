//! The folder agents may use (`ui/electron-mcp.cjs`), chosen in Settings. Nothing outside it is reachable, whichever way
//! the path is spelled: `..`, absolute, or a link inside the folder that leads out of it.

use crate::documents::IMAGE_EXTENSIONS;
use std::cmp::Ordering;
use std::ffi::OsStr;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

const NO_FOLDER: &str = "No folder is chosen for agents. Ask the user to choose one in PlotTracer \u{25b8} Settings \u{25b8} Agents.";

/// What the settings allow.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Allowed {
    pub folder: String,
    pub may_save: bool,
}

pub struct Figure {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Where a path really is. Windows' own long form of it is written the short way, so that two can be compared.
fn real_path(p: &Path) -> std::io::Result<PathBuf> {
    let r = std::fs::canonicalize(p)?;
    let short = r.to_str().and_then(|s| s.strip_prefix(r"\\?\")).filter(|s| s.as_bytes().get(1) == Some(&b':')).map(PathBuf::from);
    Ok(short.unwrap_or(r))
}

fn chosen(folder: &str) -> Result<PathBuf, String> {
    if folder.trim().is_empty() {
        return Err(NO_FOLDER.into());
    }
    real_path(Path::new(folder))
        .ok()
        .filter(|r| r.is_dir())
        .ok_or_else(|| format!("The folder chosen for agents ({folder}) cannot be read. Ask the user to choose it again in PlotTracer \u{25b8} Settings \u{25b8} Agents."))
}

fn inside(real: &Path, target: &Path) -> bool {
    target != real && target.starts_with(real)
}

/// `asked` against the folder, `..` taken away by the letter.
fn spelled_out(real: &Path, asked: &str) -> PathBuf {
    let mut out = PathBuf::new();
    for c in real.join(asked).components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// A path the agent gave. An existing file is judged by where it REALLY is, so a link cannot lead out; a file still to
/// be written is judged by its folder.
pub fn resolve(folder: &str, asked: &str) -> Result<PathBuf, String> {
    let root = chosen(folder)?;
    if asked.trim().is_empty() {
        return Err(format!("Give a file name inside the folder agents may use ({folder})."));
    }
    let outside = || format!("\"{asked}\" is outside the folder agents may use ({folder}).");
    let target = spelled_out(&root, asked);
    if !inside(&root, &target) {
        return Err(outside());
    }
    let real = match real_path(&target) {
        Ok(r) => r,
        Err(_) => match (target.parent().map(real_path), target.file_name()) {
            (Some(Ok(dir)), Some(name)) => dir.join(name),
            _ => return Ok(target),
        },
    };
    if inside(&root, &real) { Ok(real) } else { Err(outside()) }
}

fn is_figure(name: &OsStr) -> bool {
    let ext = Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    IMAGE_EXTENSIONS.contains(&ext.as_str())
}

/// Names in the order a person reads them: signs, then digits, then letters, capital or not.
fn by_name(a: &str, b: &str) -> Ordering {
    let key = |s: &str| s.chars().flat_map(char::to_lowercase).map(|c| (if c.is_alphabetic() { 2 } else { u8::from(c.is_numeric()) }, c)).collect::<Vec<_>>();
    // the small letter first, as today's app sorts them
    key(a).cmp(&key(b)).then_with(|| b.cmp(a))
}

pub fn list(folder: &str) -> Result<String, String> {
    let root = chosen(folder)?;
    let mut found = Vec::new();
    walk(&root, &root, 0, &mut found);
    if found.is_empty() {
        return Ok(format!("The folder agents may use ({folder}) holds no figures ({}).", IMAGE_EXTENSIONS.join(", ")));
    }
    let lines: Vec<String> = found.iter().map(|n| format!("  {n}")).collect();
    Ok(format!("Figures in the folder agents may use ({folder}):\n{}", lines.join("\n")))
}

fn walk(root: &Path, dir: &Path, depth: usize, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), e)).collect();
    entries.sort_by(|a, b| by_name(&a.0, &b.0));
    for (name, e) in entries {
        // a link is neither a file nor a folder here
        let Ok(kind) = e.file_type() else { continue };
        if name.starts_with('.') {
            continue;
        }
        if kind.is_dir() && depth < 2 {
            walk(root, &e.path(), depth + 1, found);
        } else if kind.is_file() && is_figure(&e.file_name()) {
            found.push(e.path().strip_prefix(root).unwrap_or(&e.path()).display().to_string());
        }
    }
}

pub fn read_figure(folder: &str, asked: &str) -> Result<Figure, String> {
    let path = resolve(folder, asked)?;
    let name = path.file_name().unwrap_or_default();
    if !is_figure(name) {
        return Err(format!("\"{asked}\" is not a figure PlotTracer opens ({}).", IMAGE_EXTENSIONS.join(", ")));
    }
    let unread = || format!("\"{asked}\" cannot be read; list_folder shows what is there.");
    // a pipe would be waited on for ever, and is no file
    let bytes = crate::dialogs::read_whole(&path).map_err(|_| unread())?;
    Ok(Figure { name: name.to_string_lossy().into_owned(), bytes })
}

/// Write an export where agents may save; the path it went to. Never over a file, and never through a link.
pub fn save(allowed: &Allowed, name: &str, content: &str) -> Result<PathBuf, String> {
    if !allowed.may_save {
        return Err("The user has not let agents save. They can tick \"Agents may save into the folder\" in PlotTracer \u{25b8} Settings \u{25b8} Agents.".into());
    }
    let path = resolve(&allowed.folder, name)?;
    let exists = || format!("\"{name}\" already exists in the folder; PlotTracer never writes over a file. Pick another name.");
    if path.exists() {
        return Err(exists());
    }
    let wrote = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).and_then(|f| write_all(f, content.as_bytes()).inspect_err(|_| {
        // half an export is none, and its name would be taken
        let _ = std::fs::remove_file(&path);
    }));
    match wrote {
        Ok(()) => Ok(path),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(exists()),
        Err(e) => Err(format!("\"{name}\" could not be written: {e}")),
    }
}

fn write_all(mut f: std::fs::File, bytes: &[u8]) -> std::io::Result<()> {
    f.write_all(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder with figures in it, a file beside it, and it all gone afterwards.
    struct Place(PathBuf);
    impl Place {
        fn new(name: &str) -> Place {
            let d = std::env::temp_dir().join(format!("plottracer-agents-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(d.join("in/a/b/c")).unwrap();
            for f in ["in/fig.png", "in/B.PDF", "in/notes.txt", "in/.hidden.png", "in/a/x.tif", "in/a/b/y.svg", "in/a/b/c/deep.png", "secret.png"] {
                std::fs::write(d.join(f), f).unwrap();
            }
            Place(d)
        }
        fn folder(&self) -> String {
            self.0.join("in").display().to_string()
        }
    }
    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn it_lists_the_figures_two_folders_deep_and_nothing_else() {
        let p = Place::new("list");
        let f = p.folder();
        assert_eq!(list(&f).unwrap(), format!("Figures in the folder agents may use ({f}):\n  a/b/y.svg\n  a/x.tif\n  B.PDF\n  fig.png").replace('/', std::path::MAIN_SEPARATOR_STR).replace(&f.replace('/', std::path::MAIN_SEPARATOR_STR), &f));
        assert_eq!(list("").unwrap_err(), NO_FOLDER);
        assert!(list("/no/such/folder").unwrap_err().starts_with("The folder chosen for agents (/no/such/folder) cannot be read."));
    }

    #[test]
    fn nothing_outside_it_can_be_opened_or_written() {
        let p = Place::new("out");
        let f = p.folder();
        assert_eq!(read_figure(&f, "a/../fig.png").unwrap().bytes, b"in/fig.png");
        for asked in ["../secret.png", "a/../../secret.png", &p.0.join("secret.png").display().to_string(), "."] {
            assert_eq!(read_figure(&f, asked).err(), Some(format!("\"{asked}\" is outside the folder agents may use ({f}).")));
        }
        assert!(read_figure(&f, "notes.txt").err().unwrap().starts_with("\"notes.txt\" is not a figure PlotTracer opens (png, jpg,"));
        assert_eq!(read_figure(&f, "gone.png").err().unwrap(), "\"gone.png\" cannot be read; list_folder shows what is there.");
        let yes = Allowed { folder: f.clone(), may_save: true };
        assert!(save(&Allowed { may_save: false, ..yes.clone() }, "x.csv", "1").unwrap_err().starts_with("The user has not let agents save."));
        assert!(save(&yes, "../x.csv", "1").unwrap_err().contains("outside the folder"));
        let at = save(&yes, "x.csv", "1").unwrap();
        assert_eq!(std::fs::read_to_string(&at).unwrap(), "1");
        assert!(save(&yes, "x.csv", "2").unwrap_err().contains("never writes over a file"));
        assert_eq!(std::fs::read_to_string(at).unwrap(), "1");
    }

    /// Written by `a_full_disk_leaves_no_half_export`, in a program of its own.
    #[test]
    fn saves_when_told() {
        let Some(d) = std::env::var_os("SAVE_IN") else { return };
        let yes = Allowed { folder: d.to_string_lossy().into_owned(), may_save: true };
        assert!(save(&yes, "x.csv", &"1,2\n".repeat(50_000)).unwrap_err().starts_with("\"x.csv\" could not be written"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_full_disk_leaves_no_half_export() {
        let p = Place::new("full");
        // a limit on a file's size fails the write where a full disk does
        let run = "trap '' XFSZ; ulimit -f 20; exec \"$0\" --exact mcp::folder::tests::saves_when_told --nocapture";
        let out = std::process::Command::new("bash").args(["-c", run]).arg(std::env::current_exe().unwrap()).env("SAVE_IN", p.folder()).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
        assert!(!p.0.join("in/x.csv").exists(), "its name is taken by half of it");
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_or_an_endless_file_is_not_waited_for() {
        let p = Place::new("pipe");
        assert!(std::process::Command::new("mkfifo").arg(p.0.join("in/pipe.png")).status().unwrap().success());
        std::fs::File::create(p.0.join("in/huge.png")).unwrap().set_len(20 << 30).unwrap();
        for f in ["pipe.png", "huge.png"] {
            assert!(read_figure(&p.folder(), f).err().unwrap().contains("cannot be read"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_leads_nowhere_it_may_not_go() {
        use std::os::unix::fs::symlink;
        let p = Place::new("link");
        let f = p.folder();
        symlink(p.0.join("secret.png"), p.0.join("in/link.png")).unwrap();
        symlink(&p.0, p.0.join("in/up")).unwrap();
        symlink(p.0.join("not-there.csv"), p.0.join("in/new.csv")).unwrap();
        assert!(read_figure(&f, "link.png").err().unwrap().contains("outside the folder"));
        assert!(read_figure(&f, "up/secret.png").err().unwrap().contains("outside the folder"));
        assert!(!list(&f).unwrap().contains("link.png"));
        let yes = Allowed { folder: f, may_save: true };
        assert!(save(&yes, "up/new.csv", "1").unwrap_err().contains("outside the folder"));
        assert!(save(&yes, "new.csv", "1").is_err());
        assert!(!p.0.join("not-there.csv").exists());
    }
}
