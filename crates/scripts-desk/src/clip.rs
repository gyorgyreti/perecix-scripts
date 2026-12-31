//! The clipboard, and whether there is a password on it.

use std::time::Duration;

use scripts_core::engine::ActError;
use windows::core::w;
use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};

const TEXT: u32 = 13; // CF_UNICODETEXT

struct Open;

impl Open {
    fn new() -> Result<Self, ActError> {
        for _ in 0..40 {
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Ok(Self);
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        Err(ActError::new("another program is using the clipboard"))
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

/// Changes with everything that is put on it.
pub fn number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// Password managers mark what they copy.
pub fn marked_secret() -> bool {
    unsafe { IsClipboardFormatAvailable(RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"))).is_ok() }
}

pub fn clear() -> Result<(), ActError> {
    let _open = Open::new()?;
    unsafe { EmptyClipboard() }.map_err(|e| ActError::new(e.message()))
}

pub fn text() -> Result<String, ActError> {
    let _open = Open::new()?;
    unsafe {
        let Ok(h) = GetClipboardData(TEXT) else { return Ok(String::new()) };
        let h = HGLOBAL(h.0);
        let p = GlobalLock(h) as *const u16;
        if p.is_null() {
            return Ok(String::new());
        }
        let all = std::slice::from_raw_parts(p, GlobalSize(h) / 2);
        let s = String::from_utf16_lossy(&all[..all.iter().position(|c| *c == 0).unwrap_or(all.len())]);
        let _ = GlobalUnlock(h);
        Ok(s)
    }
}

pub fn set(text: &str) -> Result<(), ActError> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let failed = |e: windows::core::Error| ActError::new(e.message());
    let _open = Open::new()?;
    unsafe {
        EmptyClipboard().map_err(failed)?;
        let h = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).map_err(failed)?;
        let p = GlobalLock(h) as *mut u16;
        if p.is_null() {
            return Err(ActError::new("there is not enough memory"));
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
        let _ = GlobalUnlock(h);
        // From here on it belongs to the system.
        SetClipboardData(TEXT, Some(HANDLE(h.0))).map_err(failed)?;
    }
    Ok(())
}
