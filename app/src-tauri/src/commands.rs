//! The commands the pages can call.

use std::path::PathBuf;

use perecix_desktop::updater;
use scripts_core::engine::{Answer, StartError};
use scripts_core::library::{Content, Prefs, Proposal, Script};
use scripts_core::meta::Meta;
use scripts_core::programs::Need;
use scripts_core::run::Run;
use scripts_core::stats::Entry;
use scripts_core::{inputs, now};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::state::{self, AppState, Info};
use crate::{admin, google, hotkeys, windows};

type S<'a> = State<'a, AppState>;

#[tauri::command]
pub fn get_info(app: AppHandle) -> Info {
    state::info(&app)
}

#[tauri::command(async)]
pub fn set_settings(app: AppHandle, patch: Value) -> Result<(), String> {
    let st = app.state::<AppState>();
    let new = st.settings.lock().patched(&patch)?;
    st.engine.ai_patience.store(new.ai_minutes * 60, std::sync::atomic::Ordering::Relaxed);
    *st.settings.lock() = new;
    st.save_settings();
    if patch.as_object().is_some_and(|o| o.keys().any(|k| k.starts_with("hotkey_"))) {
        hotkeys::register(&app);
    }
    if patch.get("tab").is_some() || patch.get("language").is_some() {
        perecix_tabs::window::apply(&app);
    }
    state::info_changed(&app);
    Ok(())
}

/// Another folder for the scripts; it counts from the next start.
#[tauri::command]
pub async fn choose_folder(app: AppHandle) -> Option<PathBuf> {
    let a = app.clone();
    let p = tauri::async_runtime::spawn_blocking(move || a.dialog().file().blocking_pick_folder()).await.ok()??.into_path().ok()?;
    let st = app.state::<AppState>();
    st.settings.lock().folder = p.to_string_lossy().into_owned();
    st.save_settings();
    state::info_changed(&app);
    Some(p)
}

/// Lets an AI program in or keeps it out; `None` forgets it.
#[tauri::command]
pub fn set_client(app: AppHandle, name: String, allowed: Option<bool>) {
    let st = app.state::<AppState>();
    {
        let mut s = st.settings.lock();
        match allowed {
            Some(a) => s.clients.iter_mut().filter(|c| c.name == name).for_each(|c| c.allowed = Some(a)),
            None => s.clients.retain(|c| c.name != name),
        }
    }
    st.save_settings();
    state::info_changed(&app);
}

#[tauri::command(async)]
pub fn get_autostart(app: AppHandle) -> bool {
    admin::autostart(&app)
}
#[tauri::command(async)]
pub fn set_autostart(app: AppHandle, st: S, on: bool) -> Result<(), String> {
    if admin::set_autostart(&app, on, &st.own) { Ok(()) } else { Err(st.tr("e_autostart")) }
}

// ---- Scripts

#[derive(Serialize)]
pub struct Listed {
    #[serde(flatten)]
    script: Script,
    missing: usize,
    /// The user has not said yet whether it may go to Drive.
    ask_drive: bool,
}

#[tauri::command(async)]
pub fn list_scripts(st: S) -> Vec<Listed> {
    let all = scripts_core::programs::Installed::read();
    st.engine
        .library
        .scripts()
        .into_iter()
        .map(|s| Listed { missing: scripts_core::programs::needs(&s.meta, &all, &s.prefs.paths).iter().filter(|n| !n.ok).count(), ask_drive: st.sync.scripts.undecided(&st.engine.library, &s.id), script: s })
        .collect()
}

#[derive(Serialize)]
pub struct Whole {
    #[serde(flatten)]
    script: Script,
    content: Content,
    /// What was approved, if that is not the same.
    approved: Option<Content>,
    needs: Vec<Need>,
    flow: Value,
    file: PathBuf,
    ask_drive: bool,
}

#[tauri::command(async)]
pub fn get_script(st: S, id: String) -> Option<Whole> {
    let l = &st.engine.library;
    let (script, content) = (l.script(&id)?, l.content(&id)?);
    Some(Whole {
        needs: st.engine.needs(&script.meta, &id),
        flow: st.engine.python.describe(&content).unwrap_or_else(|e| json!({ "steps": [], "error": e })),
        approved: l.approved(&id).map(|a| a.content).filter(|a| *a != content),
        file: l.file(&id),
        ask_drive: st.sync.scripts.undecided(l, &id),
        script,
        content,
    })
}

