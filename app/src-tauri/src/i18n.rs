//! The texts shown by the Rust side (tray, titles, errors) in Hungarian and English. The interface's: `app/src/lib/i18n.ts`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Hu,
    En,
}

impl Lang {
    /// The language by the setting (`system`, `hu`, `en`); for `system` the system's.
    pub fn resolve(setting: &str) -> Self {
        match setting {
            "hu" => Lang::Hu,
            "en" => Lang::En,
            _ if sys_locale::get_locale().is_some_and(|l| l.to_lowercase().starts_with("hu")) => Lang::Hu,
            _ => Lang::En,
        }
    }
    pub fn code(self) -> &'static str {
        match self {
            Lang::Hu => "hu",
            Lang::En => "en",
        }
    }
}

const TEXTS: &[(&str, &str, &str)] = &[
    ("open", "Perecix Scripts megnyitása", "Open Perecix Scripts"),
    ("stop_all", "Minden script leállítása", "Stop every script"),
    ("tab", "Fül a képernyő szélén", "Tab at the edge of the screen"),
    ("tab_name", "Perecix Scripts fül", "Perecix Scripts tab"),
    ("bar_name", "Perecix Scripts: rád vár", "Perecix Scripts: waiting for you"),
    ("quit", "Kilépés", "Quit"),
    ("running", "fut", "running"),
    ("waiting", "rád vár", "waiting for you"),
    ("e_autostart", "A beállítás most nem sikerült.", "This could not be set just now."),
    ("e_update_check", "Most nem sikerült megnézni, van-e frissítés.", "Could not check for updates just now."),
    ("e_update_none", "Nincs telepíthető frissítés.", "There is no update to install."),
    ("e_update_install", "A frissítés nem sikerült.", "The update failed."),
    ("e_start", "A Perecix Scripts nem tudott elindulni.", "Perecix Scripts could not start."),
];

pub fn t(lang: Lang, key: &str) -> &'static str {
    let Some(e) = TEXTS.iter().find(|e| e.0 == key) else { return "" };
    if lang == Lang::Hu { e.1 } else { e.2 }
}
