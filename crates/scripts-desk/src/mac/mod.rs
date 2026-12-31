//! The same as for Windows, with what the Mac has for it. Using other programs needs the user's permission (Accessibility).

pub mod ax;
pub mod clip;
pub mod input;
pub mod typing;
pub mod uia;
pub mod win;

use objc2_core_foundation::CFString;
use parking_lot::Mutex;

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOPMAssertionCreateWithName(kind: &CFString, level: u32, name: &CFString, id: *mut u32) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}

/// Once, on the main thread, before anything is typed: the system tells the letters of the keys on other threads only after that.
pub fn prepare() {
    let _ = input::key_of('a');
}

/// Keeps the screen on while something runs: with the display off there is nothing to click on.
pub fn stay_awake(on: bool) {
    static KEPT: Mutex<Option<u32>> = Mutex::new(None);
    let mut kept = KEPT.lock();
    match (on, *kept) {
        (true, None) => {
            let mut id = 0;
            // 255: it is in force.
            if unsafe { IOPMAssertionCreateWithName(&CFString::from_static_str("PreventUserIdleDisplaySleep"), 255, &CFString::from_static_str("Perecix Scripts: a script is running"), &mut id) } == 0 {
                *kept = Some(id);
            }
        }
        (false, Some(id)) => {
            unsafe { IOPMAssertionRelease(id) };
            *kept = None;
        }
        _ => {}
    }
}