#[derive(Serialize)]
pub struct Looked {
    meta: Option<Meta>,
    meta_error: Option<String>,
    schema_error: Option<String>,
    flow: Value,
}

/// What the app reads out of a script that is just being written.
#[tauri::command(async)]
pub fn look_at(st: S, id: String, content: Content) -> Looked {
    let m = Meta::read(&id, &content.source);
    Looked {
        meta_error: m.as_ref().err().cloned(),
        meta: m.ok(),
        schema_error: inputs::schema(&content.schema).err(),
        flow: st.engine.python.describe(&content).unwrap_or_else(|e| json!({ "steps": [], "error": e })),
    }
}

/// What is wrong with these inputs.
#[tauri::command(async)]
pub fn check_inputs(schema: String, inputs: Value) -> Vec<inputs::Wrong> {
    inputs::check(&schema, &inputs).err().unwrap_or_default()
}

/// A new script with this content; its file gets a free name.
#[tauri::command(async)]
pub fn new_script(app: AppHandle, st: S, name: String, content: Content) -> Result<String, String> {
    let id = st.engine.library.free_id(&name);
    st.engine.library.write(&id, &content).map_err(|e| e.to_string())?;
    let _ = app.emit("scripts", ());
    Ok(id)
}

#[tauri::command(async)]
pub fn save_script(app: AppHandle, st: S, id: String, content: Content) -> Result<(), String> {
    st.engine.library.write(&id, &content).map_err(|e| e.to_string())?;
    let _ = app.emit("scripts", ());
    Ok(())
}

#[tauri::command(async)]
pub fn delete_script(app: AppHandle, st: S, id: String) -> Result<(), String> {
    st.engine.library.delete(&id).map_err(|e| e.to_string())?;
    st.sync.scripts.deleted(&id);
    st.sync.changed();
    hotkeys::register(&app);
    let _ = app.emit("scripts", ());
    Ok(())
}

/// The exact versions of its packages, for the user to see before approving.
#[tauri::command(async)]
pub fn lock_packages(st: S, id: String, content: Content) -> Result<String, String> {
    st.engine.python.lock(&Meta::read(&id, &content.source)?)
}

/// The user allows exactly this content. Only the main window can ask for it.
#[tauri::command(async)]
pub fn approve_script(app: AppHandle, window: tauri::Window, st: S, id: String, content: Content, lock: String, proposal: Option<String>) -> Result<(), String> {
    if window.label() != windows::MAIN {
        return Err("only in the main window".into());
    }
    inputs::schema(&content.schema)?;
    st.engine.library.approve(&id, &content, lock)?;
    if let Some(p) = proposal {
        st.engine.library.drop_proposal(&p);
    }
    let _ = app.emit("scripts", ());
    Ok(())
}

#[tauri::command(async)]
pub fn set_prefs(app: AppHandle, st: S, id: String, mut prefs: Prefs) -> Result<(), String> {
    let before = st.engine.library.prefs(&id);
    // Only by its own command.
    prefs.local_only = before.local_only;
    st.engine.library.set_prefs(&id, &prefs).map_err(|e| e.to_string())?;
    if before.hotkey != prefs.hotkey {
        hotkeys::register(&app);
        state::info_changed(&app);
    }
    let _ = app.emit("scripts", ());
    Ok(())
}

/// The user shows where a missing program is.
#[tauri::command]
pub async fn choose_program(app: AppHandle, id: String, program: String) -> Option<PathBuf> {
    let a = app.clone();
    let p = tauri::async_runtime::spawn_blocking(move || {
        let d = a.dialog().file();
        let d = if cfg!(windows) { d.add_filter("exe", &["exe", "cmd", "bat"]) } else { d.set_directory("/Applications") };
        d.blocking_pick_file()
    }).await.ok()??.into_path().ok()?;
    let st = app.state::<AppState>();
    let mut prefs = st.engine.library.prefs(&id);
    prefs.paths.insert(program, p.to_string_lossy().into_owned());
    st.engine.library.set_prefs(&id, &prefs).ok()?;
    let _ = app.emit("scripts", ());
    Some(p)
}

/// A file or a folder for a field of a form.
#[tauri::command]
pub async fn choose_path(app: AppHandle, folder: bool) -> Option<PathBuf> {
    let f = move || {
        let d = app.dialog().file();
        if folder { d.blocking_pick_folder() } else { d.blocking_pick_file() }
    };
    tauri::async_runtime::spawn_blocking(f).await.ok()??.into_path().ok()
}

