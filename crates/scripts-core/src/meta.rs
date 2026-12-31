//! The head of a script: Python's own form for it (PEP 723), with ours under `[tool.perecix]`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
struct Head {
    requires_python: String,
    dependencies: Vec<String>,
    tool: Tool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Tool {
    perecix: Ours,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Ours {
    name: String,
    description: String,
    icon: String,
    version: u32,
    systems: Vec<String>,
    uses: Vec<String>,
    programs: Vec<Program>,
}

impl Default for Ours {
    fn default() -> Self {
        Self { name: String::new(), description: String::new(), icon: String::new(), version: 1, systems: Vec::new(), uses: Vec::new(), programs: Vec::new() }
    }
}

/// A program the script can't do without.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Program {
    pub name: String,
    /// Such as `>=1.1`.
    pub version: String,
    /// Where it can be downloaded: given by the writer of the script, we look for nothing on the net.
    pub url: String,
    pub winget: String,
    /// Only on these; empty: everywhere.
    pub systems: Vec<String>,
}

/// What the app knows about a script from its head.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Meta {
    pub name: String,
    pub description: String,
    pub icon: String,
    pub version: u32,
    /// `windows`, `macos`
    pub systems: Vec<String>,
    /// What it may use: `safe:<entry>`, `ui:<window>`, `password-window`, `run:<program>`, `net:<host>`, `script:<id>`, `clipboard`.
    pub uses: Vec<String>,
    pub programs: Vec<Program>,
    pub python: String,
    pub packages: Vec<String>,
}

pub const SYSTEMS: [&str; 2] = ["windows", "macos"];
const USES: [&str; 5] = ["safe:", "ui:", "run:", "net:", "script:"];

/// The TOML between `# /// script` and `# ///`.
fn block(source: &str) -> Result<Option<String>, String> {
    let mut found = None;
    let mut lines = source.lines();
    while let Some(l) = lines.next() {
        if l.trim_end() != "# /// script" {
            continue;
        }
        if found.is_some() {
            return Err("there are two heads (# /// script) in it".into());
        }
        let mut toml = Vec::new();
        loop {
            match lines.next().map(str::trim_end) {
                Some("# ///") => break,
                Some("#") => toml.push(""),
                Some(l) if l.starts_with("# ") => toml.push(&l[2..]),
                _ => return Err("the head of the script has no end (# ///)".into()),
            }
        }
        found = Some(toml.join("\n"));
    }
    Ok(found)
}

impl Meta {
    /// `id`: the name of the file, which is its name too if it has none.
    pub fn read(id: &str, source: &str) -> Result<Meta, String> {
        let head: Head = match block(source)? {
            Some(t) => toml::from_str(&t).map_err(|e| e.message().to_string())?,
            None => Head::default(),
        };
        let o = head.tool.perecix;
        if let Some(s) = o.systems.iter().chain(o.programs.iter().flat_map(|p| &p.systems)).find(|s| !SYSTEMS.contains(&s.as_str())) {
            return Err(format!("unknown system: {s}"));
        }
        if let Some(u) = o.uses.iter().find(|u| !["password-window", "clipboard"].contains(&u.as_str()) && !USES.iter().any(|p| u.strip_prefix(p).is_some_and(|r| !r.trim().is_empty()))) {
            return Err(format!("unknown use: {u}"));
        }
        for p in &o.programs {
            if p.name.trim().is_empty() {
                return Err("a program has no name".into());
            }
            // It becomes a button for the user.
            if !p.url.is_empty() && host(&p.url).is_none() {
                return Err(format!("not an https address: {}", p.url));
            }
            if !p.version.is_empty() && at_least(&p.version).is_none() {
                return Err(format!("the version of {} should be like >=1.2", p.name));
            }
        }
        // A name of a package, not an address or a switch of the installer.
        if let Some(d) = head.dependencies.iter().find(|d| !d.starts_with(|c: char| c.is_ascii_alphanumeric()) || d.contains(['@', '/', '\\', '\n'])) {
            return Err(format!("not the name of a Python package: {d}"));
        }
        Ok(Meta {
            name: if o.name.trim().is_empty() { id.replace(['_', '-'], " ") } else { o.name.trim().into() },
            description: o.description.trim().into(),
            icon: o.icon,
            version: o.version,
            systems: if o.systems.is_empty() { SYSTEMS.map(String::from).to_vec() } else { o.systems },
            uses: o.uses,
            programs: o.programs,
            python: head.requires_python,
            packages: head.dependencies,
        })
    }

