//! The main window, and the bar at the top of the screen that says that a script waits for the user.

use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::page;
use crate::state::AppState;

pub const MAIN: &str = "main";
pub const BAR: &str = "bar";
const BAR_WIDTH: f64 = 620.0;
/// A trial on somebody's Mac does not take the keyboard at every page it opens.
pub const QUIET: bool = cfg!(all(target_os = "macos", feature = "drive"));

pub fn open_main(app: &AppHandle, route: &str) {
    in_dock(app, !QUIET);
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.unminimize();
        let _ = w.show();
        if !QUIET {
            let _ = w.set_focus();
        }
        if !route.is_empty() {
            let _ = w.emit_to(MAIN, "navigate", route);
        }
        return;
    }
    let (app, url) = (app.clone(), format!("index.html#main/{route}"));
    // On a separate thread: on Windows creating a window from an event handler can get stuck.
    std::thread::spawn(move || {
        if let Ok(w) = WebviewWindowBuilder::new(&app, MAIN, WebviewUrl::App(url.into())).title("Perecix Scripts").inner_size(1240.0, 780.0).min_inner_size(900.0, 560.0).center().focused(!QUIET).build() {
            if !QUIET {
                let _ = w.set_focus();
            }
            #[cfg(target_os = "macos")]
            w.on_window_event(move |ev| {
                if let tauri::WindowEvent::Destroyed = ev {
                    closed(&app, MAIN);
                }
            });
        }
    });
}

/// On a Mac the app is in the Dock and among the programs to switch to only while its main window, or one of a script, is open.
pub fn in_dock(_app: &AppHandle, _yes: bool) {
    #[cfg(target_os = "macos")]
    let _ = _app.set_activation_policy(if _yes { tauri::ActivationPolicy::Regular } else { tauri::ActivationPolicy::Accessory });
}

/// This window is not there any more.
pub fn closed(app: &AppHandle, label: &str) {
    if !app.webview_windows().keys().any(|l| l != label && (l == MAIN || page::is_page(l))) {
        in_dock(app, false);
    }
}

static ONE: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

/// Shows the bar if a script waits for the user; `maybe`: one has just begun to. Its page hides what is not there any more.
pub fn bar(app: &AppHandle, maybe: bool) {
    if !maybe || !app.state::<AppState>().settings.lock().bar {
        return;
    }
    let _one = ONE.lock();
    if app.get_webview_window(BAR).is_some() {
        return;
    }
    let title = app.state::<AppState>().tr("bar_name");
    // It never takes the keyboard: the user may be typing something else.
    let _ = WebviewWindowBuilder::new(app, BAR, WebviewUrl::App("index.html#bar".into()))
        .title(title)
        .inner_size(BAR_WIDTH, 60.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build();
}

/// The bar's page tells how tall it is; with 0 there is nothing on it.
#[tauri::command(async)]
pub fn bar_height(app: AppHandle, h: f64) {
    let Some(w) = app.get_webview_window(BAR) else { return };
    if h < 1.0 {
        hide(&w);
        return;
    }
    let _ = w.set_size(LogicalSize::new(BAR_WIDTH, h.min(500.0)));
    if let Ok(Some(m)) = app.primary_monitor() {
        let k = m.scale_factor();
        let (at, size) = (m.position().to_logical::<f64>(k), m.size().to_logical::<f64>(k));
        let _ = w.set_position(LogicalPosition::new(at.x + (size.width - BAR_WIDTH) / 2.0, at.y + 14.0));
    }
    if !w.is_visible().unwrap_or(false) {
        show_quietly(&w);
    }
}

/// Without taking the keyboard from the program in use.
fn show_quietly(w: &tauri::WebviewWindow) {
    #[cfg(windows)]
    if let Ok(h) = w.hwnd() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};
        unsafe { ShowWindow(h.0 as _, SW_SHOWNOACTIVATE) };
        return;
    }
    #[cfg(target_os = "macos")]
    {
        use objc2::rc::Retained;
        use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior as B};
        let v = w.clone();
        let _ = w.run_on_main_thread(move || {
            if let Some(n) = v.ns_window().ok().and_then(|p| unsafe { Retained::retain(p.cast::<NSWindow>()) }) {
                // Over full screen programs too, on every desktop.
                n.setCollectionBehavior(B::CanJoinAllSpaces | B::FullScreenAuxiliary | B::Stationary | B::IgnoresCycle);
                n.orderFrontRegardless();
            }
        });
        return;
    }
    #[allow(unreachable_code)]
    let _ = w.show();
}

/// Tauri does not know about a window shown by `show_quietly`, and would leave it there: empty, but in the way of the mouse.
fn hide(w: &tauri::WebviewWindow) {
    let _ = w.hide();
    #[cfg(windows)]
    if let Ok(h) = w.hwnd() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
        unsafe { ShowWindow(h.0 as _, SW_HIDE) };
    }
}

/// A message of a script, on the same bar.
pub fn tell(app: &AppHandle, script: String, text: String) {
    bar(app, true);
    let app = app.clone();
    std::thread::spawn(move || {
        // Its page may be loading yet.
        if !app.get_webview_window(BAR).and_then(|w| w.is_visible().ok()).unwrap_or(false) {
            std::thread::sleep(std::time::Duration::from_millis(1200));
        }
        let _ = app.emit_to(BAR, "tell", (script, text));
    });
}
