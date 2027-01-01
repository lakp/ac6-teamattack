//! The game's process, which the mod is part of.

use crate::params::Memory;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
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
}

impl Process {
    /// Sets a byte to 0. Returns false, without faulting, if it is not writable.
    ///
    /// # Safety
    /// The game must tolerate the change.
    pub unsafe fn clear(&self, address: u64) -> bool {
        let mut done = 0;
        // SAFETY: the source is valid for reads of one byte. The system checks `address`.
        let ok = unsafe {
            WriteProcessMemory(
                GetCurrentProcess(),
                address as *const _,
                (&raw const ZERO).cast(),
                1,
                &mut done,
            )
        };
        ok != 0 && done == 1
    }
}

static ZERO: u8 = 0;

/// Address of the object that holds the param tables, once the game has made it.
///
/// Only call this once the game has a window. Before that its code may still be packed, and what the first call finds
/// is kept.
pub fn param_manager() -> Option<u64> {
    let slot = from_singleton::map().get("CSRegulationManager")?;
    Process.pointer(slot.as_ptr() as u64)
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
