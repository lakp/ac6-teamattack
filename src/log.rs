//! `ac6-teamattack.log`, next to the DLL. It only exists if something went wrong.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

pub struct Log {
    path: PathBuf,
    written: Mutex<BTreeSet<String>>,
}

impl Log {
    /// Removes the log of the session before.
    pub fn new(directory: &Path) -> Self {
        let path = directory.join("ac6-teamattack.log");
        let _ = std::fs::remove_file(&path);
        Self {
            path,
            written: Mutex::default(),
        }
    }

    /// Writes an error, unless it was written before.
    pub fn error(&self, message: &str) {
        let mut written = self.written.lock().unwrap_or_else(PoisonError::into_inner);
        if written.contains(message) {
            return;
        }
        if let Ok(mut file) = std::fs::File::options().create(true).append(true).open(&self.path) {
            let version = env!("CARGO_PKG_VERSION");
            let _ = file.write_all(format!("ac6-teamattack {version}: ERROR: {message}\n").as_bytes());
        }
        written.insert(message.into());
    }
}
