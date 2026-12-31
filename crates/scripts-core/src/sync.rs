//! Merging the scripts with the `scripts.json` on Drive. It is encrypted (format 2, see `seal`); 0.2.0 still wrote it
//! readable (format 1), which is read once, and then deleted. 0.2.0 leaves the encrypted one alone and asks for an update. For each script the newer content wins. Only the
//! content travels: what is approved, the settings, the runs and the statistics stay on the computer, so what arrives
//! can't run until the user has approved it here too.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::library::{valid_id, Content, Library};
use crate::seal::{self, File, Key};
use crate::{now_ms, read_json, write_json};

pub const FILE_NAME: &str = "scripts.json";
const FORMAT: u64 = 1;
/// A deletion is remembered this long, so that a computer that was off does not bring the script back.
const REMEMBER_MS: u64 = 180 * 86_400_000;
/// Longer ones are not scripts.
const MOST: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Gone {
    Deleted,
    /// The user keeps it off Drive: every computer keeps its own copy.
    Withdrawn,
}

/// A script on Drive. `updated`: milliseconds since 1970.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Entry {
    updated: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    gone: Option<Gone>,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    content: Option<Content>,
}

impl Entry {
    fn usable(&self) -> bool {
        match (&self.gone, &self.content) {
            (Some(_), None) => true,
            (None, Some(c)) => c.source.len() <= MOST && c.schema.len() <= MOST,
            _ => false,
        }
    }
}

#[derive(Debug, Default)]
struct Doc {
    scripts: BTreeMap<String, Entry>,
    /// What this version does not understand; it goes back as it was.
    other: Map<String, Value>,
}

impl Doc {
    /// `None`: not a file this version may write over.
    fn parse(bytes: &[u8]) -> Option<Doc> {
        let v: Value = serde_json::from_slice(bytes).ok()?;
        if v["format"].as_u64()? > FORMAT {
            return None;
        }
        let mut d = Doc::default();
        for (id, e) in v["scripts"].as_object()? {
            match serde_json::from_value::<Entry>(e.clone()) {
                Ok(e) if valid_id(id) && e.usable() => drop(d.scripts.insert(id.clone(), e)),
                _ => drop(d.other.insert(id.clone(), e.clone())),
            }
        }
        Some(d)
    }

    fn bytes(&self) -> Vec<u8> {
        let mut all = self.other.clone();
        for (id, e) in &self.scripts {
            all.insert(id.clone(), serde_json::to_value(e).unwrap_or_default());
        }
        json!({ "format": FORMAT, "scripts": all }).to_string().into_bytes()
    }

    /// Two computers may have made the file at the same time.
    fn join(&mut self, o: Doc) {
        for (id, e) in o.scripts {
            if self.scripts.get(&id).is_none_or(|m| m.updated < e.updated) {
                self.scripts.insert(id, e);
            }
        }
        self.other.extend(o.other);
    }
}

/// A script as it was when this computer and Drive last agreed on it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Known {
    hash: String,
    updated: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    account: String,
    /// The user has seen the list of the scripts, and said which ones may go.
    chosen: bool,
    /// The scripts that may go. The user is asked about each new one. `None`: from 0.2.0, which did not ask.
    may: Option<BTreeSet<String>>,
    folder: PathBuf,
    version: Option<String>,
    known: BTreeMap<String, Known>,
    gone: BTreeMap<String, (Gone, u64)>,
}

impl State {
    fn may(&mut self) -> &mut BTreeSet<String> {
        self.may.get_or_insert_with(|| self.known.keys().cloned().collect())
    }
}

/// What this computer remembers of the syncing, in a file that only the app writes.
pub struct Sync {
    file: PathBuf,
    state: Mutex<State>,
    /// There may be something to upload.
    pub dirty: AtomicBool,
}

#[derive(Clone, Debug)]
pub struct RemoteFile {
    pub id: String,
    pub version: Option<String>,
}

