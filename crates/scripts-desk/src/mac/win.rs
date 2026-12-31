//! The windows of other programs.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use objc2_app_kit::NSRunningApplication;
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFString, CFType};
use objc2_core_graphics::{kCGWindowLayer, kCGWindowOwnerPID, CGSessionCopyCurrentDictionary, CGWindowListCopyWindowInfo, CGWindowListOption};
use parking_lot::Mutex;
use scripts_core::engine::ActError;
use scripts_core::programs;

use super::ax::{self, El};

/// The number of a window in `KNOWN`; 0 is none. The Mac has no public number for it that would lead back to the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Win(usize);

static KNOWN: Mutex<Vec<El>> = Mutex::new(Vec::new());

pub fn com() {}

pub fn trusted() -> bool {
    ax::trusted()
}

/// `false` while the screen is locked, or another user is at the computer.
pub fn input_desktop() -> bool {
    let Some(d) = CGSessionCopyCurrentDictionary() else { return false };
    let d: &CFDictionary<CFString, CFType> = unsafe { d.cast_unchecked() };
    let yes = |k: &'static str| d.get(&CFString::from_static_str(k)).and_then(|v| v.downcast_ref::<CFBoolean>().map(CFBoolean::as_bool));
    yes("CGSSessionScreenIsLocked") != Some(true) && yes("kCGSSessionOnConsoleKey") != Some(false)
}

fn running(pid: u32) -> Option<objc2::rc::Retained<NSRunningApplication>> {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32)
}
fn folder(a: &NSRunningApplication) -> Option<PathBuf> {
    Some(PathBuf::from(a.bundleURL()?.path()?.to_string()))
}

impl Win {
    pub(super) fn of(e: El) -> Win {
        let mut k = KNOWN.lock();
        Win(k.iter().position(|o| *o == e).unwrap_or_else(|| {
            k.push(e);
            k.len() - 1
        }) + 1)
    }
    pub(super) fn el(self) -> Option<El> {
        KNOWN.lock().get(self.0.checked_sub(1)?).cloned()
    }
    fn app(self) -> Option<El> {
        El::app(self.pid())
    }
    pub fn title(self) -> String {
        self.el().and_then(|e| e.text("AXTitle")).unwrap_or_default()
    }
    pub fn pid(self) -> u32 {
        self.el().map(|e| e.pid()).unwrap_or_default()
    }
    /// The name of its program: of its folder, without `.app`.
    pub fn program(self) -> String {
        running(self.pid()).and_then(|a| folder(&a)).and_then(|p| Some(p.file_stem()?.to_string_lossy().into_owned())).unwrap_or_default()
    }
    /// Such as `hu.perecix.scripts`.
    pub fn bundle(self) -> String {
        running(self.pid()).and_then(|a| a.bundleIdentifier()).map(|s| s.to_string()).unwrap_or_default()
    }
    fn is_of(self, name: &str) -> bool {
        self.program().to_lowercase() == name || running(self.pid()).and_then(|a| a.localizedName()).is_some_and(|n| n.to_string().to_lowercase() == name)
    }
    /// One that is only hidden still exists.
    pub fn visible(self) -> bool {
        self.el().is_some_and(|e| self.app().is_some_and(|a| windows(&a).contains(&e)))
    }
    pub fn exists(self) -> bool {
        self.el().is_some_and(|e| e.text("AXRole").is_some())
    }
    /// A question of the same program, which has to be answered before anything else in it.
    pub fn owned_by(self, other: Win) -> bool {
        self != other && self.pid() == other.pid() && self.el().is_some_and(|e| e.yes("AXModal") == Some(true) || inside(&e, other))
    }
    pub fn is_front(self) -> bool {
        let Some(a) = El::front().filter(|a| a.pid() == self.pid()) else { return false };
        a.one("AXFocusedWindow").is_some_and(|f| Win::of(f.clone()) == self || inside(&f, self) || Win::of(f).owned_by(self))
    }
    /// Comes forward, or there is an error: nothing is typed into another window.
    pub fn front(self) -> Result<(), ActError> {
        for _ in 0..12 {
            let (Some(w), Some(a), true) = (self.el(), self.app(), self.exists()) else { return Err(ActError::new("the window has been closed")) };
            let small = w.yes("AXMinimized") == Some(true);
            if self.is_front() && !small {
                return Ok(());
            }
            if small {
                w.set("AXMinimized", false);
            }
            a.set("AXHidden", false);
            a.set("AXFrontmost", true);
            w.set("AXMain", true);
            w.act("AXRaise");
            std::thread::sleep(Duration::from_millis(100));
        }
        Err(ActError::new(format!("the window did not come forward: {}", self.title())))
    }
    pub fn close(self) {
        if let Some(b) = self.el().and_then(|e| e.one("AXCloseButton")) {
            b.act("AXPress");
        }
    }
}

