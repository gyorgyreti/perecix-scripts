//! The Accessibility interface of the Mac, which screen readers use too: what is on the screen, and pressing it.

use std::ffi::c_void;
use std::ptr::null_mut;

use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFRetained, CFString, CFType, CGPoint};

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: Option<&CFDictionary>) -> u8;
    fn AXUIElementCreateApplication(pid: i32) -> *mut CFType;
    fn AXUIElementCreateSystemWide() -> *mut CFType;
    fn AXUIElementCopyAttributeValue(e: &CFType, name: &CFString, out: *mut *mut CFType) -> i32;
    fn AXUIElementCopyMultipleAttributeValues(e: &CFType, names: &CFArray, options: u32, out: *mut *mut CFArray) -> i32;
    fn AXUIElementCopyElementAtPosition(e: &CFType, x: f32, y: f32, out: *mut *mut CFType) -> i32;
    fn AXUIElementSetAttributeValue(e: &CFType, name: &CFString, value: &CFType) -> i32;
    fn AXUIElementPerformAction(e: &CFType, name: &CFString) -> i32;
    fn AXUIElementSetMessagingTimeout(e: &CFType, seconds: f32) -> i32;
    fn AXUIElementGetPid(e: &CFType, pid: *mut i32) -> i32;
    fn AXValueGetValue(v: &CFType, kind: u32, out: *mut c_void) -> u8;
    fn AXUIElementGetTypeID() -> usize;
    fn AXValueGetTypeID() -> usize;
    fn CFGetTypeID(v: &CFType) -> usize;
}

const POINT: u32 = 1;
const SIZE: u32 = 2;
/// The program did not answer in time: it may be busy with what the button has opened.
const CANNOT_COMPLETE: i32 = -25204;
/// The programs are not waited for longer than this.
const SECONDS: f32 = 3.0;

/// Whether the user lets this app use other programs' windows.
pub fn trusted() -> bool {
    unsafe { AXIsProcessTrusted() != 0 }
}

/// The system asks the user for it, and puts the app into its list.
pub fn ask() {
    let key = CFString::from_static_str("AXTrustedCheckOptionPrompt");
    let options = CFDictionary::<CFString, CFBoolean>::from_slices(&[&*key], &[CFBoolean::new(true)]);
    unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) };
}

/// A program, a window, or something in it.
#[derive(Clone, PartialEq)]
pub struct El(CFRetained<CFType>);
// It is only a name for something in another process.
unsafe impl Send for El {}
unsafe impl Sync for El {}

fn own(p: *mut CFType) -> Option<CFRetained<CFType>> {
    std::ptr::NonNull::new(p).map(|p| unsafe { CFRetained::from_raw(p) })
}
fn element(v: CFRetained<CFType>) -> Option<El> {
    (unsafe { CFGetTypeID(&v) == AXUIElementGetTypeID() }).then(|| El(v))
}
fn elements(v: &CFType) -> Vec<El> {
    let Some(a) = v.downcast_ref::<CFArray>() else { return Vec::new() };
    // What the system gives back is a list of its own objects.
    let a: &CFArray<CFType> = unsafe { a.cast_unchecked() };
    a.iter().filter_map(element).collect()
}
fn pair(v: &CFType, kind: u32) -> Option<(f64, f64)> {
    // A size has the same shape: two numbers.
    let mut p = CGPoint::default();
    (unsafe { CFGetTypeID(v) == AXValueGetTypeID() && AXValueGetValue(v, kind, (&raw mut p).cast()) != 0 }).then_some((p.x, p.y))
}

impl El {
    pub fn app(pid: u32) -> Option<Self> {
        let e = own(unsafe { AXUIElementCreateApplication(pid as i32) }).map(El)?;
        unsafe { AXUIElementSetMessagingTimeout(&e.0, SECONDS) };
        Some(e)
    }
    fn system() -> Option<Self> {
        let e = own(unsafe { AXUIElementCreateSystemWide() }).map(El)?;
        // For everything this process asks.
        unsafe { AXUIElementSetMessagingTimeout(&e.0, SECONDS) };
        Some(e)
    }
    /// What the user would click on here.
    pub fn at(x: i32, y: i32) -> Option<Self> {
        let (s, mut out) = (Self::system()?, null_mut());
        unsafe { AXUIElementCopyElementAtPosition(&s.0, x as f32, y as f32, &mut out) };
        own(out).and_then(element)
    }
    /// The program that gets the keys.
    pub fn front() -> Option<Self> {
        Self::system()?.one("AXFocusedApplication")
    }
    pub fn pid(&self) -> u32 {
        let mut p = 0;
        unsafe { AXUIElementGetPid(&self.0, &mut p) };
        p as u32
    }