#[tauri::command(async)]
pub fn list_proposals(st: S) -> Vec<Proposal> {
    st.engine.library.proposals()
}
#[tauri::command(async)]
pub fn drop_proposal(app: AppHandle, st: S, id: String) {
    st.engine.library.drop_proposal(&id);
    let _ = app.emit("scripts", ());
}

// ---- Google Drive

#[tauri::command]
pub fn get_sync(st: S) -> google::Status {
    st.sync.status()
}
#[tauri::command]
pub async fn sign_in(app: AppHandle) -> Result<(), String> {
    google::sign_in(&app).await
}
#[tauri::command]
pub async fn sign_out(app: AppHandle) {
    google::sign_out(&app).await;
}
#[tauri::command]
pub fn sync_now(st: S) {
    st.sync.changed();
}

/// The code for the other computers. Only the main window shows it.
#[tauri::command(async)]
pub fn get_sync_code(app: AppHandle, window: tauri::Window) -> String {
    if window.label() == windows::MAIN { google::code(&app) } else { String::new() }
}
#[tauri::command]
pub async fn use_sync_code(app: AppHandle, code: String) -> Result<(), String> {
    google::use_code(&app, &code).await
}
#[tauri::command]
pub async fn restart_sync(app: AppHandle) -> Result<(), String> {
    google::start_again(&app).await
}

/// The user starts the syncing: these scripts stay on this computer, the others may go.
#[tauri::command(async)]
pub fn choose_sync(app: AppHandle, st: S, stay: Vec<String>) -> Result<(), String> {
    st.sync.scripts.choose(&st.engine.library, &stay).map_err(|e| e.to_string())?;
    st.sync.changed();
    let _ = app.emit("sync", st.sync.status());
    let _ = app.emit("scripts", ());
    Ok(())
}

#[tauri::command(async)]
pub fn set_local_only(app: AppHandle, st: S, id: String, on: bool) -> Result<(), String> {
    let mut p = st.engine.library.prefs(&id);
    if p.local_only != on || st.sync.scripts.undecided(&st.engine.library, &id) {
        p.local_only = on;
        st.engine.library.set_prefs(&id, &p).map_err(|e| e.to_string())?;
        st.sync.scripts.local_only(&id, on);
        st.sync.changed();
    }
    let _ = app.emit("scripts", ());
    Ok(())
}

// ---- Runs

#[tauri::command(async)]
pub fn start_script(app: AppHandle, st: S, id: String, inputs: Value) -> Result<String, StartError> {
    let run = st.engine.start(&id, inputs.clone(), "you")?;
    if inputs.as_object().is_some_and(|o| !o.is_empty()) {
        let mut p = st.engine.library.prefs(&id);
        p.last_inputs = Some(inputs);
        let _ = st.engine.library.set_prefs(&id, &p);
    }
    perecix_tabs::window::hide_panel(&app);
    Ok(run)
}

#[tauri::command(async)]
pub fn try_script(window: tauri::Window, st: S, id: String, content: Content, inputs: Value) -> Result<String, StartError> {
    if window.label() != windows::MAIN {
        return Err(StartError::NotApproved);
    }
    st.engine.try_out(&id, content, inputs)
}

