//! The scripts: the user's files in one folder, and what the user has approved of them in another.
//!
//! The files can be written by anybody and with anything. What runs is never read from there: it is the content that was
//! approved, kept by its exact bytes in the folder that only the app can write.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::meta::Meta;
use crate::{now, read_json, write_json};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Content {
    pub source: String,
    /// The JSON Schema of its inputs; empty if it asks for nothing.
    #[serde(default)]
    pub schema: String,
}

impl Content {
    pub fn hash(&self) -> String {
        let mut h = Sha256::new();
        // With the length first, so that nothing can move from one into the other.
        for part in [&self.source, &self.schema] {
            h.update((part.len() as u64).to_le_bytes());
            h.update(part.as_bytes());
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Approved {
    pub hash: String,
    #[serde(flatten)]
    pub content: Content,
    pub at: u64,
    /// The exact versions of its Python packages, as they were when it was approved.
    #[serde(default)]
    pub lock: String,
}

/// What the user has set for a script. A script can't change these, and neither can an AI.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub ai_start: bool,
    pub ai_on_error: bool,
    pub favorite: bool,
    pub hotkey: String,
    /// It does not go to the user's Google Drive.
    pub local_only: bool,
    /// Where a program it needs is, if the app does not find it.
    pub paths: BTreeMap<String, String>,
    pub last_inputs: Option<serde_json::Value>,
}

/// What an AI would like: a new script, or a change of one.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Proposal {
    pub id: String,
    pub script: String,
    #[serde(flatten)]
    pub content: Content,
    pub by: String,
    pub note: String,
    pub at: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Standing {
    Approved,
    /// Never approved.
    New,
    /// Its file is not what was approved.
    Changed,
}

#[derive(Clone, Debug, Serialize)]
pub struct Script {
    pub id: String,
    pub meta: Meta,
    /// What is wrong with its head.
    pub error: Option<String>,
    pub standing: Standing,
    pub has_inputs: bool,
    pub prefs: Prefs,
}

pub struct Library {
    files: PathBuf,
    kept: PathBuf,
}

/// The name of a script's file: also part of paths and of `uses`.
pub fn valid_id(id: &str) -> bool {
    let reserved = ["con", "prn", "aux", "nul"];
    (1..=60).contains(&id.len()) && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') && !reserved.contains(&id) && !id.starts_with('-')
}

/// A free name made of what the user calls it.
pub fn id_of(name: &str) -> String {
    const FROM: &str = "áéíóöőúüű";
    const TO: &str = "aeiooouuu";
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        let c = FROM.chars().position(|f| f == c).and_then(|i| TO.chars().nth(i)).unwrap_or(c);
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out: String = out.chars().take(50).collect();
    let out = out.trim_matches('-');
    if valid_id(out) { out.into() } else { "script".into() }
}

impl Library {
    /// `files`: the user's own; `kept`: only the app's.
    pub fn new(files: &Path, kept: &Path) -> std::io::Result<Self> {
        std::fs::create_dir_all(files)?;
        for d in ["approved", "prefs", "proposals"] {
            std::fs::create_dir_all(kept.join(d))?;
        }
        Ok(Self { files: files.into(), kept: kept.into() })
    }

    pub fn file(&self, id: &str) -> PathBuf {
        self.files.join(format!("{id}.py"))
    }
    pub fn schema_file(&self, id: &str) -> PathBuf {
        self.files.join(format!("{id}.schema.json"))
    }
    pub fn folder(&self) -> &Path {
        &self.files
    }
    fn kept(&self, what: &str, id: &str) -> PathBuf {
        self.kept.join(what).join(format!("{id}.json"))
    }

    pub fn ids(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(&self.files)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.strip_suffix(".py").map(String::from))
            .filter(|id| valid_id(id))
            .collect();
        v.sort();
        v
    }

    /// As it is in its files now.
    pub fn content(&self, id: &str) -> Option<Content> {
        if !valid_id(id) {
            return None;
        }
        let source = std::fs::read_to_string(self.file(id)).ok()?;
        Some(Content { source, schema: std::fs::read_to_string(self.schema_file(id)).unwrap_or_default() })
    }

    pub fn approved(&self, id: &str) -> Option<Approved> {
        let a: Approved = valid_id(id).then(|| read_json(&self.kept("approved", id)))??;
        (a.hash == a.content.hash()).then_some(a)
    }

    /// What may run: the approved content, if the file is still the same.
    pub fn runnable(&self, id: &str) -> Option<Approved> {
        let now = self.content(id)?;
        self.approved(id).filter(|a| a.content == now)
    }

    pub fn prefs(&self, id: &str) -> Prefs {
        read_json(&self.kept("prefs", id)).unwrap_or_default()
    }
    pub fn set_prefs(&self, id: &str, p: &Prefs) -> std::io::Result<()> {
        write_json(&self.kept("prefs", id), p)
    }

    pub fn script(&self, id: &str) -> Option<Script> {
        let c = self.content(id)?;
        let (meta, error) = match Meta::read(id, &c.source) {
            Ok(m) => (m, None),
            Err(e) => (Meta { name: id.into(), version: 1, ..Meta::default() }, Some(e)),
        };
        let standing = match self.approved(id) {
            None => Standing::New,
            Some(a) if a.content == c => Standing::Approved,
            Some(_) => Standing::Changed,
        };
        Some(Script { id: id.into(), meta, error, standing, has_inputs: !c.schema.trim().is_empty(), prefs: self.prefs(id) })
    }
    pub fn scripts(&self) -> Vec<Script> {
        let mut v: Vec<Script> = self.ids().iter().filter_map(|id| self.script(id)).collect();
        v.sort_by_key(|s| s.meta.name.to_lowercase());
        v
    }

    /// The user has seen exactly this in the app's window, and allows it.
    pub fn approve(&self, id: &str, content: &Content, lock: String) -> Result<(), String> {
        if !valid_id(id) {
            return Err("not a valid name".into());
        }
        Meta::read(id, &content.source)?;
        if self.content(id).as_ref() != Some(content) {
            self.write(id, content).map_err(|e| e.to_string())?;
        }
        write_json(&self.kept("approved", id), &Approved { hash: content.hash(), content: content.clone(), at: now(), lock }).map_err(|e| e.to_string())
    }

    /// Only the files: it does not run until it is approved.
    pub fn write(&self, id: &str, content: &Content) -> std::io::Result<()> {
        if !valid_id(id) {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        std::fs::write(self.file(id), &content.source)?;
        if content.schema.trim().is_empty() {
            match std::fs::remove_file(self.schema_file(id)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        } else {
            std::fs::write(self.schema_file(id), &content.schema)
        }
    }

    /// Its files go into the `deleted` folder beside the others, so they can be taken back.
    pub fn delete(&self, id: &str) -> std::io::Result<()> {
        if !valid_id(id) {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        self.put_aside(id)?;
        for what in ["approved", "prefs"] {
            let _ = std::fs::remove_file(self.kept(what, id));
        }
        Ok(())
    }

    /// Its files as they are now go into the `deleted` folder.
    pub fn put_aside(&self, id: &str) -> std::io::Result<()> {
        if !valid_id(id) {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        let to = self.files.join("deleted");
        std::fs::create_dir_all(&to)?;
        for f in [self.file(id), self.schema_file(id)] {
            if let (true, Some(name)) = (f.exists(), f.file_name().and_then(|n| n.to_str())) {
                std::fs::rename(&f, to.join(format!("{}-{name}", now())))?;
            }
        }
        Ok(())
    }

    pub fn free_id(&self, name: &str) -> String {
        let base = id_of(name);
        std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}-{n}"))).find(|i| !self.file(i).exists()).unwrap_or(base)
    }

    pub fn proposals(&self) -> Vec<Proposal> {
        let mut v: Vec<Proposal> = std::fs::read_dir(self.kept.join("proposals")).into_iter().flatten().flatten().filter_map(|e| read_json(&e.path())).collect();
        v.sort_by_key(|p| p.at);
        v
    }
    pub fn propose(&self, p: &Proposal) -> Result<(), String> {
        if !valid_id(&p.script) || !valid_id(&p.id) {
            return Err("the id may have only a-z, 0-9, - and _".into());
        }
        Meta::read(&p.script, &p.content.source)?;
        if self.proposals().len() >= 50 {
            return Err("there are already 50 proposals waiting".into());
        }
        write_json(&self.kept("proposals", &p.id), p).map_err(|e| e.to_string())
    }
    pub fn drop_proposal(&self, id: &str) {
        if valid_id(id) {
            let _ = std::fs::remove_file(self.kept("proposals", id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;

    fn c(source: &str) -> Content {
        Content { source: source.into(), schema: String::new() }
    }

    #[test]
    fn only_the_approved_content_may_run() {
        let d = Folder::new();
        let l = Library::new(&d.0.join("files"), &d.0.join("kept")).unwrap();
        l.write("a", &c("print(1)")).unwrap();
        assert_eq!(l.script("a").unwrap().standing, Standing::New);
        assert!(l.runnable("a").is_none());
        l.approve("a", &c("print(1)"), String::new()).unwrap();
        assert_eq!(l.runnable("a").unwrap().content.source, "print(1)");
        // One letter by another program.
        std::fs::write(l.file("a"), "print(2)").unwrap();
        assert!(l.runnable("a").is_none());
        assert_eq!(l.script("a").unwrap().standing, Standing::Changed);
        std::fs::write(l.file("a"), "print(1)").unwrap();
        assert!(l.runnable("a").is_some());
        // The schema belongs to it too.
        std::fs::write(l.schema_file("a"), "{}").unwrap();
        assert!(l.runnable("a").is_none());
    }

    #[test]
    fn a_kept_file_that_was_touched_is_worth_nothing() {
        let d = Folder::new();
        let l = Library::new(&d.0.join("files"), &d.0.join("kept")).unwrap();
        l.approve("a", &c("print(1)"), String::new()).unwrap();
        let f = d.0.join("kept/approved/a.json");
        std::fs::write(&f, std::fs::read_to_string(&f).unwrap().replace("print(1)", "print(2)")).unwrap();
        std::fs::write(l.file("a"), "print(2)").unwrap();
        assert!(l.runnable("a").is_none());
    }

    #[test]
    fn names_stay_in_the_folder() {
        for bad in ["", "..", "a/b", "a\\b", "A", "con", "-a", "á", "a.b"] {
            assert!(!valid_id(bad), "{bad}");
        }
        assert_eq!((id_of("Új munkaág!").as_str(), id_of("Őrült Űr").as_str(), id_of("???").as_str(), id_of("CON").as_str()), ("uj-munkaag", "orult-ur", "script", "script"));
    }

    #[test]
    fn hashes_do_not_mix_the_two_files() {
        assert_ne!(Content { source: "ab".into(), schema: "c".into() }.hash(), Content { source: "a".into(), schema: "bc".into() }.hash());
    }

    #[test]
    fn deleting_and_proposals() {
        let d = Folder::new();
        let l = Library::new(&d.0.join("files"), &d.0.join("kept")).unwrap();
        l.approve("a", &c("print(1)"), String::new()).unwrap();
        assert_eq!(l.free_id("A"), "a-2");
        l.delete("a").unwrap();
        assert!(l.ids().is_empty() && l.approved("a").is_none());
        assert_eq!(std::fs::read_dir(l.folder().join("deleted")).unwrap().count(), 1);
        let p = Proposal { id: "p1".into(), script: "b".into(), content: c("print(3)"), by: "AI".into(), note: String::new(), at: 1 };
        l.propose(&p).unwrap();
        assert_eq!((l.proposals().len(), l.ids().len()), (1, 0), "a proposal is not among the scripts");
        assert!(l.propose(&Proposal { script: "../b".into(), ..p.clone() }).is_err());
        l.drop_proposal("p1");
        assert!(l.proposals().is_empty());
    }
}
