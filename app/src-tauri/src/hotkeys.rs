//! Global hotkeys: the emergency stop, opening the window, and the scripts' own.

use std::str::FromStr;

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::state::AppState;
use crate::windows;

fn parse(combo: &str) -> Option<Shortcut> {
    let parts: Vec<&str> = combo.split('+').map(|p| if p == "win" || p == "cmd" { "super" } else { p }).collect();
    Shortcut::from_str(&parts.join("+")).ok()
}

pub fn register(app: &AppHandle) {
    let st = app.state::<AppState>();
    let s = st.settings.lock().clone();
    let mut wanted = vec![("stop".to_string(), s.hotkey_stop, true), ("open".to_string(), s.hotkey_open, true)];
    for id in st.engine.library.ids() {
        wanted.push((id.clone(), st.engine.library.prefs(&id).hotkey, false));
    }
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut taken = Vec::new();
    for (id, combo, own) in wanted.into_iter().filter(|w| !w.1.is_empty()) {
        let name = id.clone();
        let ok = parse(&combo).is_some_and(|sc| {
            gs.on_shortcut(sc, move |app, _, ev| {
                if ev.state == ShortcutState::Pressed {
                    run(app, &id, own);
                }
            })
            .is_ok()
        });
        if !ok {
            taken.push(name);
        }
    }
    *st.hotkeys_taken.lock() = taken;
}

fn run(app: &AppHandle, what: &str, own: bool) {
    let (app, what) = (app.clone(), what.to_string());
    std::thread::spawn(move || match (own, what.as_str()) {
        (true, "stop") => {
            app.state::<AppState>().engine.stop_all();
            let _ = app.emit("stopped-all", ());
        }
        (true, _) => windows::open_main(&app, ""),
        (false, id) => start(&app, id, "hotkey"),
    });
}

/// Starts it, or if something is still needed for that, opens its page.
pub fn start(app: &AppHandle, id: &str, by: &str) {
    let st = app.state::<AppState>();
    let asks = st.engine.library.script(id).is_some_and(|s| s.has_inputs);
    if asks || st.engine.start(id, Value::Null, by).is_err() {
        windows::open_main(app, &format!("start/{id}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_is_valid() {
        let own = (1..=9).flat_map(|n| [format!("win+alt+{n}"), format!("ctrl+alt+{n}")]).chain((1..=12).map(|n| format!("ctrl+shift+f{n}")));
        for c in crate::settings::STOP.iter().chain(&crate::settings::OPEN).map(|s| s.to_string()).filter(|c| !c.is_empty()).chain(own) {
            assert!(parse(&c).is_some(), "{c}");
        }
    }
}