/// Such as a sheet in its window.
fn inside(e: &El, w: Win) -> bool {
    let mut e = e.clone();
    for _ in 0..4 {
        let Some(p) = e.one("AXParent") else { return false };
        if Win::of(p.clone()) == w {
            return true;
        }
        e = p;
    }
    false
}

/// Those of a program, the front ones first.
fn windows(app: &El) -> Vec<El> {
    let mut all = app.many("AXWindows");
    // The one in use is told also when it is on another desktop.
    for w in ["AXFocusedWindow", "AXMainWindow"].iter().filter_map(|n| app.one(n)) {
        if !all.contains(&w) {
            all.push(w);
        }
    }
    all.retain(|w| w.text("AXRole").is_some_and(|r| r == "AXWindow"));
    all
}

/// The programs that have a window, the front ones first. The system tells this without a permission.
fn programs_with_windows() -> Vec<u32> {
    let mut out = Vec::new();
    for which in [CGWindowListOption::OptionOnScreenOnly, CGWindowListOption::OptionAll] {
        let Some(list) = CGWindowListCopyWindowInfo(which | CGWindowListOption::ExcludeDesktopElements, 0) else { continue };
        let list: &objc2_core_foundation::CFArray<CFDictionary<CFString, CFType>> = unsafe { list.cast_unchecked() };
        for w in list.iter() {
            let number = |k: &CFString| w.get(k).and_then(|v| v.downcast_ref::<CFNumber>().and_then(CFNumber::as_i32));
            let (Some(pid), Some(layer)) = (number(unsafe { kCGWindowOwnerPID }), number(unsafe { kCGWindowLayer })) else { continue };
            // Above these are the menus, the Dock and the like.
            if (0..=10).contains(&layer) && !out.contains(&(pid as u32)) {
                out.push(pid as u32);
            }
        }
    }
    out
}

/// Whose window is at this point.
pub fn at(x: i32, y: i32) -> Win {
    let Some(e) = El::at(x, y) else { return Win(0) };
    // A menu has no window: then its program tells.
    Win::of(e.one("AXWindow").unwrap_or(e))
}

/// The windows that can be seen, the front ones first. Not our own: there is nothing in them for a script.
pub fn all() -> Vec<Win> {
    let own = std::process::id();
    programs_with_windows().into_iter().filter(|p| cfg!(test) || *p != own).filter_map(El::app).flat_map(|a| windows(&a)).map(Win::of).collect()
}

pub fn of_program(pid: u32) -> Vec<Win> {
    El::app(pid).map(|a| windows(&a).into_iter().map(Win::of).collect()).unwrap_or_default()
}

/// By its title or its program. An exact title is better than a part of one.
pub fn find(name: &str) -> Option<Win> {
    let n = name.to_lowercase();
    let mut best: Option<(u8, Win)> = None;
    for w in all() {
        let t = w.title().to_lowercase();
        let rank = if t == n { 0 } else if t.contains(&n) { 1 } else if w.is_of(&n) { 2 } else { continue };
        if best.is_none_or(|b| rank < b.0) {
            best = Some((rank, w));
        }
    }
    best.map(|b| b.1)
}

/// The system's own cannot be used by other programs.
pub fn password_window() -> Option<Win> {
    None
}

fn system_open(args: &[&std::ffi::OsStr]) -> Result<(), ActError> {
    let out = Command::new("/usr/bin/open").args(args).output().map_err(|e| ActError::new(e.to_string()))?;
    if out.status.success() { Ok(()) } else { Err(ActError::new(String::from_utf8_lossy(&out.stderr).trim().to_string())) }
}

/// A program by its name or its path.
pub fn open(target: &str) -> Result<(), ActError> {
    if target.contains('/') { system_open(&["-a".as_ref(), Path::new(target).as_ref()]) } else { open_from_start(target) }
}

pub fn open_from_start(name: &str) -> Result<(), ActError> {
    let n = name.to_lowercase();
    let apps = programs::apps();
    let by = |f: &dyn Fn(&str) -> bool| apps.iter().find(|a| a.names.iter().any(|x| f(&x.to_lowercase())));
    match by(&|x| x == n).or_else(|| by(&|x| x.starts_with(&n))).or_else(|| by(&|x| x.contains(&n))) {
        Some(a) => system_open(&["-a".as_ref(), a.path.as_ref()]),
        None => Err(ActError::new(format!("there is no {name} among the apps"))),
    }
}
