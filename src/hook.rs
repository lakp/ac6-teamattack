//! Runs something once in a step of the game, on the game's thread.
//!
//! The hook replaces a pointer in the game's table of steps and puts it back when it is done. The game's code stays as it
//! is, which matters because the game checks its code for changes.

use crate::log;
use crate::params::Error;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

type Step = unsafe extern "C-unwind" fn(this: *mut c_void, time: *mut c_void);

/// The game's own function.
static ORIGINAL: OnceLock<Step> = OnceLock::new();
/// Nothing if there is no more to do. The hook only calls the game's function then.
static HOOK: Mutex<Option<Hook>> = Mutex::new(None);

struct Hook {
    /// The game's pointer to the function of the step.
    entry: &'static AtomicPtr<c_void>,
    work: fn() -> Result<(), Error>,
    /// Why the work could not be done yet.
    waiting: Error,
    done: Sender<Result<(), Error>>,
}

/// Does the work when the game runs the step, and again each time it does for as long as the game is not ready. Returns
/// when the work is done, or at the deadline. Only call this once.
///
/// # Safety
/// `entry` must be the address of the game's pointer to the function of a step.
pub unsafe fn run_once(entry: u64, work: fn() -> Result<(), Error>, deadline: Instant) -> Result<(), Error> {
    // SAFETY: the pointer is an aligned variable of the game, which stays where it is and can be written.
    let entry = unsafe { AtomicPtr::from_ptr(entry as *mut *mut c_void) };
    // SAFETY: all steps have this signature.
    let original = unsafe { std::mem::transmute::<*mut c_void, Step>(entry.load(Ordering::Acquire)) };
    let waiting = Error::NotReady("the game never ran the step that the mod waits for");
    let (done, result) = channel();
    // Both first, as the game can call the hook as soon as it is in the table.
    let _ = ORIGINAL.set(original);
    *HOOK.lock().unwrap() = Some(Hook {
        entry,
        work,
        waiting,
        done,
    });
    entry.store(step as Step as *mut c_void, Ordering::Release);

    let patience = deadline.saturating_duration_since(Instant::now());
    result
        .recv_timeout(patience)
        .unwrap_or_else(|_| match HOOK.lock().map(|mut hook| hook.take()) {
            Ok(Some(hook)) => {
                hook.remove();
                Err(hook.waiting)
            }
            // It was done just now, or panicked, which is in the log already.
            _ => result.try_recv().unwrap_or(Ok(())),
        })
}

impl Hook {
    /// Puts the game's function back, unless something else has hooked the step since. That goes on to call this hook.
    fn remove(&self) {
        if let Some(original) = ORIGINAL.get() {
            let (hook, original) = (step as Step as *mut c_void, *original as *mut c_void);
            let _ = self
                .entry
                .compare_exchange(hook, original, Ordering::AcqRel, Ordering::Relaxed);
        }
    }
}

unsafe extern "C-unwind" fn step(this: *mut c_void, time: *mut c_void) {
    if let Some(original) = ORIGINAL.get() {
        // SAFETY: these are the arguments that the game has for this function.
        unsafe { original(this, time) };
    }
    // A panic is in the log already, and leaves the lock poisoned, so that the work is not tried again.
    let _ = catch_unwind(AssertUnwindSafe(try_work));
}

fn try_work() {
    let Ok(mut guard) = HOOK.try_lock() else {
        return;
    };
    let Some(hook) = guard.as_mut() else {
        return;
    };
    match (hook.work)() {
        Err(error @ Error::NotReady(_)) => {
            if error != hook.waiting {
                log::debug(format_args!("the step ran, but {error}"));
                hook.waiting = error;
            }
        }
        result => {
            hook.remove();
            let _ = hook.done.send(result);
            *guard = None;
        }
    }
}
