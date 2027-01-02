//! The log next to the DLL. A release build only writes it if there is an error, a dev build also says what it does.

use std::fmt::Display;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Instant;

/// Whether this is a dev build, made with `cargo dll-dev`.
pub const DEV: bool = cfg!(debug_assertions);

static LOG: OnceLock<(PathBuf, Instant)> = OnceLock::new();

/// Removes the log of the last time, and sets where the new one goes.
pub fn start(path: PathBuf) {
    let _ = std::fs::remove_file(&path);
    let _ = LOG.set((path, Instant::now()));
}

pub fn error(text: impl Display) {
    write(format_args!("ERROR: {text}"));
}

pub fn debug(text: impl Display) {
    if DEV {
        write(text);
    }
}

fn write(text: impl Display) {
    let Some((path, start)) = LOG.get() else {
        return;
    };
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let (version, seconds) = (env!("CARGO_PKG_VERSION"), start.elapsed().as_secs_f32());
        let _ = file.write_all(format!("ac6-teamattack {version}, {seconds:.1} s: {text}\n").as_bytes());
    }
}
