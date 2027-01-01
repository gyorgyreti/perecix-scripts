//! What the app does on the desktop when a script asks for it. Every request is checked here against the script's `uses`.

#[cfg(windows)]
mod clip;
#[cfg(windows)]
mod input;
#[cfg(windows)]
mod typing;
#[cfg(windows)]
mod uia;
#[cfg(windows)]
mod win;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac::{clip, input, typing, uia, win};

mod desk;
mod reader;
mod safe;
mod text;
mod web;

pub use desk::Desk;
pub use reader::Reader;
#[cfg(target_os = "macos")]
pub use mac::{ax::ask as ask_for_trust, prepare, stay_awake};
#[cfg(windows)]
pub use win::start_menu;
pub use win::{input_desktop, open_from_start, trusted};

/// For `trials/safe.py` only: presses the button, and does not look at the clipboard.
#[cfg(debug_assertions)]
#[doc(hidden)]
pub fn safe_trial(args: &[String]) -> String {
    let [entry, field] = args else {
        // What can be read in its window.
        let all = safe::window().and_then(|w| uia::Uia::new().ok()?.things(w).ok()).unwrap_or_default();
        return all.iter().map(|t| format!("{:?} {:?}\n", t.kind, t.name)).collect();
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

/// For `examples/password.rs` only: which window asks for a password now, and whether its field is found. No name is told.
#[cfg(all(windows, debug_assertions))]
#[doc(hidden)]
pub fn password_trial() -> String {
    let Some(w) = win::password_window() else { return "nothing asks for a password".into() };
    let field = uia::Uia::new().and_then(|u| u.find(w, "password", None));
    let field = match field {
        Ok(Some(t)) => format!("found, enabled {}, off the screen {}", t.enabled, t.offscreen),
        Ok(None) => "none".into(),
        Err(e) => e.text,
    };
    format!("{} ({}), field: {field}", w.program(), w.class())
}

/// For `tests/window.rs` only: what is in the windows of this very process, which may be read without a permission, and what
/// pressing and choosing does there.
#[cfg(all(target_os = "macos", debug_assertions))]
#[doc(hidden)]
pub fn own_window_trial(title: &str) -> Result<(), String> {
    fn same<T: PartialEq + std::fmt::Debug>(what: &str, a: T, b: T) -> Result<(), String> {
        if a == b { Ok(()) } else { Err(format!("{what}: {a:?} instead of {b:?}")) }
    }
    let told = |e: scripts_core::engine::ActError| e.text;
    let u = uia::Uia::new().map_err(told)?;
    let w = win::of_program(std::process::id()).into_iter().find(|w| w.title() == title).ok_or("the window is not found")?;
    same("again the same window", win::of_program(std::process::id()).contains(&w), true)?;
    same("it is there", (w.exists(), w.visible(), w.pid()), (true, true, std::process::id()))?;
    let get = |kind: &str, name: Option<&str>| u.find(w, kind, name).map_err(told)?.ok_or(format!("no {kind} {name:?}: {:?}", u.things(w).map(|t| t.iter().map(|t| (t.kind, t.name.clone())).collect::<Vec<_>>()).unwrap_or_default()));
    let name = get("field", Some("name"))?;
    same("the text of the field", name.text().map_err(told)?, "Made-up".into())?;
    same("focus", name.focus().is_ok(), true)?;
    let secret = get("password", None)?;
    same("a password is not read", (secret.password, secret.text().is_err(), secret.written()), (true, true, None))?;
    same("only whether there is anything in it", secret.filled(), Some(true))?;
    same("a disabled button", get("button", Some("Not now"))?.enabled, false)?;
    let b = get("button", Some("Save"))?;
    let (x, y) = b.middle().ok_or("the button has no place")?;
    same("the button is in the window", u.things(w).map_err(told)?.iter().any(|t| t.kind == uia::BUTTON && !t.offscreen), true)?;
    same("a place", x > -20_000 && y > -20_000, true)?;
    same("pressing", b.press(), true)?;
    same("what it has done", get("item", Some("Saved 1"))?.name, "Saved 1".into())?;
    // Letters of the keyboard that is set.
    let keys = input::parse("Cmd+S").map_err(told)?;
    same("a key", (keys.len(), keys[0], input::key_of('s').map(|k| k.1), input::key_of('S').map(|k| k.1)), (2, 55, Some(false), Some(true)))?;
    w.close();
    for _ in 0..40 {
        if !w.visible() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Err("the window did not close".into())
}
