//! Entry point, and the thread that does the work.

use crate::hook;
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

/// Changes the enemies as soon as the game has loaded them. It loads them once, at launch, and keeps them until it ends.
fn run() -> Result<(), Error> {
    /// The game goes on to this step once it has loaded the tables, and then runs it in every frame.
    const LOADED: &str = "CSRegulationStep::STEP_Idle";
    /// By then, the enemies should have been changed.
    const PATIENCE: Duration = Duration::from_secs(300);
    let deadline = Instant::now() + PATIENCE;
    let step = loop {
        // The game fills its table of steps when it starts.
        match process::find_step(LOADED) {
            Some(step) => break step,
            None if Instant::now() < deadline => sleep(INTERVAL),
            None => return Err(Error::NotReady("CSRegulationStep::STEP_Idle was not found in the game")),
        }
    };
    log::debug(format_args!("waiting for {LOADED}"));
    // SAFETY: this is where the game has its pointer to the function of that step.
    unsafe { hook::run_once(step, clear, deadline) }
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
