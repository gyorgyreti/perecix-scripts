//! What the app does while the scripts run.

use std::sync::Arc;

use scripts_core::engine::{Act, ActError, Host, Identity};
use scripts_core::run::{Run, State};
use scripts_desk::Desk;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;
use crate::{menus, page, windows};

pub struct App {
    pub app: AppHandle,
    pub desk: Arc<Desk>,
}

impl Host for App {
    fn act(&self, act: &Act, what: &str, data: &Value) -> Result<Value, ActError> {
        if what == "notify" {
            windows::tell(&self.app, act.meta().name.clone(), data["text"].as_str().unwrap_or_default().into());
            return Ok(Value::Null);
        }
        if what == "page.show" {
            return page::show(&self.app, act, data);
        }
        self.desk.act(act, what, data)
    }
    fn step_over(&self, run: &str, step: &str, failed: bool) {
        self.desk.step_over(run, step, failed);
    }
    fn run_begins(&self, run: &str, who: Option<&Identity>, source: &str, entries: Vec<String>) {
        self.desk.run_begins(run, who, source, entries);
    }
    fn run_over(&self, run: &Run) {
        self.desk.run_over(&run.id);
        page::over(&self.app, &run.id);
        let _ = self.app.emit("scripts", ());
    }
    fn changed(&self, run: &Run) {
        let _ = self.app.emit("run", &run.id);
        // Not from here: this is called while the engine works.
        let (app, waits, id) = (self.app.clone(), run.state == State::You, run.id.clone());
        std::thread::spawn(move || {
            if app.try_state::<AppState>().is_some() {
                windows::bar(&app, waits);
                page::follow(&app, &id, waits);
                menus::refresh_tray(&app);
            }
        });
    }
}
