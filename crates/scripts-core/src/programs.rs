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
    #[cfg(not(windows))]
    pub fn read() -> Self {
        let mut out = Vec::new();
        for dir in ["/Applications", "/System/Applications"] {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if let Some(n) = e.file_name().to_str().and_then(|n| n.strip_suffix(".app")) {
                    out.push((n.to_string(), String::new()));
                }
            }
        }
        Self(out)
    }

    fn version(&self, name: &str) -> Option<&str> {
        let name = name.to_lowercase();
        // "7-Zip" is also "7-Zip 24.08 (x64)", but "Git" is not "GitHub Desktop".
        let is = |n: &str| n.to_lowercase().strip_prefix(&name).is_some_and(|r| !r.starts_with(|c: char| c.is_alphanumeric()));
        self.0.iter().filter(|p| is(&p.0)).max_by_key(|p| meta::numbers(&p.1)).map(|p| p.1.as_str())
    }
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
        #[cfg(windows)]
        assert!(!Installed::read().0.is_empty());
    }
}
