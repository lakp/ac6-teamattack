//! The game's process, which the mod is part of.

use crate::params::Memory;
use crate::steps::Section;
use pelite::pe64::{Pe, PeObject, PeView};
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible};
use windows_sys::core::BOOL;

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

/// Address of the game's pointer to the object that holds the param tables.
///
/// Only call this once the game has a window. Before that its code may still be packed, and what the first call finds
/// is kept.
pub fn param_manager_pointer() -> Option<u64> {
    Some(from_singleton::map().get("CSRegulationManager")?.as_ptr() as u64)
}

/// The sections of the game's executable with its variables and its constants.
pub fn sections() -> Option<[Section; 2]> {
    // SAFETY: the executable stays loaded for as long as the process runs.
    let exe = unsafe { PeView::module(GetModuleHandleW(std::ptr::null()).cast()) };
    let section = |name: &str| {
        let range = exe.section_headers().by_name(name)?.virtual_range();
        Some(Section {
            address: exe.image().as_ptr() as u64 + u64::from(range.start),
            len: range.len(),
        })
    };
    Some([section(".data")?, section(".rdata")?])
}

/// Whether the game has a visible window yet.
pub fn has_window() -> bool {
    unsafe extern "system" fn visit(window: HWND, found: LPARAM) -> BOOL {
        let mut process = 0;
        // SAFETY: `process` is valid for writes, a stale handle just fails, and `found` is the address of the bool
        // below, which outlives the calls.
        unsafe {
            GetWindowThreadProcessId(window, &mut process);
            if process == GetCurrentProcessId() && IsWindowVisible(window) != 0 {
                *(found as *mut bool) = true;
                return 0;
            }
        }
        1
    }
    let mut found = false;
    // SAFETY: `visit` has the signature asked for, and `found` outlives the call.
    unsafe { EnumWindows(Some(visit), &raw mut found as LPARAM) };
    found
}