/// The cloud's operations; Google Drive in the app, a made-up one in the tests.
#[allow(async_fn_in_trait)]
pub trait Drive {
    type Error;
    async fn list(&self) -> Result<Vec<RemoteFile>, Self::Error>;
    async fn download(&self, id: &str) -> Result<Vec<u8>, Self::Error>;
    /// Overwrites an existing file, or creates a new one for `None`.
    async fn upload(&self, id: Option<&str>, body: Vec<u8>) -> Result<RemoteFile, Self::Error>;
    async fn delete(&self, id: &str) -> Result<(), Self::Error>;
}

#[derive(Debug, PartialEq)]
pub enum Failed<E> {
    Drive(E),
    /// What is on Drive was written by a newer version, or it is damaged: it is left alone.
    Unreadable,
    /// It is encrypted with a key that is not here: the user has to type its code.
    Closed,
    /// There is no key yet, and nothing encrypted: one can be made.
    NoKey,
    /// The scripts' own folder can't be read or written.
    Folder,
}

#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    /// Something has changed in the user's files.
    pub here: bool,
    /// Something has been uploaded.
    pub there: bool,
}

/// What has to be done here for one script.
enum Do {
    Write(Content),
    Delete,
    Withdraw,
}

impl Sync {
    pub fn new(own: &Path) -> Self {
        let file = own.join("sync.json");
        let mut state: State = read_json(&file).unwrap_or_default();
        state.may();
        Self { state: Mutex::new(state), file, dirty: AtomicBool::new(true) }
    }

    fn save(&self, s: &State) {
        let _ = write_json(&self.file, s);
    }

    /// With another account everything starts again, and the user is asked again.
    pub fn use_account(&self, account: &str) {
        let mut s = self.state.lock();
        if s.account != account {
            *s = State { account: account.into(), ..State::default() };
            self.save(&s);
        }
        self.dirty.store(true, Ordering::SeqCst);
    }

    pub fn account(&self) -> String {
        self.state.lock().account.clone()
    }

    pub fn chosen(&self) -> bool {
        self.state.lock().chosen
    }

    /// The user has said which scripts stay here only; the others may go.
    pub fn choose(&self, library: &Library, stay: &[String]) -> std::io::Result<()> {
        for id in library.ids() {
            let mut p = library.prefs(&id);
            let off = stay.contains(&id);
            if p.local_only != off {
                p.local_only = off;
                library.set_prefs(&id, &p)?;
            }
        }
        let mut s = self.state.lock();
        s.chosen = true;
        s.may = Some(library.ids().into_iter().filter(|id| !stay.contains(id)).collect());
        self.save(&s);
        self.dirty.store(true, Ordering::SeqCst);
        Ok(())
    }

    /// The user has not said yet whether it may go. Until then it stays here.
    pub fn undecided(&self, library: &Library, id: &str) -> bool {
        let mut s = self.state.lock();
        s.chosen && !s.may().contains(id) && !library.prefs(id).local_only
    }

    /// The user has deleted it in the app. A file that is only missing comes back from Drive.
    pub fn deleted(&self, id: &str) {
        self.gone(id, Gone::Deleted);
    }

    /// The user has switched it off or on for Drive.
    pub fn local_only(&self, id: &str, on: bool) {
        if on {
            return self.gone(id, Gone::Withdrawn);
        }
        let mut s = self.state.lock();
        s.gone.remove(id);
        s.may().insert(id.into());
        // Newer than its withdrawal.
        s.known.insert(id.into(), Known { hash: String::new(), updated: now_ms() });
        self.save(&s);
        self.dirty.store(true, Ordering::SeqCst);
    }

    fn gone(&self, id: &str, how: Gone) {
        let mut s = self.state.lock();
        s.may().remove(id);
        if let Some(k) = s.known.remove(id) {
            s.gone.insert(id.into(), (how, now_ms().max(k.updated + 1)));
            self.dirty.store(true, Ordering::SeqCst);
        }
        self.save(&s);
    }

