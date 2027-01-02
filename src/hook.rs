//! Runs the mod as part of the step in which the game applies its param tables.
//!
//! The hook replaces a pointer in the game's table of steps. The game's code stays as it is, which matters because the
//! game checks its code for changes.

use crate::params::{self, Cleared, Error, Memory};
use crate::process::{self, Process};
use crate::steps;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The game takes over new tables in this step, as far as me3's code shows. It is not only for that, so being called does
/// not mean that there is a new table.
const STEP: &str = "CSRegulationStep::STEP_Idle";

/// The game waits while the hook looks for a new table. That takes some 0.4 ms in Proton 10 and older, where each read
/// goes through another process, so it is not done in every frame.
const INTERVAL: Duration = Duration::from_millis(100);

type Step = unsafe extern "C-unwind" fn(this: *mut c_void, time: *mut c_void);

/// The game's own function.
static ORIGINAL: OnceLock<Step> = OnceLock::new();
/// What the hook works with. Without it, the hook only calls the game's function.
static WORK: Mutex<Option<Work>> = Mutex::new(None);

struct Work {
    /// Address of the game's pointer to its param manager.
    manager: u64,
    last: Option<Cleared>,
    /// When the hook last looked for a new table. Nothing if the game never called it.
    checked: Option<Instant>,
    result: Sender<Result<(), Error>>,
}

pub struct Installed(Receiver<Result<(), Error>>);

/// Only call this once the game has set itself up, and only once.
pub fn install() -> Result<Installed, String> {
    let manager = process::param_manager_pointer()
        .ok_or("CSRegulationManager could not be found, so enemies still take turns")?;
    let entry = process::sections()
        .and_then(|[data, names]| steps::find(&Process, data, names, STEP))
        .ok_or_else(|| format!("{STEP} could not be found, so enemies still take turns"))?;
    let (sender, receiver) = channel();
    *WORK.lock().unwrap() = Some(Work {
        manager,
        last: None,
        checked: None,
        result: sender,
    });
    // SAFETY: the entry is an aligned pointer in the game's variables, which stay where they are and can be written.
    let entry = unsafe { AtomicPtr::from_ptr(entry as *mut *mut c_void) };
    // SAFETY: the entry with this name has the function of that step, and all steps have this signature.
    let original = unsafe { std::mem::transmute::<*mut c_void, Step>(entry.load(Ordering::Acquire)) };
    // First, as the game can call the hook as soon as it is in the table.
    let _ = ORIGINAL.set(original);
    entry.store(step as Step as *mut c_void, Ordering::Release);
    Ok(Installed(receiver))
}

impl Installed {
    /// Waits for the first time that the enemies are changed. If that takes longer than `patience`, the mod gives up.
    pub fn wait(self, patience: Duration) -> Result<(), String> {
        if let Ok(result) = self.0.recv_timeout(patience) {
            return result.map_err(|error| error.to_string());
        }
        match WORK.lock().map(|mut work| work.take()) {
            Ok(Some(Work { checked: None, .. })) => {
                Err(format!("The game never ran {STEP}, so enemies still take turns"))
            }
            Ok(_) => Err(Error::NotReady.to_string()),
            // The hook panicked, which is in the log already.
            Err(_) => Ok(()),
        }
    }
}

unsafe extern "C-unwind" fn step(this: *mut c_void, time: *mut c_void) {
    if let Some(original) = ORIGINAL.get() {
        // SAFETY: these are the arguments that the game has for this function.
        unsafe { original(this, time) };
    }
    // A panic is in the log already, and leaves the lock poisoned, so that `work` does nothing from then on.
    let _ = catch_unwind(AssertUnwindSafe(work));
}

/// Changes the enemies if the game has loaded them anew. Does nothing if it looked a moment ago.
fn work() {
    let Ok(mut guard) = WORK.try_lock() else {
        return;
    };
    let Some(work) = guard.as_mut() else {
        return;
    };
    if work.checked.is_some_and(|checked| checked.elapsed() < INTERVAL) {
        return;
    }
    work.checked = Some(Instant::now());
    let manager = Process.pointer(work.manager).ok_or(Error::NotReady);
    match manager.and_then(|manager| params::clear_if_loaded(&mut Process, manager, &mut work.last)) {
        // Nobody listens after the first time.
        Ok(()) => drop(work.result.send(Ok(()))),
        // The game is loading.
        Err(Error::NotReady) => {}
        Err(error) => {
            let _ = work.result.send(Err(error));
            *guard = None;
        }
    }
}
