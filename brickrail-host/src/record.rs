//! The record of the hubs a program was downloaded to, by hub name. See
//! "Hub programs" in `docs/design/hubs.md`.

use std::collections::BTreeSet;
use std::io;
use std::path::PathBuf;

/// The record, kept as a file with a hub name on each line.
#[derive(Debug)]
pub struct DownloadRecord {
    path: PathBuf,
    hubs: BTreeSet<String>,
}

impl DownloadRecord {
    /// Opens the record at `path`. A file that does not exist is an empty
    /// record.
    pub fn open(path: PathBuf) -> io::Result<DownloadRecord> {
        let hubs = match std::fs::read_to_string(&path) {
            Ok(text) => text.lines().map(str::to_string).collect(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => BTreeSet::new(),
            Err(error) => return Err(error),
        };
        Ok(DownloadRecord { path, hubs })
    }

    /// The names of the hubs that were downloaded to.
    pub fn hub_names(&self) -> &BTreeSet<String> {
        &self.hubs
    }

    pub fn contains(&self, hub: &str) -> bool {
        self.hubs.contains(hub)
    }

    pub fn insert(&mut self, hub: &str) -> io::Result<()> {
        if self.hubs.insert(hub.to_string()) {
            self.write()?;
        }
        Ok(())
    }

    pub fn remove(&mut self, hub: &str) -> io::Result<()> {
        if self.hubs.remove(hub) {
            self.write()?;
        }
        Ok(())
    }

    fn write(&self) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text: String = self.hubs.iter().map(|hub| format!("{hub}\n")).collect();
        std::fs::write(&self.path, text)
    }
}
