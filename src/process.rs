//! The game's process, which the mod is part of.

use crate::params::{Error, Memory};
use crate::steps::{self, Section};
use pelite::pe64::{Pe, PeObject, PeView};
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
///
/// Only call this once the game has got that far, such as from a step of that object. What the first call finds is kept,
/// even if the game was not set up yet.
pub fn param_manager() -> Result<u64, Error> {
    let singleton = from_singleton::map().get("CSRegulationManager");
    let slot = singleton.ok_or(Error::NotReady("CSRegulationManager was not found in the game"))?;
    let manager = Process.pointer(slot.as_ptr() as u64);
    manager.ok_or(Error::NotReady("the game has not made its CSRegulationManager"))
}

/// Address of the game's pointer to the function of the step with this name.
pub fn find_step(name: &str) -> Option<u64> {
    // SAFETY: the executable stays loaded for as long as the process runs.
    let exe = unsafe { PeView::module(GetModuleHandleW(std::ptr::null()).cast()) };
    let section = |name: &str| {
        let range = exe.section_headers().by_name(name)?.virtual_range();
        Some(Section {
            address: exe.image().as_ptr() as u64 + u64::from(range.start),
            len: range.len(),
        })
    };
    steps::find(&Process, section(".data")?, section(".rdata")?, name)
}
