//! The tray icon with its menu.

use scripts_core::run::State;
use tauri::menu::{CheckMenuItemBuilder, Menu, MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::state::AppState;
use crate::{hotkeys, tab, windows};

const TRAY: &str = "main";

fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let st = app.state::<AppState>();
    let s = st.settings.lock().clone();
    let mut m = MenuBuilder::new(app).text("open", st.tr("open")).separator();
    let favorites: Vec<_> = st.engine.library.scripts().into_iter().filter(|s| s.prefs.favorite).take(8).collect();
    for f in &favorites {
        m = m.text(format!("script:{}", f.id), &f.meta.name);
    }
    if !favorites.is_empty() {
        m = m.separator();
    }
    m.item(&MenuItemBuilder::with_id("stop", st.tr("stop_all")).enabled(st.engine.busy()).build(app)?)
        .item(&CheckMenuItemBuilder::with_id("tab", st.tr("tab")).checked(s.tab.visible).build(app)?)
        .separator()
        .text("quit", st.tr("quit"))
        .build()
}

pub fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    // In the menu bar of a Mac only its shape counts: the system colours it.
    #[cfg(target_os = "macos")]
    let tray = TrayIconBuilder::with_id(TRAY).icon_templated(tauri::include_image!("icons/tray-mac.png"));
    #[cfg(not(target_os = "macos"))]
    let tray = TrayIconBuilder::with_id(TRAY).icon(tauri::include_image!("icons/32x32.png"));
    tray
        .menu(&menu(app)?)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                windows::open_main(tray.app_handle(), "");
            }
        })
        .build(app)?;
    refresh_tray(app);
    Ok(())
}

pub fn refresh_tray(app: &AppHandle) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(tray) = a.tray_by_id(TRAY) else { return };
        let st = a.state::<AppState>();
        let runs = st.engine.runs();
        let going: Vec<_> = runs.iter().filter(|r| !r.state.over() && r.parent.is_none()).collect();
        let waiting = going.iter().filter(|r| r.state == State::You).count();
        let mut tip = "Perecix Scripts".to_string();
        if !going.is_empty() {
            tip += &format!(" ({} {}", going.len(), st.tr("running"));
            if waiting > 0 {
                tip += &format!(", {} {}", waiting, st.tr("waiting"));
            }
            tip += ")";
        }
        let _ = tray.set_tooltip(Some(tip));
        if let Ok(m) = menu(&a) {
            let _ = tray.set_menu(Some(m));
        }
    });
}

pub fn on_event(app: &AppHandle, id: &str) {
    let app = app.clone();
    let id = id.to_string();
    std::thread::spawn(move || match id.as_str() {
        "open" => windows::open_main(&app, ""),
        "stop" => app.state::<AppState>().engine.stop_all(),
        "tab" => {
            let mut spot = app.state::<AppState>().settings.lock().tab.clone();
            spot.visible = !spot.visible;
            tab::set(&app, spot);
        }
        "quit" => app.exit(0),
        _ => {
            if let Some(s) = id.strip_prefix("script:") {
                hotkeys::start(&app, s, "you");
            }
        }
    });
}
