//! Settings of the app (`settings.json`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The hotkeys to choose from, the first is the default, the empty one is off. The same as in app/src/lib/format.ts.
#[cfg(not(target_os = "macos"))]
pub const STOP: [&str; 4] = ["ctrl+alt+esc", "ctrl+shift+f12", "win+alt+end", ""];
#[cfg(not(target_os = "macos"))]
pub const OPEN: [&str; 4] = ["win+alt+s", "win+shift+f9", "ctrl+shift+f8", ""];
#[cfg(target_os = "macos")]
pub const STOP: [&str; 4] = ["ctrl+alt+esc", "ctrl+shift+f12", "ctrl+cmd+esc", ""];
#[cfg(target_os = "macos")]
pub const OPEN: [&str; 4] = ["ctrl+alt+s", "ctrl+shift+f9", "ctrl+shift+f8", ""];

/// An AI program that has asked to be let in.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Client {
    pub name: String,
    /// `None` until the user has decided.
    pub allowed: Option<bool>,
    pub last: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// system | hu | en
    pub language: String,
    /// system | light | dark
    pub theme: String,
    /// The folder of the user's scripts; empty: `Perecix Scripts` in the user's own folder.
    pub folder: String,
    pub hotkey_stop: String,
    pub hotkey_open: String,
    pub tab: perecix_tabs::window::Spot,
    /// A bar at the top of the screen when a script waits for the user.
    pub bar: bool,
    /// AI programs can connect.
    pub mcp: bool,
    pub clients: Vec<Client>,
    /// How many minutes an AI has for its turn.
    pub ai_minutes: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "system".into(), theme: "system".into(), folder: String::new(), hotkey_stop: STOP[0].into(), hotkey_open: OPEN[0].into(), tab: Default::default(), bar: true, mcp: true, clients: Vec::new(),
            ai_minutes: 30,
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        scripts_core::read_json::<Self>(path).unwrap_or_default().sanitized()
    }

    /// Changes one or more settings from the interface; unknown values are replaced by the default.
    pub fn patched(&self, patch: &serde_json::Value) -> Result<Self, String> {
        let mut v = serde_json::to_value(self).map_err(|e| e.to_string())?;
        for (k, new) in patch.as_object().into_iter().flatten() {
            // Who may come in has its own command.
            if k != "clients" && v.get(k).is_some() {
                v[k] = new.clone();
            }
        }
        serde_json::from_value::<Self>(v).map(Self::sanitized).map_err(|e| e.to_string())
    }

    pub fn sanitized(mut self) -> Self {
        let pick = |v: &mut String, allowed: &[&str]| {
            if !allowed.contains(&v.as_str()) {
                *v = allowed[0].into();
            }
        };
        pick(&mut self.language, &["system", "hu", "en"]);
        pick(&mut self.theme, &["system", "light", "dark"]);
        pick(&mut self.hotkey_stop, &STOP);
        pick(&mut self.hotkey_open, &OPEN);
        self.ai_minutes = self.ai_minutes.clamp(1, 24 * 60);
        self.tab = self.tab.sanitized();
        self
    }

    pub fn folder(&self, home: &Path) -> PathBuf {
        if self.folder.is_empty() { home.join("Perecix Scripts") } else { PathBuf::from(&self.folder) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_and_allowed_settings_change() {
        let s = Settings::default().patched(&serde_json::json!({ "theme": "dark", "language": "xx", "ai_minutes": 0, "clients": [{ "name": "a", "allowed": true }], "nothing": 1 })).unwrap();
        assert_eq!((s.theme.as_str(), s.language.as_str(), s.ai_minutes, s.clients.len()), ("dark", "system", 1, 0));
    }
}
