//! Entry point, and the thread that does the work.

use crate::log;
use crate::params::{Error, Table};
use crate::process::{self, Process};
use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;

#[unsafe(no_mangle)]
extern "system" fn DllMain(module: *mut c_void, reason: u32, _reserved: *mut c_void) -> i32 {
    if reason == DLL_PROCESS_ATTACH {
        let module = module as usize;
        // Only start a thread here: the loader lock is held, so nothing else is safe.
        let _ = std::thread::Builder::new()
            .name("ac6-teamattack".into())
            .spawn(move || start(module));
    }
    1
}

/// Runs the mod. If that ends with an error, the game goes on without it.
fn start(module: usize) {
    let Some(dll) = path_of(module) else {
        return;
    };
    log::start(dll.with_file_name("ac6-teamattack.log"));
    std::panic::set_hook(Box::new(|panic| log::error(panic)));
    log::debug("dev build loaded");
    if let Err(error) = run() {
        log::error(error);
    }
    if log::DEV {
        watch();
    }
}

const INTERVAL: Duration = Duration::from_secs(1);

/// Changes the enemies once the game has loaded them. It loads them once, at launch, and keeps them until it ends.
fn run() -> Result<(), Error> {
    /// What the game needs to set itself up once it has a window.
    const SETUP: Duration = Duration::from_secs(5);
    /// By then, the enemies should have been changed.
    const PATIENCE: Duration = Duration::from_secs(300);
    let deadline = Instant::now() + PATIENCE;
    retry(deadline, process::find_window)?;
    log::debug("the game has a window");
    sleep(SETUP);
    retry(deadline, clear)?;
    // Once more, for what the game was still loading.
    sleep(INTERVAL);
    retry(deadline, clear)
}

/// Tries again for as long as the game is not ready.
fn retry(deadline: Instant, attempt: impl Fn() -> Result<(), Error>) -> Result<(), Error> {
    let mut last = None;
    loop {
        match attempt() {
            Err(Error::NotReady(reason)) if Instant::now() < deadline => {
                if last.replace(reason) != Some(reason) {
                    log::debug(format_args!("waiting: {reason}"));
                }
                sleep(INTERVAL);
            }
            result => return result,
        }
    }
}

fn clear() -> Result<(), Error> {
    let table = find_table()?;
    table.clear(&mut Process)?;
    log::debug(format_args!("changed {table}"));
    Ok(())
}

fn find_table() -> Result<Table, Error> {
    Table::find(&Process, process::param_manager()?)
}

/// Logs what becomes of the table, without changing it.
fn watch() {
    let mut last = String::new();
    loop {
        let now = find_table().map_or_else(|error| error.to_string(), |table| table.to_string());
        if now != last {
            log::debug(format_args!("now {now}"));
            last = now;
        }
        sleep(INTERVAL);
    }
}

fn path_of(module: usize) -> Option<PathBuf> {
    let mut name = vec![0; 32768];
    // SAFETY: `name` is valid for writes of its length.
    let len = unsafe { GetModuleFileNameW(module as _, name.as_mut_ptr(), name.len() as u32) } as usize;
    let name = name.get(..len).filter(|name| !name.is_empty())?;
    Some(OsString::from_wide(name).into())
}
