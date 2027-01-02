//! The game's process, which the mod is part of.

use crate::params::Memory;
use pelite::pe64::PeView;
use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// The game can free a table while the mod looks at it, so reads and writes go through the system, which reports bad
/// addresses as errors.
pub struct Process;

impl Memory for Process {
    fn read(&self, address: u64, buffer: &mut [u8]) -> bool {
        let mut done = 0;
        // SAFETY: `buffer` is valid for writes of its length. The system checks `address`.
        let ok = unsafe {
            ReadProcessMemory(
                GetCurrentProcess(),
                address as *const _,
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                &mut done,
            )
        };
        ok != 0 && done == buffer.len()
    }

    unsafe fn write(&mut self, address: u64, data: &[u8]) -> bool {
        let mut done = 0;
        // SAFETY: `data` is valid for reads of its length. The system checks `address`.
        let ok = unsafe {
            WriteProcessMemory(
                GetCurrentProcess(),
                address as *const _,
                data.as_ptr().cast(),
                data.len(),
                &mut done,
            )
        };
        ok != 0 && done == data.len()
    }
}

/// Address of the object that holds the param tables, once the game has made it.
pub fn param_manager() -> Option<u64> {
    // SAFETY: the executable stays loaded for as long as the process runs.
    let exe = unsafe { PeView::module(GetModuleHandleW(std::ptr::null()).cast()) };
    // Not `from_singleton::map`, which keeps what it finds first, even if the game's code is still packed then.
    let pointer = *from_singleton::find::derived_singletons(exe).get("CSRegulationManager")?;
    Process.pointer(pointer.as_ptr() as u64)
}
