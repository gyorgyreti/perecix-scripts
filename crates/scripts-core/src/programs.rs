//! Whether a script can run on this computer, and what is missing. Nothing is installed from here.

use std::path::Path;

use serde::Serialize;

use crate::meta::{self, Meta, Program};

pub const THIS: &str = if cfg!(target_os = "macos") { "macos" } else { "windows" };

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Need {
    pub name: String,
    /// `1.1` of `>=1.1`
    pub version: String,
    /// Not on this system.
    pub elsewhere: bool,
    pub ok: bool,
    /// The version found; empty if it does not tell.
    pub found: String,
    pub url: String,
    /// The site the button leads to.
    pub host: String,
}

/// The programs installed, by their names in the system's own list.
#[derive(Default)]
pub struct Installed(Vec<(String, String)>);

impl Installed {
    #[cfg(windows)]
    pub fn read() -> Self {
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY};
        const LIST: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
        let mut out = Vec::new();
        for (root, view) in [(HKEY_CURRENT_USER, 0), (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY), (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY)] {
            let Ok(list) = winreg::RegKey::predef(root).open_subkey_with_flags(LIST, KEY_READ | view) else { continue };
            for k in list.enum_keys().flatten() {
                let Ok(k) = list.open_subkey_with_flags(&k, KEY_READ | view) else { continue };
                if let Ok(name) = k.get_value::<String, _>("DisplayName") {
                    out.push((name, k.get_value::<String, _>("DisplayVersion").unwrap_or_default()));
                }
            }
        }
        Self(out)
    }
    #[cfg(target_os = "macos")]
    pub fn read() -> Self {
        Self(apps().into_iter().flat_map(|a| a.names.clone().into_iter().map(move |n| (n, a.version.clone()))).collect())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn read() -> Self {
        Self::default()
    }

    /// The newest one of this name.
    pub fn version(&self, name: &str) -> Option<&str> {
        let name = name.to_lowercase();
        // "7-Zip" is also "7-Zip 24.08 (x64)", but "Git" is not "GitHub Desktop".
        let is = |n: &str| n.to_lowercase().strip_prefix(&name).is_some_and(|r| !r.starts_with(|c: char| c.is_alphanumeric()));
        self.0.iter().filter(|p| is(&p.0)).max_by_key(|p| meta::numbers(&p.1)).map(|p| p.1.as_str())
    }
}

/// An app of the Mac.
#[cfg(target_os = "macos")]
#[derive(Clone, Debug)]
pub struct App {
    /// Of its folder, and if it is another, the one the Finder shows: `Notes`, `Jegyzetek`.
    pub names: Vec<String>,
    pub version: String,
    pub path: std::path::PathBuf,
}

#[cfg(target_os = "macos")]
pub fn apps() -> Vec<App> {
    use objc2_foundation::{NSDictionary, NSFileManager, NSString, NSURL};
    let mut out: Vec<App> = Vec::new();
    let home = std::env::home_dir().unwrap_or_default().join("Applications");
    let all = ["/Applications", "/Applications/Utilities", "/System/Applications", "/System/Applications/Utilities"].map(std::path::PathBuf::from).into_iter().chain([home]);
    objc2::rc::autoreleasepool(|_| {
        for path in all.flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path())) {
            let (Some(name), true) = (path.file_stem().and_then(|n| n.to_str()), path.extension().is_some_and(|e| e == "app")) else { continue };
            let file = NSURL::fileURLWithPath(&NSString::from_str(&path.join("Contents/Info.plist").to_string_lossy()));
            let info = unsafe { NSDictionary::<NSString>::dictionaryWithContentsOfURL_error(&file) }.ok();
            let version = info.and_then(|i| i.objectForKey(&NSString::from_str("CFBundleShortVersionString"))).and_then(|v| v.downcast::<NSString>().ok()).map(|v| v.to_string()).unwrap_or_default();
            let shown = NSFileManager::defaultManager().displayNameAtPath(&NSString::from_str(&path.to_string_lossy())).to_string();
            let shown = shown.strip_suffix(".app").unwrap_or(&shown).to_string();
            let mut names = vec![name.to_string()];
            if shown != name {
                names.push(shown);
            }
            out.push(App { names, version, path });
        }
    });
    out
}

/// A command such as `git`, on the path.
fn on_path(name: &str) -> bool {
    if name.contains(['/', '\\', ' ']) {
        return false;
    }
    let ends: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat"] } else { &[""] };
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| ends.iter().any(|e| d.join(format!("{name}{e}")).is_file())))
}

fn need(p: &Program, all: &Installed, path: Option<&String>) -> Need {
    let elsewhere = !p.systems.is_empty() && !p.systems.iter().any(|s| s == THIS);
    let found = all.version(&p.name);
    let there = path.is_some_and(|f| Path::new(f).exists());
    let ok = elsewhere || there || match found {
        // One that does not tell its version is not held back.
        Some(v) => v.is_empty() || meta::new_enough(v, &p.version),
        None => on_path(&p.name),
    };
    let host = meta::host(&p.url).unwrap_or_default().trim_start_matches("www.").to_string();
    Need { name: p.name.clone(), version: p.version.trim_start_matches(">=").trim().into(), elsewhere, ok, found: found.unwrap_or_default().into(), url: p.url.clone(), host }
}

pub fn needs(m: &Meta, all: &Installed, paths: &std::collections::BTreeMap<String, String>) -> Vec<Need> {
    m.programs.iter().map(|p| need(p, all, paths.get(&p.name))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_missing() {
        let all = Installed([("7-Zip 24.08 (x64)", "24.08"), ("GitHub Desktop", "3.4"), ("Perecix Safe", "1.0.2"), ("Perecix Safe", "1.1.4")].map(|(a, b)| (a.into(), b.into())).to_vec());
        let ok = |name: &str, version: &str| need(&Program { name: name.into(), version: version.into(), ..Program::default() }, &all, None).ok;
        assert!(ok("7-Zip", ">=24") && ok("Perecix Safe", ">=1.1"));
        assert!(!ok("7-Zip", ">=25") && !ok("GitH", "") && !ok("No such program", ""));
        let other = Program { name: "No such program".into(), systems: vec!["nowhere".into()], ..Program::default() };
        assert!(need(&other, &all, None).ok, "it is not needed here");
        assert!(need(&Program { systems: vec![], ..other }, &all, Some(&env!("CARGO_MANIFEST_DIR").to_string())).ok, "the user has shown where it is");
    }

    #[test]
    fn the_list_of_this_computer_can_be_read() {
        let all = Installed::read();
        #[cfg(windows)]
        assert!(!all.0.is_empty());
        #[cfg(target_os = "macos")]
        assert!(all.version("Safari").is_some_and(|v| meta::new_enough(v, ">=10")) && all.version("Terminal").is_some_and(|v| !v.is_empty()));
        let _ = all;
    }
}