    /// The scripts of this computer that may go, and what is gone from here.
    fn local(&self, library: &Library) -> Result<BTreeMap<String, Entry>, ()> {
        // An unplugged drive must not look like an empty folder.
        std::fs::read_dir(library.folder()).map_err(|_| ())?;
        let mut s = self.state.lock();
        if s.folder != library.folder() {
            (s.known, s.version, s.folder) = (BTreeMap::new(), None, library.folder().into());
        }
        let mut out: BTreeMap<String, Entry> = s.gone.iter().map(|(id, (how, at))| (id.clone(), Entry { updated: *at, gone: Some(how.clone()), content: None })).collect();
        for id in library.ids() {
            let Some(c) = library.content(&id).filter(|c| c.source.len() <= MOST && c.schema.len() <= MOST) else { continue };
            if library.prefs(&id).local_only || !s.may().contains(&id) {
                continue;
            }
            let changed = [library.file(&id), library.schema_file(&id)].iter().filter_map(|f| f.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).max().unwrap_or(0).min(now_ms());
            let updated = match s.known.get(&id) {
                Some(k) if k.hash == c.hash() => k.updated,
                Some(k) => changed.max(k.updated + 1),
                None => changed,
            };
            // Made again after it was deleted.
            if out.get(&id).is_none_or(|g| g.updated < updated) {
                out.insert(id, Entry { updated, gone: None, content: Some(c) });
            }
        }
        Ok(out)
    }

    /// Does what Drive has decided, if the script is still what it was when they were compared.
    fn take(&self, library: &Library, id: &str, before: Option<&Entry>, what: Do) -> std::io::Result<bool> {
        let now = library.content(id);
        if library.prefs(id).local_only || before.is_some_and(|b| b.content != now) || (before.is_none() && now.is_some()) {
            return Ok(false);
        }
        match what {
            Do::Write(c) => {
                let changed_here = now.as_ref().is_some_and(|n| self.state.lock().known.get(id).is_none_or(|k| k.hash != n.hash()));
                if changed_here {
                    library.put_aside(id)?;
                }
                library.write(id, &c)?;
            }
            Do::Delete if now.is_some() => library.delete(id)?,
            Do::Withdraw if now.is_some() => {
                let mut p = library.prefs(id);
                p.local_only = true;
                library.set_prefs(id, &p)?;
            }
            _ => {}
        }
        Ok(true)
    }

    /// The code is lost: what is on Drive is deleted, and the next round puts up what is here, with a new key.
    pub async fn start_again<D: Drive>(&self, drive: &D) -> Result<(), D::Error> {
        for f in drive.list().await? {
            drive.delete(&f.id).await?;
        }
        self.forget_version();
        self.dirty.store(true, Ordering::SeqCst);
        Ok(())
    }

    /// One round. After an error everything is as it was, and it can be tried again.
    pub async fn round<D: Drive>(&self, drive: &D, library: &Library, key: Option<&Key>) -> Result<Outcome, Failed<D::Error>> {
        let files = drive.list().await.map_err(Failed::Drive)?;
        let unchanged = files.len() == 1 && files[0].version.is_some() && files[0].version == self.state.lock().version;
        if unchanged && !self.dirty.load(Ordering::SeqCst) {
            return Ok(Outcome::default());
        }
        self.dirty.store(false, Ordering::SeqCst);
        let r = self.merge(drive, library, &files, key).await;
        if r.is_err() {
            self.dirty.store(true, Ordering::SeqCst);
        }
        r
    }

