//! The tab at the edge of the screen, with a panel: the favourite scripts, what runs, the stop button. The windows are made
//! by `perecix-tabs`, the same way in every Perecix app.

use perecix_tabs::window::{self, Host, Look, Part, Spot};
use tauri::{AppHandle, Manager, WebviewUrl};

use crate::state::{self, AppState};

struct Tab;

impl Host for Tab {
    fn spot(&self, app: &AppHandle) -> Spot {
        app.state::<AppState>().settings.lock().tab.clone()
    }
    fn keep(&self, app: &AppHandle, spot: Spot) {
        set(app, spot);
    }
    fn page(&self, part: Part) -> WebviewUrl {
        let view = match part {
            Part::Tab => window::TAB,
            Part::Panel => window::PANEL,
        };
        WebviewUrl::App(format!("index.html#{view}").into())
    }
    fn title(&self, app: &AppHandle, part: Part) -> String {
        if part == Part::Tab { app.state::<AppState>().tr("tab_name") } else { "Perecix Scripts".into() }
    }
    fn width(&self) -> f64 {
        330.0
    }
}

pub fn start(app: &AppHandle) -> tauri::Result<()> {
    #[cfg(feature = "drive")]
    let dir = Some(app.state::<AppState>().own.join("tabs"));
    #[cfg(not(feature = "drive"))]
    let dir = perecix_tabs::folder();
    let Some(dir) = dir else { return Ok(()) };
    window::start(app, dir, "scripts", 3, Tab)
}

pub fn set(app: &AppHandle, spot: Spot) {
    let st = app.state::<AppState>();
    st.settings.lock().tab = spot;
    st.save_settings();
    window::apply(app);
    state::info_changed(app);
}

#[tauri::command]
pub fn tab_look(app: AppHandle) -> Look {
    window::look(&app)
}
#[tauri::command]
pub fn tab_drag_start(app: AppHandle) {
    window::drag_start(&app);
}
#[tauri::command]
pub fn tab_drag_end(app: AppHandle) {
    window::drag_end(&app);
}
#[tauri::command]
pub fn tab_toggle(app: AppHandle) {
    window::toggle(&app);
}
#[tauri::command]
pub fn tab_close(app: AppHandle) {
    window::hide_panel(&app);
}
#[tauri::command]
pub fn tab_height(app: AppHandle, h: f64) {
    window::panel_height(&app, h);
}