    pub fn may(&self, kind: &str, what: &str) -> bool {
        self.uses.iter().any(|u| u.strip_prefix(kind).and_then(|r| r.strip_prefix(':')).is_some_and(|r| r == "*" || r.eq_ignore_ascii_case(what) || r.to_lowercase() == what.to_lowercase()))
    }
    pub fn of<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a str> {
        self.uses.iter().filter_map(move |u| u.strip_prefix(kind)?.strip_prefix(':'))
    }
}

/// The host of an https address, with nothing in it that could mislead.
pub fn host(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?;
    let h = rest.split(['/', '?', '#']).next()?;
    (h.contains('.') && !h.starts_with('.') && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')).then_some(h)
}

/// The numbers of `>=1.2`.
pub fn at_least(v: &str) -> Option<Vec<u64>> {
    let v = v.trim().strip_prefix(">=").unwrap_or(v.trim()).trim();
    v.split('.').map(|p| p.parse().ok()).collect()
}

/// The numbers at the beginning of any version, such as `24.08 beta`.
pub fn numbers(v: &str) -> Vec<u64> {
    v.trim().trim_start_matches(['v', 'V']).split('.').map_while(|p| p.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()).collect()
}

pub fn new_enough(found: &str, wanted: &str) -> bool {
    let (Some(w), f) = (at_least(wanted), numbers(found)) else { return true };
    for i in 0..w.len() {
        match f.get(i).unwrap_or(&0).cmp(&w[i]) {
            std::cmp::Ordering::Equal => {}
            o => return o.is_gt(),
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOGIN: &str = r#"# /// script
# requires-python = ">=3.13"
# dependencies = ["rich>=14"]
#
# [tool.perecix]
# name = "Remote login"
# version = 5
# systems = ["windows"]
# uses = ["safe:Remote", "ui:Remote", "password-window"]
# [[tool.perecix.programs]]
# name = "Perecix Safe"
# version = ">=1.1"
# url = "https://perecix.hu/safe/"
# ///

from perecix import step
"#;

    #[test]
    fn the_head_is_read() {
        let m = Meta::read("login", LOGIN).unwrap();
        assert_eq!((m.name.as_str(), m.version, m.systems.len(), m.packages.len()), ("Remote login", 5, 1, 1));
        assert!(m.may("safe", "remote") && !m.may("safe", "Bank") && !m.may("saf", "Remote"));
        assert_eq!(m.of("ui").collect::<Vec<_>>(), ["Remote"]);
        assert_eq!(Meta::read("new_branch", "print(1)").unwrap().name, "new branch");
        assert_eq!(Meta::read("x", "").unwrap().systems, SYSTEMS);
    }

    #[test]
    fn what_can_not_be_trusted_is_refused() {
        let with = |line: &str| Meta::read("x", &format!("# /// script\n# {line}\n# ///\n"));
        for bad in [
            "tool.perecix.systems = ['dos']",
            "tool.perecix.uses = ['everything']",
            "tool.perecix.uses = ['safe:']",
            "tool.perecix.programs = [{ name = 'a', url = 'http://a.hu' }]",
            "tool.perecix.programs = [{ name = 'a', url = 'https://good.hu@bad.hu/' }]",
            "tool.perecix.programs = [{ name = 'a', version = 'new' }]",
            "dependencies = ['--index-url=https://bad.hu']",
            "dependencies = ['a @ https://bad.hu/a.whl']",
            "dependencies = 3",
        ] {
            assert!(with(bad).is_err(), "{bad}");
        }
        assert!(Meta::read("x", "# /// script\n# a = 1\nprint(1)").is_err(), "no end");
        assert!(Meta::read("x", "# /// script\n# ///\n# /// script\n# ///").is_err(), "two");
    }

    #[test]
    fn versions() {
        assert!(new_enough("1.10.2", ">=1.9") && new_enough("24.08 beta", ">=24") && new_enough("2", "") && new_enough("1.1", ">=1.1.0"));
        assert!(!new_enough("1.0.9", ">=1.1") && !new_enough("", ">=1"));
    }
}
