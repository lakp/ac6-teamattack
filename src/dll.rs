//! Entry point, and the thread that does the work.

use crate::params::{self, Error};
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

/// Runs the mod. The log only exists if that ended with an error, and the game goes on without the mod then.
fn start(module: usize) {
    let Some(log) = path_of(module).map(|dll| dll.with_file_name("ac6-teamattack.log")) else {
        return;
    };
    let _ = std::fs::remove_file(&log);
    let report = move |error: &str| {
        let version = env!("CARGO_PKG_VERSION");
        let _ = std::fs::write(&log, format!("ac6-teamattack {version}: ERROR: {error}\n"));
    };
    let on_panic = report.clone();
    std::panic::set_hook(Box::new(move |panic| on_panic(&panic.to_string())));
    if let Err(error) = run() {
        report(&error.to_string());
    }
}

/// Changes the enemies once the game has loaded them. It loads them once, at launch, and keeps them until it ends.
fn run() -> Result<(), Error> {
    /// What the game needs to set itself up once it has a window.
    const SETUP: Duration = Duration::from_secs(5);
    const INTERVAL: Duration = Duration::from_secs(1);
    /// By then, the enemies should have been changed.
    const PATIENCE: Duration = Duration::from_secs(300);
    let start = Instant::now();
    let late = || start.elapsed() > PATIENCE;
    while !process::has_window() {
        if late() {
            return Err(Error::NotReady);
        }
        sleep(INTERVAL);
    }
    sleep(SETUP);
    let mut changed = false;
    loop {
        let manager = process::param_manager().ok_or(Error::NotReady);
        match manager.and_then(|manager| params::clear(&mut Process, manager)) {
            // The second time in a row is for what the game was still loading at the first.
            Ok(()) if changed => return Ok(()),
            Ok(()) => changed = true,
            Err(Error::NotReady) if !late() => changed = false,
            Err(error) => return Err(error),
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
