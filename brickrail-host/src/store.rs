//! The layout store on disk: a folder with, for each named layout, its saved
//! copy, its working copy while it has unsaved changes, and its persistent
//! state. See "The layout store" in `docs/design/architecture.md`.

use std::io;
use std::path::{Path, PathBuf};

const SAVED: &str = "saved.json";
const WORKING: &str = "working.json";
const STATE: &str = "state.json";
/// The file that names the layout that was open last.
const LAST_OPEN: &str = "last-open.txt";

/// A layout as the store holds it, each document in its stored form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredLayout {
    /// The working copy where there is one, else the saved copy.
    pub layout: String,
    /// Whether a working copy differs from the saved copy.
    pub has_unsaved_changes: bool,
    /// Persistent state, if any was recorded.
    pub state: Option<String>,
}

#[derive(Clone, Debug)]
pub struct LayoutStore {
    dir: PathBuf,
}

impl LayoutStore {
    /// The store in `dir`, which is made if it is not there.
    pub fn open(dir: PathBuf) -> io::Result<LayoutStore> {
        std::fs::create_dir_all(&dir)?;
        Ok(LayoutStore { dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The names of the layouts, in order.
    pub fn names(&self) -> io::Result<Vec<String>> {
        let suffix = format!(".{SAVED}");
        let mut names = vec![];
        for entry in std::fs::read_dir(&self.dir)? {
            let file_name = entry?.file_name();
            let layout_name = file_name
                .to_str()
                .and_then(|file_name| file_name.strip_suffix(&suffix))
                .and_then(layout_name_of_file_stem);
            names.extend(layout_name);
        }
        names.sort_by_key(|name| (name.to_lowercase(), name.clone()));
        Ok(names)
    }

    pub fn has(&self, name: &str) -> bool {
        self.path(name, SAVED).exists()
    }

    pub fn read(&self, name: &str) -> io::Result<Option<StoredLayout>> {
        let Some(saved) = read_if_there(&self.path(name, SAVED))? else {
            return Ok(None);
        };
        let working = read_if_there(&self.path(name, WORKING))?;
        Ok(Some(StoredLayout {
            has_unsaved_changes: working.as_ref().is_some_and(|working| *working != saved),
            layout: working.unwrap_or(saved),
            state: read_if_there(&self.path(name, STATE))?,
        }))
    }

    /// Adds a layout whose saved copy is `layout`.
    pub fn create(&self, name: &str, layout: &str) -> io::Result<()> {
        write_whole(&self.path(name, SAVED), layout)
    }

    /// Keeps `layout` as the working copy: the layout has unsaved changes.
    pub fn write_working(&self, name: &str, layout: &str) -> io::Result<()> {
        write_whole(&self.path(name, WORKING), layout)
    }

    /// Discards the working copy: the layout is as it was last saved.
    pub fn drop_working(&self, name: &str) -> io::Result<()> {
        remove_if_there(&self.path(name, WORKING))
    }

    /// Makes `layout` the saved copy.
    pub fn save(&self, name: &str, layout: &str) -> io::Result<()> {
        write_whole(&self.path(name, SAVED), layout)?;
        self.drop_working(name)
    }

    pub fn write_state(&self, name: &str, state: &str) -> io::Result<()> {
        write_whole(&self.path(name, STATE), state)
    }

    pub fn rename(&self, name: &str, to: &str) -> io::Result<()> {
        for part in [WORKING, STATE, SAVED] {
            let from = self.path(name, part);
            if from.exists() {
                std::fs::rename(from, self.path(to, part))?;
            }
        }
        if self.last_open()?.as_deref() == Some(name) {
            self.set_last_open(to)?;
        }
        Ok(())
    }

    pub fn remove(&self, name: &str) -> io::Result<()> {
        for part in [SAVED, WORKING, STATE] {
            remove_if_there(&self.path(name, part))?;
        }
        Ok(())
    }

    /// The layout that was open last, to open again.
    pub fn last_open(&self) -> io::Result<Option<String>> {
        read_if_there(&self.dir.join(LAST_OPEN))
    }

    pub fn set_last_open(&self, name: &str) -> io::Result<()> {
        write_whole(&self.dir.join(LAST_OPEN), name)
    }

    /// `wanted`, or `wanted` with the first number that makes it a new name.
    pub fn free_name(&self, wanted: &str) -> String {
        if !self.has(wanted) {
            return wanted.to_string();
        }
        (2..)
            .map(|n| format!("{wanted} {n}"))
            .find(|name| !self.has(name))
            .expect("some number is free")
    }

    fn path(&self, name: &str, part: &str) -> PathBuf {
        self.dir
            .join(format!("{}.{part}", file_stem_of_layout_name(name)))
    }
}

/// A layout name as part of a file name: letters, digits, spaces, `-` and
/// `_` as they are, every other byte as `%` and two hex digits. Names that
/// differ only in case get different stems, so that they are different
/// files on every file system.
fn file_stem_of_layout_name(name: &str) -> String {
    let mut stem = String::new();
    for byte in name.bytes() {
        let kept = byte.is_ascii_lowercase()
            || byte.is_ascii_digit()
            || matches!(byte, b' ' | b'-' | b'_');
        if kept {
            stem.push(byte as char);
        } else {
            stem.push_str(&format!("%{byte:02x}"));
        }
    }
    stem
}

fn layout_name_of_file_stem(stem: &str) -> Option<String> {
    let mut bytes = vec![];
    let mut rest = stem.as_bytes();
    while let [first, tail @ ..] = rest {
        if *first == b'%' {
            let hex = std::str::from_utf8(tail.get(..2)?).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            rest = &tail[2..];
        } else {
            bytes.push(*first);
            rest = tail;
        }
    }
    String::from_utf8(bytes).ok()
}

fn read_if_there(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn remove_if_there(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Writes a file so that a reader finds the old text or the new, never a
/// part of either.
fn write_whole(path: &Path, text: &str) -> io::Result<()> {
    let partial = path.with_extension("partial");
    std::fs::write(&partial, text)?;
    std::fs::rename(partial, path)
}
