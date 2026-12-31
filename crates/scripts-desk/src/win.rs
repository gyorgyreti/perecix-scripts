//! The windows of other programs.

use std::process::Command;
use std::time::Duration;

use scripts_core::engine::ActError;
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_MULTITHREADED};
use windows::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_SWITCHDESKTOP};
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Shell::{BHID_EnumItems, IEnumShellItems, IShellItem, SHCreateItemFromParsingName, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::input;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Win(pub isize);

pub fn com() {
    // Once for each thread; more does no harm.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

/// Windows lets a program use the windows of others; on a Mac the user has to allow it.
pub fn trusted() -> bool {
    true
}

/// `false` while the computer is locked, or Windows asks for permission.
pub fn input_desktop() -> bool {
    unsafe {
        match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_SWITCHDESKTOP) {
            Ok(d) => {
                let _ = CloseDesktop(d);
                true
            }
            Err(_) => false,
        }
    }
}

impl Win {
    pub fn h(self) -> HWND {
        HWND(self.0 as _)
    }
    pub fn title(self) -> String {
        let mut b = [0u16; 512];
        let n = unsafe { GetWindowTextW(self.h(), &mut b) };
        String::from_utf16_lossy(&b[..n.max(0) as usize])
    }
    pub fn class(self) -> String {
        let mut b = [0u16; 256];
        let n = unsafe { GetClassNameW(self.h(), &mut b) };
        String::from_utf16_lossy(&b[..n.max(0) as usize])
    }
    pub fn pid(self) -> u32 {
        let mut p = 0;
        unsafe { GetWindowThreadProcessId(self.h(), Some(&mut p)) };
        p
    }
    fn path(self) -> std::path::PathBuf {
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let ok = unsafe {
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, self.pid()).and_then(|p| {
                let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
                let _ = CloseHandle(p);
                r
            })
        };
        if ok.is_err() {
            return Default::default();
        }
        String::from_utf16_lossy(&b[..n as usize]).into()
    }
    /// The name of its program, without `.exe`.
    pub fn program(self) -> String {
        self.path().file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    }
    pub fn visible(self) -> bool {
        let mut cloaked = 0u32;
        unsafe {
            let _ = DwmGetWindowAttribute(self.h(), DWMWA_CLOAKED, std::ptr::from_mut(&mut cloaked).cast(), 4);
            IsWindowVisible(self.h()).as_bool() && cloaked == 0
        }
    }
    pub fn exists(self) -> bool {
        unsafe { IsWindow(Some(self.h())) }.as_bool()
    }
    fn root(self) -> Win {
        Win(unsafe { GetAncestor(self.h(), GA_ROOTOWNER) }.0 as isize)
    }
    pub fn owned_by(self, other: Win) -> bool {
        self != other && self.root() == other.root()
    }
    pub fn is_front(self) -> bool {
        let f = Win(unsafe { GetForegroundWindow() }.0 as isize);
        f == self || (f.0 != 0 && (f.root() == self.root()))
    }
    /// Comes forward, or there is an error: nothing is typed into another window.
    pub fn front(self) -> Result<(), ActError> {
        for n in 0..12 {
            if !self.exists() {
                return Err(ActError::new("the window has been closed"));
            }
            if self.is_front() && !unsafe { IsIconic(self.h()) }.as_bool() {
                return Ok(());
            }
            unsafe {
                if IsIconic(self.h()).as_bool() {
                    let _ = ShowWindow(self.h(), SW_RESTORE);
                }
                if n > 0 {
                    input::nudge();
                }
                let _ = SetForegroundWindow(self.h());
            }
            std::thread::sleep(Duration::from_millis(80));
        }
        Err(ActError::new(format!("the window did not come forward: {}", self.title())))
    }
    pub fn close(self) {
        let _ = unsafe { PostMessageW(Some(self.h()), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
    pub fn has_child(self, classes: &[&str]) -> bool {
        self.children().iter().any(|w| classes.contains(&w.class().as_str()))
    }
    fn children(self) -> Vec<Win> {
        unsafe extern "system" fn one(h: HWND, l: LPARAM) -> BOOL {
            if unsafe { IsWindowVisible(h) }.as_bool() {
                unsafe { &mut *(l.0 as *mut Vec<Win>) }.push(Win(h.0 as isize));
            }
            BOOL::from(true)
        }
        let mut v: Vec<Win> = Vec::new();
        let _ = unsafe { EnumChildWindows(Some(self.h()), Some(one), LPARAM(&raw mut v as isize)) };
        v
    }
    /// Of a program of Windows itself that asks for passwords: its own window, or the sign-in page of a work or school account.
    fn asks_for_password(self) -> bool {
        let path = self.path();
        let own = std::env::var_os("WINDIR").is_some_and(|d| path.to_string_lossy().to_lowercase().starts_with(&format!("{}\\", d.to_string_lossy().to_lowercase())));
        own && path.file_stem().is_some_and(|s| ["CredentialUIBroker", "Microsoft.AAD.BrokerPlugin"].iter().any(|p| s.eq_ignore_ascii_case(p)))
    }
}

/// Whose window is at this point.
pub fn at(x: i32, y: i32) -> Win {
    let h = unsafe { WindowFromPoint(POINT { x, y }) };
    Win(unsafe { GetAncestor(h, GA_ROOT) }.0 as isize)
}

/// The windows that can be seen, the front ones first.
pub fn all() -> Vec<Win> {
    unsafe extern "system" fn one(h: HWND, l: LPARAM) -> BOOL {
        unsafe { &mut *(l.0 as *mut Vec<Win>) }.push(Win(h.0 as isize));
        BOOL::from(true)
    }
    let mut v: Vec<Win> = Vec::new();
    let _ = unsafe { EnumWindows(Some(one), LPARAM(&raw mut v as isize)) };
    v.retain(|w| w.visible());
    v
}

/// By its title or its program. An exact title is better than a part of one.
pub fn find(name: &str) -> Option<Win> {
    let n = name.to_lowercase();
    let own = std::process::id();
    let mut best: Option<(u8, Win)> = None;
    for w in all() {
        let t = w.title().to_lowercase();
        if t.is_empty() || w.pid() == own {
            continue;
        }
        let rank = if t == n { 0 } else if t.contains(&n) { 1 } else if w.program().to_lowercase() == n { 2 } else { continue };
        if best.is_none_or(|b| rank < b.0) {
            best = Some((rank, w));
        }
    }
    best.map(|b| b.1)
}

/// Windows' own window for a password, or for signing in with a work or school account.
pub fn password_window() -> Option<Win> {
    all().into_iter().find(|w| w.asks_for_password() || (w.class() == "ApplicationFrameWindow" && w.children().iter().any(|c| c.asks_for_password())))
}

/// The programs of the Start menu: their name, and what opens them.
pub fn start_menu() -> Vec<(String, String)> {
    com();
    let name = |i: &IShellItem, what: SIGDN| unsafe {
        let p = i.GetDisplayName(what).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        s
    };
    let mut out = Vec::new();
    unsafe {
        let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(windows::core::w!("shell:AppsFolder"), None) else { return out };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return out };
        loop {
            let mut one = [None];
            if items.Next(&mut one, None).is_err() {
                break;
            }
            let Some(i) = one[0].take() else { break };
            if let (Some(n), Some(p)) = (name(&i, SIGDN_NORMALDISPLAY), name(&i, SIGDN_PARENTRELATIVEPARSING)) {
                out.push((n, p));
            }
        }
    }
    out
}

/// Opened by the Explorer, so it gets the user's ordinary rights, not ours.
pub fn open(target: &str) -> Result<(), ActError> {
    let explorer = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\Windows".into()).join("explorer.exe");
    Command::new(explorer).arg(target).spawn().map(|_| ()).map_err(|e| ActError::new(e.to_string()))
}

pub fn open_from_start(name: &str) -> Result<(), ActError> {
    let n = name.to_lowercase();
    let menu = start_menu();
    let hit = menu.iter().find(|m| m.0.to_lowercase() == n).or_else(|| menu.iter().find(|m| m.0.to_lowercase().starts_with(&n))).or_else(|| menu.iter().find(|m| m.0.to_lowercase().contains(&n)));
    match hit {
        Some((_, id)) => open(&format!("shell:AppsFolder\\{id}")),
        None => Err(ActError::new(format!("there is no {name} in the Start menu"))),
    }
}
