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
    ("page_works", "A script dolgozik…", "The script is working…"),
    ("page_waits", "Megállt, a Perecix Scripts ablakában vár rád.", "It has stopped, and waits for you in the window of Perecix Scripts."),
    ("quit", "Kilépés", "Quit"),
    ("running", "fut", "running"),
    ("waiting", "rád vár", "waiting for you"),
    ("e_autostart", "A beállítás most nem sikerült.", "This could not be set just now."),
    ("e_update_check", "Most nem sikerült megnézni, van-e frissítés.", "Could not check for updates just now."),
    ("e_update_none", "Nincs telepíthető frissítés.", "There is no update to install."),
    ("e_update_install", "A frissítés nem sikerült.", "The update failed."),
    ("e_no_client", "Ebből a változatból hiányzik a Google-kliens, ezért nem lehet bejelentkezni.", "This build has no Google client, so signing in is not possible."),
    ("e_timeout", "A bejelentkezés 5 percen belül nem fejeződött be. Próbáld újra.", "Signing in did not finish within 5 minutes. Please try again."),
    ("e_denied", "A bejelentkezést megszakítottad.", "You cancelled signing in."),
    ("e_scope", "A bejelentkezéskor a Google Drive-hozzáférést is engedélyezni kell. Próbáld újra.", "Please also allow Google Drive access when signing in. Try again."),
    ("e_login", "A Google nem fogadta el a bejelentkezést. Próbáld újra.", "Google did not accept the sign-in. Please try again."),
    ("e_keystore", "A rendszer kulcstárába most nem lehet menteni.", "Nothing could be saved just now in the system’s credential store."),
    ("e_offline", "Nincs kapcsolat a Google-lel. Később újrapróbálja.", "Can’t reach Google. It will try again later."),
    ("e_google", "A Google hibát jelzett. Később újrapróbálja.", "Google reported an error. It will try again later."),
    ("e_sync_newer", "A Drive-on lévő scripteket egy újabb Perecix Scripts írta, vagy sérültek. Frissítsd itt is az alkalmazást.", "The scripts on Drive were written by a newer Perecix Scripts, or they are damaged. Update the app here too."),
    ("e_code_typo", "Ez a kód elírás. 28 betűből és számból áll, hét négyes csoportban.", "This code is mistyped. It has 28 letters and digits, in seven groups of four."),
    ("e_code_other", "Ez egy másik kód: nem nyitja a Drive-on lévő scripteket.", "This is another code: it does not open the scripts on Drive."),
    ("e_sync_folder", "A scriptek mappája most nem érhető el.", "The folder of the scripts can’t be reached just now."),
    ("web_ok", "Bejelentkeztél. Ezt a lapot bezárhatod, a Perecix Scriptsben folytathatod.", "You’re signed in. You can close this page and go on in Perecix Scripts."),
    ("web_fail", "A bejelentkezés nem sikerült. Zárd be ezt a lapot, és próbáld újra a Perecix Scriptsben.", "Signing in failed. Close this page and try again in Perecix Scripts."),
    ("e_start", "A Perecix Scripts nem tudott elindulni.", "Perecix Scripts could not start."),
];

pub fn t(lang: Lang, key: &str) -> &'static str {
    let Some(e) = TEXTS.iter().find(|e| e.0 == key) else { return "" };
    if lang == Lang::Hu { e.1 } else { e.2 }
}
