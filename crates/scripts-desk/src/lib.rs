//! What the app does on the desktop when a script asks for it. Every request is checked here against the script's `uses`.

#[cfg(windows)]
mod clip;
#[cfg(windows)]
mod input;
#[cfg(windows)]
mod safe;
#[cfg(windows)]
mod typing;
#[cfg(windows)]
mod uia;
mod web;
#[cfg(windows)]
mod win;

#[cfg(windows)]
mod desk;
#[cfg(windows)]
pub use desk::Desk;
#[cfg(windows)]
pub use win::{input_desktop, start_menu};

#[cfg(not(windows))]
mod other {
    use scripts_core::engine::{Act, ActError};
    use serde_json::Value;

    /// The Mac comes later.
    #[derive(Default)]
    pub struct Desk;

    impl Desk {
        pub fn act(&self, act: &Act, what: &str, data: &Value) -> Result<Value, ActError> {
            match what {
                "http" => crate::web::request(act, data, |_| Err(ActError::new("the Safe can't be used on this system yet"))),
                _ => Err(ActError::new("this can't be done on this system yet")),
            }
        }
        pub fn step_over(&self, _run: &str, _step: &str, _failed: bool) {}
        pub fn run_over(&self, _run: &str) {}
    }
}
#[cfg(not(windows))]
pub use other::Desk;

/// For `trials/safe.py` only: presses the button, and does not look at the clipboard.
#[cfg(all(windows, debug_assertions))]
#[doc(hidden)]
pub fn safe_trial(args: &[String]) -> String {
    let [entry, field] = args else {
        // What can be read in its window.
        let all = safe::window().and_then(|w| uia::Uia::new().ok()?.things(w).ok()).unwrap_or_default();
        return all.iter().map(|t| format!("{} {:?}\n", t.kind.0, t.name)).collect();
    };
    let wait = |ready: &mut dyn FnMut() -> bool| {
        println!("waiting");
        while !ready() {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        Ok(())
    };
    match uia::Uia::new().and_then(|u| safe::press(&u, entry, field, wait, &|| false, || {})) {
        Ok(()) => "pressed".into(),
        Err(e) => format!("error: {}", e.text),
    }
}