#[tauri::command(async)]
pub fn list_runs(st: S) -> Vec<Run> {
    st.engine.runs()
}
#[tauri::command(async)]
pub fn get_run(st: S, id: String) -> Option<Run> {
    st.engine.run(&id)
}
#[tauri::command(async)]
pub fn stop_run(st: S, id: String) {
    st.engine.stop(&id);
}
#[tauri::command(async)]
pub fn stop_all(st: S) {
    st.engine.stop_all();
}
#[tauri::command(async)]
pub fn pause_run(st: S, id: String, on: bool) {
    st.engine.pause(&id, on);
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum How {
    Done,
    Retry,
    GiveUp,
}

#[tauri::command(async)]
pub fn answer_run(st: S, id: String, step: String, how: How, result: Option<Value>) -> Result<(), String> {
    let a = match how {
        How::Done => Answer::Done(result.unwrap_or(json!({}))),
        How::Retry => Answer::Retry,
        How::GiveUp => Answer::GiveUp,
    };
    st.engine.answer(&id, &step, "you", a)
}
#[tauri::command(async)]
pub fn take_run(st: S, id: String, step: String) {
    st.engine.take(&id, &step);
}
#[tauri::command(async)]
pub fn hand_over_run(st: S, id: String, step: String) -> Result<(), String> {
    st.engine.hand_over(&id, &step)
}

#[tauri::command(async)]
pub fn get_stats(st: S, days: u64) -> Vec<Entry> {
    st.engine.stats.since(if days == 0 { 0 } else { now().saturating_sub(days * 86_400) })
}

// ---- The rest

#[tauri::command]
pub fn prepare_python(app: AppHandle) {
    state::python_ready(app);
}

/// On Windows opened by the Explorer, so what opens has the user's ordinary rights.
pub fn open(target: &str) {
    // A trial opens nothing: it writes down what it would.
    #[cfg(feature = "drive")]
    if let Some(d) = std::env::var_os("PERECIX_SCRIPTS_DATA") {
        let _ = std::fs::write(PathBuf::from(d).join("opened.txt"), target);
        return;
    }
    #[cfg(windows)]
    let _ = std::process::Command::new(r"C:\Windows\explorer.exe").arg(target).spawn();
    #[cfg(not(windows))]
    let _ = std::process::Command::new("/usr/bin/open").arg(target).spawn();
}

#[tauri::command(async)]
pub fn open_folder(st: S) {
    open(&st.engine.library.folder().to_string_lossy());
}

/// How this app stands with Perecix Safe.
#[tauri::command(async)]
pub fn get_safe(st: S) -> Value {
    st.safe.state()
}

/// The user decides about it in the Safe; this waits for that.
#[tauri::command]
pub async fn connect_safe(app: AppHandle) -> Result<Value, String> {
    let safe = app.state::<AppState>().safe.clone();
    tauri::async_runtime::spawn_blocking(move || safe.connect()).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cancel_safe(st: S) {
    st.safe.cancel();
}

/// The Safe's window, for the user to unlock it.
#[tauri::command(async)]
pub fn show_safe() {
    #[cfg(not(windows))]
    let _ = scripts_desk::open_from_start("Perecix Safe");
    #[cfg(windows)]
    if let Some((_, id)) = scripts_desk::start_menu().into_iter().find(|(name, _)| name == "Perecix Safe") {
        open(&format!("shell:AppsFolder\\{id}"));
    }
}

/// Whether the app may use the windows of other programs. Only a Mac asks the user about that.
#[tauri::command(async)]
pub fn get_trusted() -> bool {
    scripts_desk::trusted()
}
/// The system asks, and puts the app into its list, where the user can turn it on.
#[tauri::command]
pub fn ask_for_trust() {
    #[cfg(target_os = "macos")]
    {
        scripts_desk::ask_for_trust();
        open("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility");
    }
}

/// The file in VS Code. Never by its extension: that would run it.
#[tauri::command(async)]
pub fn open_editor(st: S, id: String) {
    if let Some(f) = st.engine.library.content(&id).map(|_| st.engine.library.file(&id)) {
        open(&format!("vscode://file/{}", f.to_string_lossy().replace('\\', "/").trim_start_matches('/').replace(' ', "%20")));
    }
}

#[tauri::command(async)]
pub fn open_link(url: String) {
    if scripts_core::meta::host(&url).is_some() && !url.contains(['"', ' ', '\n']) {
        open(&url);
    }
}

#[tauri::command(async)]
pub fn open_main(app: AppHandle, route: String) {
    perecix_tabs::window::hide_panel(&app);
    windows::open_main(&app, &route);
}

fn update_text(app: &AppHandle, e: updater::Error) -> String {
    let st = app.state::<AppState>();
    match e {
        updater::Error::Check => st.tr("e_update_check"),
        updater::Error::Nothing => st.tr("e_update_none"),
        updater::Error::Install(why) => format!("{} ({why})", st.tr("e_update_install")),
    }
}
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<updater::UpdateInfo>, String> {
    updater::check(&app).await.map_err(|e| update_text(&app, e))
}
#[tauri::command]
pub fn update_pending(app: AppHandle) -> Option<updater::UpdateInfo> {
    updater::pending(&app)
}
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    updater::install(app.clone()).await.map_err(|e| update_text(&app, e))
}
#[tauri::command]
pub fn quit(app: AppHandle) {
    app.exit(0);
}
