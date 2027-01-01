//! The start of the app: its folders, the scripts, the tray icon, the hotkeys, the tab, updating.

use std::path::PathBuf;

use parking_lot::Mutex;
use perecix_desktop::{autostart, updater};
use scripts_core::engine::Engine;
use scripts_core::library::Library;
use scripts_core::python::Python;
use scripts_desk::Desk;
use tauri::Manager;

use crate::google::{self, Sync};
use crate::host::App;
use crate::settings::Settings;
use crate::state::AppState;
use crate::{admin, ais, commands, hotkeys, menus, page, state, tab, windows};

struct Folders {
    python: PathBuf,
    own: PathBuf,
    home: PathBuf,
}

/// For tests only: everything in the folder of the trial.
#[cfg(feature = "drive")]
fn folders(_: &tauri::AppHandle) -> Result<Folders, Box<dyn std::error::Error>> {
    let d = PathBuf::from(std::env::var_os("PERECIX_SCRIPTS_DATA").expect("PERECIX_SCRIPTS_DATA: the folder of this trial"));
    std::fs::create_dir_all(d.join("home"))?;
    Ok(Folders { python: d.join("python"), own: d.join("own"), home: d.join("home") })
}
#[cfg(not(feature = "drive"))]
fn folders(app: &tauri::AppHandle) -> Result<Folders, Box<dyn std::error::Error>> {
    let (python, own) = admin::folders()?;
    Ok(Folders { python, own, home: app.path().home_dir()? })
}

/// uv is installed with the app.
fn uv(app: &tauri::AppHandle) -> PathBuf {
    #[cfg(feature = "drive")]
    if let Some(p) = std::env::var_os("PERECIX_SCRIPTS_UV") {
        return p.into();
    }
    if cfg!(target_os = "macos") {
        // Programs are beside the app's own in its folder, where they are signed too.
        return std::env::current_exe().unwrap_or_default().with_file_name("uv");
    }
    app.path().resource_dir().unwrap_or_default().join("uv.exe")
}

fn fixed_python() -> Option<PathBuf> {
    if cfg!(feature = "drive") { std::env::var_os("PERECIX_SCRIPTS_PYTHON").map(PathBuf::from) } else { None }
}

fn commands_of_the_windows() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + std::marker::Sync + 'static {
    tauri::generate_handler![
        commands::get_info,
        commands::set_settings,
        commands::choose_folder,
        commands::set_client,
        commands::get_autostart,
        commands::set_autostart,
        commands::list_scripts,
        commands::get_script,
        commands::look_at,
        commands::check_inputs,
        commands::new_script,
        commands::save_script,
        commands::delete_script,
        commands::lock_packages,
        commands::approve_script,
        commands::set_prefs,
        commands::choose_program,
        commands::get_sync,
        commands::sign_in,
        commands::sign_out,
        commands::sync_now,
        commands::choose_sync,
        commands::get_sync_code,
        commands::use_sync_code,
        commands::restart_sync,
        commands::set_local_only,
        commands::list_proposals,
        commands::drop_proposal,
        commands::start_script,
        commands::try_script,
        commands::list_runs,
        commands::get_run,
        commands::stop_run,
        commands::stop_all,
        commands::pause_run,
        commands::answer_run,
        commands::take_run,
        commands::hand_over_run,
        commands::get_stats,
        commands::prepare_python,
        commands::open_folder,
        commands::open_editor,
        commands::show_safe,
        commands::get_safe,
        commands::connect_safe,
        commands::cancel_safe,
        commands::get_trusted,
        commands::ask_for_trust,
        commands::open_link,
        commands::choose_path,
        commands::open_main,
        commands::update_check,
        commands::update_pending,
        commands::update_install,
        commands::quit,
        page::show_page,
        windows::bar_height,
        tab::tab_look,
        tab::tab_drag_start,
        tab::tab_drag_end,
        tab::tab_toggle,
        tab::tab_close,
        tab::tab_height,
    ]
}

pub fn run() {
    admin::clean_environment();
    #[allow(unused_mut)]
    let mut context = tauri::generate_context!();
    // Beside the user's own running one.
    #[cfg(feature = "drive")]
    {
        context.config_mut().identifier += ".test";
    }
    let builder = tauri::Builder::default();
    #[cfg(not(windows))]
    let builder = builder.plugin(autostart::plugin(admin::NAME));
    let commands = commands_of_the_windows();
    builder
        .plugin(tauri_plugin_single_instance::init(|app, _, _| windows::open_main(app, "")))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .on_menu_event(|app, ev| menus::on_event(app, ev.id().as_ref()))
        .setup(|app| {
            let h = app.handle().clone();
            // Its icon is in the Dock only while its main window is open.
            #[cfg(target_os = "macos")]
            {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
                scripts_desk::prepare();
            }
            let f = folders(&h)?;
            std::fs::create_dir_all(&f.own)?;
            let settings = Settings::load(&f.own.join("settings.json"));
            let library = Library::new(&settings.folder(&f.home), &f.own)?;
            let python = Python::new(&f.python, uv(&h), fixed_python())?;
            // A trial never asks the user's own Safe.
            #[cfg(feature = "drive")]
            let safe = Some(std::env::var("PERECIX_SAFE_APPS").unwrap_or_else(|_| "nobody".into()));
            #[cfg(not(feature = "drive"))]
            let safe = None;
            let desk = std::sync::Arc::new(Desk::new(safe));
            let safe = desk.safe();
            let engine = Engine::new(library, python, f.own.clone(), Box::new(App { app: h.clone(), desk }))?;
            engine.ai_patience.store(settings.ai_minutes * 60, std::sync::atomic::Ordering::Relaxed);
            app.manage(AppState { engine, settings: Mutex::new(settings), hotkeys_taken: Mutex::default(), ais: Mutex::default(), python: Mutex::default(), sync: Sync::new(&f.own), safe, pages: page::Pages::default(), home: f.home, own: f.own });
            app.manage(updater::Pending::default());
            hotkeys::register(&h);
            menus::build_tray(&h)?;
            state::watch(h.clone());
            google::start(&h);
            state::python_ready(h.clone());
            ais::listen(h.clone());
            updater::spawn(h.clone());
            tab::start(&h)?;
            #[cfg(feature = "drive")]
            crate::drive::start(&h);
            if !std::env::args().any(|a| a == autostart::ARG) {
                windows::open_main(&h, "");
            }
            Ok(())
        })
        .register_uri_scheme_protocol(page::SCHEME, |c, r| page::serve(c.app_handle(), c.webview_label(), &r))
        // The window of a script gets nothing from the app.
        .invoke_handler(move |i| {
            if page::is_page(i.message.webview_ref().label()) {
                i.resolver.reject("not allowed");
                return true;
            }
            commands(i)
        })
        .build(context)
        .expect("Perecix Scripts did not start")
        .run(|app, ev| match ev {
            // Closing the windows does not quit: the app goes on running in the tray.
            tauri::RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
            // Its icon in the Dock, or it is started again.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => windows::open_main(app, ""),
            tauri::RunEvent::Exit => {
                if let Some(st) = app.try_state::<AppState>() {
                    st.engine.stop_all();
                }
            }
            _ => {}
        });
}
