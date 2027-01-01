//! The DLL that me3 loads. Keeps `TeamAttackEffectivity` at 0 for every enemy, so that none of them waits its turn to
//! attack.

#[cfg(windows)]
mod log;
pub mod params;
#[cfg(windows)]
mod process;

#[cfg(windows)]
mod dll {
    use crate::log::Log;
    use crate::params;
    use crate::process::{self, Process};
    use std::ffi::{OsString, c_void};
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use std::sync::Arc;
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

    fn start(module: usize) {
        let Some(directory) = directory(module) else {
            return;
        };
        let log = Arc::new(Log::new(&directory));
        let panics = Arc::clone(&log);
        // A panic ends this thread, and the game goes on without the mod.
        std::panic::set_hook(Box::new(move |panic| {
            panics.error(&format!("the mod stopped, {panic}"))
        }));
        run(&log);
    }

    /// The game drops its tables at the title screen and loads them again, so this never ends.
    fn run(log: &Log) {
        /// What the game needs to set itself up once it has a window.
        const SETUP: Duration = Duration::from_secs(5);
        const INTERVAL: Duration = Duration::from_secs(1);
        /// By then the tables should have been there.
        const PATIENCE: Duration = Duration::from_secs(300);
        let start = Instant::now();
        while !process::has_window() && start.elapsed() < PATIENCE {
            sleep(INTERVAL);
        }
        sleep(SETUP);
        let mut seen = false;
        loop {
            match apply() {
                Ok(loaded) => seen |= loaded,
                Err(error) => {
                    seen = true;
                    log.error(&error);
                }
            }
            if !seen && start.elapsed() > PATIENCE {
                log.error("NpcThinkParam was not found, enemies were left unchanged");
            }
            sleep(INTERVAL);
        }
    }

    /// Returns whether the table is loaded.
    fn apply() -> Result<bool, String> {
        let Some(manager) = process::param_manager() else {
            return Ok(false);
        };
        let Some(found) = params::nonzero(&Process, manager).map_err(|e| e.to_string())? else {
            return Ok(false);
        };
        // SAFETY: the field goes from 0 to 100, so 0 is as valid as what was there.
        let failed = found
            .iter()
            .filter(|address| unsafe { !Process.clear(**address) })
            .count();
        match failed {
            0 => Ok(true),
            _ => Err("NpcThinkParam could not be written to, some enemies were left unchanged".into()),
        }
    }

    /// The folder of the DLL.
    fn directory(module: usize) -> Option<PathBuf> {
        let mut name = vec![0; 32768];
        // SAFETY: `name` is valid for writes of its length.
        let len = unsafe { GetModuleFileNameW(module as _, name.as_mut_ptr(), name.len() as u32) } as usize;
        let path = PathBuf::from(OsString::from_wide(name.get(..len).filter(|n| !n.is_empty())?));
        path.parent().map(Into::into)
    }
}
