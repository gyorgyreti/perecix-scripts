//! The app's shared state.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use scripts_core::engine::Engine;
use scripts_core::python;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::google::Sync;
use crate::i18n::{t, Lang};
use crate::page::Pages;
use crate::settings::Settings;

#[derive(Clone, Default, Serialize)]
pub struct PythonState {
    pub ready: bool,
    /// It is being downloaded.
    pub busy: bool,
    pub error: String,
}

pub struct AppState {
    pub engine: Arc<Engine>,
    pub settings: Mutex<Settings>,
    /// Which hotkeys can't be reserved, because another program uses them: `stop`, `open`, or the id of a script.
    pub hotkeys_taken: Mutex<Vec<String>>,
    /// The AI programs connected now.
    pub ais: Mutex<Vec<String>>,
    pub python: Mutex<PythonState>,
    pub sync: Sync,
    /// What reads from Perecix Safe.
    pub safe: scripts_desk::Reader,
    /// The windows of the scripts' own.
    pub pages: Pages,
    pub home: PathBuf,
    /// On Windows only administrators can write it, on a Mac only the user can open it.
    pub own: PathBuf,
}

/// What the windows see of the state.
#[derive(Clone, Serialize)]
pub struct Info {
    pub version: String,
    pub platform: &'static str,
    pub lang: &'static str,
    pub hotkeys_taken: Vec<String>,
    pub settings: Settings,
    pub folder: PathBuf,
    pub connected: Vec<String>,
    pub python: PythonState,
    pub python_version: &'static str,
    /// What an AI program has to start to connect.
    pub mcp_command: PathBuf,
}

impl AppState {
    pub fn save_settings(&self) {
        let s = self.settings.lock().clone();
        let _ = scripts_core::write_json(&self.own.join("settings.json"), &s);
    }
    pub fn lang(&self) -> Lang {
        Lang::resolve(&self.settings.lock().language)
    }
    pub fn tr(&self, key: &str) -> String {
        t(self.lang(), key).to_string()
    }
}

pub fn info(app: &AppHandle) -> Info {
    let st = app.state::<AppState>();
    let settings = st.settings.lock().clone();
    let hotkeys_taken = st.hotkeys_taken.lock().clone();
    let (connected, python) = (st.ais.lock().clone(), st.python.lock().clone());
    Info {
        version: app.package_info().version.to_string(),
        platform: std::env::consts::OS,
        lang: st.lang().code(),
        hotkeys_taken,
        folder: st.engine.library.folder().into(),
        settings,
        connected,
        python,
        python_version: python::VERSION,
        mcp_command: std::env::current_exe().unwrap_or_default().with_file_name(if cfg!(windows) { "perecix-scripts-mcp.exe" } else { "perecix-scripts-mcp" }),
    }
}

/// The state or the settings have changed: refreshes the windows and the tray.
pub fn info_changed(app: &AppHandle) {
    let _ = app.emit("info", info(app));
    crate::menus::refresh_tray(app);
}

/// Other programs change the scripts too: looks at their files, and keeps the computer awake while something runs.
pub fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        let mut before = Vec::new();
        for n in 0u64.. {
            std::thread::sleep(Duration::from_millis(1500));
            let st = app.state::<AppState>();
            let mut now: Vec<_> = std::fs::read_dir(st.engine.library.folder())
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| Some((e.file_name(), e.metadata().ok()?.modified().ok()?)))
                .collect();
            now.sort();
            if n > 0 && now != before {
                st.sync.changed();
                let _ = app.emit("scripts", ());
            }
            before = now;
            #[cfg(target_os = "macos")]
            scripts_desk::stay_awake(st.engine.busy());
            #[cfg(windows)]
            if n % 20 == 0 && st.engine.busy() {
                use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
                // With the display off there is nothing to click on.
                unsafe { SetThreadExecutionState(ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED) };
            }
        }
    });
}

/// Python is downloaded at the first start.
pub fn python_ready(app: AppHandle) {
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        {
            let mut p = st.python.lock();
            if p.busy {
                return;
            }
            *p = PythonState { busy: true, ..PythonState::default() };
        }
        info_changed(&app);
        let r = st.engine.python.ready(python::VERSION);
        *st.python.lock() = PythonState { ready: r.is_ok(), busy: false, error: r.err().unwrap_or_default() };
        info_changed(&app);
    });
}