    async fn merge<D: Drive>(&self, drive: &D, library: &Library, files: &[RemoteFile], key: Option<&Key>) -> Result<Outcome, Failed<D::Error>> {
        let (mut remote, mut plain, mut sealed) = (Doc::default(), vec![], None);
        for f in files {
            let bytes = drive.download(&f.id).await.map_err(Failed::Drive)?;
            match seal::read(&bytes, key) {
                File::Unknown => return Err(Failed::Unreadable),
                File::Plain => plain.push(Doc::parse(&bytes).ok_or(Failed::Unreadable)?),
                // If two computers made one at the same time, the first of them counts. What the other one put up is
                // on that computer, and goes up again when its user has typed the code.
                File::Closed if sealed.is_none() => return Err(Failed::Closed),
                File::Closed => {}
                File::Open(b) => {
                    remote.join(Doc::parse(&b).ok_or(Failed::Unreadable)?);
                    sealed.get_or_insert(f);
                }
            }
        }
        let key = key.ok_or(Failed::NoKey)?;
        // Once it is encrypted, a readable one is only deleted: what 0.2.0 wrote in it is on that computer too.
        if sealed.is_none() {
            plain.into_iter().for_each(|d| remote.join(d));
        }
        let local = self.local(library).map_err(|_| Failed::Folder)?;
        let oldest = now_ms().saturating_sub(REMEMBER_MS);
        let gone = self.state.lock().gone.clone();
        let mut out = Outcome::default();
        let mut upload = sealed.is_none() || files.len() != 1;

        let ids: BTreeSet<String> = local.keys().chain(remote.scripts.keys()).cloned().collect();
        for id in ids {
            // The user has just deleted it or switched it off or on: that is for the next round.
            let touched = |s: &State| s.gone.get(&id) != gone.get(&id);
            if touched(&self.state.lock()) {
                self.dirty.store(true, Ordering::SeqCst);
                continue;
            }
            let (mine, theirs) = (local.get(&id), remote.scripts.get(&id).cloned());
            let same = matches!((mine, &theirs), (Some(m), Some(t)) if m.gone == t.gone && m.content == t.content);
            let theirs_wins = same || match (mine, &theirs) {
                (Some(m), Some(t)) => t.updated >= m.updated,
                (None, _) => true,
                (Some(_), None) => false,
            };
            let win = if theirs_wins { theirs.clone() } else { mine.cloned() };
            let Some(win) = win else { continue };
            if theirs_wins && !same {
                let what = match (&win.gone, &win.content) {
                    (Some(Gone::Deleted), _) => Do::Delete,
                    (Some(Gone::Withdrawn), _) => Do::Withdraw,
                    (None, Some(c)) => Do::Write(c.clone()),
                    (None, None) => continue,
                };
                let had = library.content(&id).is_some();
                // Kept off Drive here: what the others have is none of our business.
                if library.prefs(&id).local_only || (had && !self.state.lock().may().contains(&id)) {
                    continue;
                }
                match self.take(library, &id, mine.filter(|m| m.gone.is_none()), what) {
                    Ok(true) => out.here |= had || win.gone.is_none(),
                    // It has just been changed here: the next round looks at it again.
                    Ok(false) => {
                        self.dirty.store(true, Ordering::SeqCst);
                        continue;
                    }
                    Err(_) => return Err(Failed::Folder),
                }
            }
            let mut s = self.state.lock();
            if touched(&s) {
                self.dirty.store(true, Ordering::SeqCst);
                continue;
            }
            if theirs.as_ref() != Some(&win) {
                upload = true;
                remote.scripts.insert(id.clone(), win.clone());
            }
            match (&win.gone, &win.content) {
                (Some(how), _) => {
                    s.known.remove(&id);
                    s.may().remove(&id);
                    s.gone.insert(id, (how.clone(), win.updated));
                }
                (None, Some(c)) => {
                    s.gone.remove(&id);
                    s.may().insert(id.clone());
                    s.known.insert(id, Known { hash: c.hash(), updated: win.updated });
                }
                (None, None) => {}
            }
        }
        let count = remote.scripts.len();
        remote.scripts.retain(|_, e| e.gone.is_none() || e.updated >= oldest);
        upload |= remote.scripts.len() != count;

        let version = if upload {
            // The readable one is not written over but deleted, because Drive keeps the earlier forms of a file.
            let f = drive.upload(sealed.map(|f| f.id.as_str()), key.seal(&remote.bytes())).await;
            // What was agreed on is remembered, but it is not on Drive yet.
            let f = f.inspect_err(|_| self.forget_version()).map_err(Failed::Drive)?;
            for extra in files.iter().filter(|e| sealed.is_none_or(|s| s.id != e.id)) {
                let r = drive.delete(&extra.id).await;
                r.inspect_err(|_| self.forget_version()).map_err(Failed::Drive)?;
            }
            out.there = true;
            f.version
        } else {
            files[0].version.clone()
        };
        let mut s = self.state.lock();
        s.gone.retain(|_, (_, at)| *at >= oldest);
        s.version = version;
        self.save(&s);
        Ok(out)
    }

    fn forget_version(&self) {
        let mut s = self.state.lock();
        s.version = None;
        self.save(&s);
    }
}

#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;