    fn get(&self, name: &str) -> Option<CFRetained<CFType>> {
        let mut out = null_mut();
        let r = unsafe { AXUIElementCopyAttributeValue(&self.0, &CFString::from_str(name), &mut out) };
        own(out).filter(|_| r == 0)
    }
    pub fn text(&self, name: &str) -> Option<String> {
        self.get(name)?.downcast_ref::<CFString>().map(ToString::to_string)
    }
    pub fn yes(&self, name: &str) -> Option<bool> {
        self.get(name)?.downcast_ref::<CFBoolean>().map(CFBoolean::as_bool)
    }
    pub fn one(&self, name: &str) -> Option<El> {
        self.get(name).and_then(element)
    }
    pub fn many(&self, name: &str) -> Vec<El> {
        self.get(name).map(|v| elements(&v)).unwrap_or_default()
    }
    /// Left, top, width, height, in points from the corner of the main screen.
    pub fn frame(&self) -> Option<[f64; 4]> {
        let ((x, y), (w, h)) = (pair(&*self.get("AXPosition")?, POINT)?, pair(&*self.get("AXSize")?, SIZE)?);
        Some([x, y, w, h])
    }
    /// Several at once: every question goes to the other program and back.
    pub fn all(&self, names: &Names) -> Values {
        let mut out = null_mut();
        unsafe { AXUIElementCopyMultipleAttributeValues(&self.0, names.0.as_opaque(), 0, &mut out) };
        Values(std::ptr::NonNull::new(out).map(|p| unsafe { CFRetained::cast_unchecked(CFRetained::from_raw(p)) }))
    }

    pub fn set(&self, name: &str, on: bool) -> bool {
        unsafe { AXUIElementSetAttributeValue(&self.0, &CFString::from_str(name), CFBoolean::new(on)) == 0 }
    }
    /// Many programs answer only when what the button has opened, such as a question, is closed again. So no answer means that
    /// it has been pressed.
    pub fn act(&self, name: &str) -> bool {
        [0, CANNOT_COMPLETE].contains(&unsafe { AXUIElementPerformAction(&self.0, &CFString::from_str(name)) })
    }
}

pub struct Names(CFRetained<CFArray<CFString>>);
impl Names {
    pub fn new(all: &[&str]) -> Self {
        Self(CFArray::from_retained_objects(&all.iter().map(|n| CFString::from_str(n)).collect::<Vec<_>>()))
    }
}

/// What `Names` have asked for, in the same order.
pub struct Values(Option<CFRetained<CFArray<CFType>>>);
impl Values {
    fn get(&self, i: usize) -> Option<CFRetained<CFType>> {
        self.0.as_ref()?.get(i)
    }
    pub fn text(&self, i: usize) -> String {
        self.get(i).and_then(|v| v.downcast_ref::<CFString>().map(ToString::to_string)).unwrap_or_default()
    }
    pub fn yes(&self, i: usize) -> Option<bool> {
        self.get(i)?.downcast_ref::<CFBoolean>().map(CFBoolean::as_bool)
    }
    pub fn one(&self, i: usize) -> Option<El> {
        self.get(i).and_then(element)
    }
    pub fn many(&self, i: usize) -> Vec<El> {
        self.get(i).map(|v| elements(&v)).unwrap_or_default()
    }
    /// The place at `i` and the size after it.
    pub fn frame(&self, i: usize) -> Option<[f64; 4]> {
        let ((x, y), (w, h)) = (pair(&*self.get(i)?, POINT)?, pair(&*self.get(i + 1)?, SIZE)?);
        Some([x, y, w, h])
    }
}
