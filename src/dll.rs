//! Entry point, and the thread that does the work.

use crate::log;
use crate::params::{self, Error};
use crate::process::{self, Process};
use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::thread::sleep;
use std::time::Duration;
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
}

/// Changes the enemies once the game has loaded them. It loads them once, at launch, and keeps them until it ends.
fn run() -> Result<(), Error> {
    /// The game takes about 4.5 seconds to load them, so the first attempt should do.
    const LOADING: Duration = Duration::from_secs(5);
    const INTERVAL: Duration = Duration::from_secs(1);
    const ATTEMPTS: u32 = 10;
    sleep(LOADING);
    let mut attempt = 1;
    loop {
        match clear() {
            Err(error @ Error::NotReady(_)) if attempt < ATTEMPTS => log::debug(error),
            result => return result,
        }
        attempt += 1;
        sleep(INTERVAL);
    }
}

fn clear() -> Result<(), Error> {
    let changed = params::clear(&mut Process, process::param_manager()?)?;
    log::debug(format_args!("changed {changed} enemies"));
    Ok(())
}

fn path_of(module: usize) -> Option<PathBuf> {
    let mut name = vec![0; 32768];
    // SAFETY: `name` is valid for writes of its length.
    let len = unsafe { GetModuleFileNameW(module as _, name.as_mut_ptr(), name.len() as u32) } as usize;
    let name = name.get(..len).filter(|name| !name.is_empty())?;
    Some(OsString::from_wide(name).into())
}
