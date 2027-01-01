//! Reads from Perecix Safe over its own channel, as the user has allowed it there for this script. The Safe decides at every
//! reading; it asks the operating system who we are, so nothing is kept here that would let another program in.
//!
//! What was read is kept in the memory until the run is over, for one case: the Safe has been locked meanwhile. Even then it is
//! the Safe that says whether it may still be used.

use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use scripts_core::engine::{Act, ActError, Identity};
use scripts_core::meta;
use scripts_core::programs::Installed;
use serde_json::{json, Value};

use crate::{safe, win};

const LONGEST: Duration = Duration::from_secs(24 * 60 * 60);
const TITLE: &str = "Perecix Safe";
/// The first one that can be asked about the connection itself.
const KNOWS_STATE: &str = ">=1.4.0";

struct Kept {
    run: String,
    entry: String,
    field: String,
    value: String,
    ticket: String,
    at: Instant,
}

#[derive(Default)]
struct Inner {
    kept: Mutex<Vec<Kept>>,
    runs: Mutex<Vec<String>>,
    channel: Option<String>,
    /// Which pressing of the connect button still counts.
    connecting: AtomicU64,
}

#[derive(Clone, Default)]
pub struct Reader(Arc<Inner>);

#[derive(Debug, PartialEq)]
enum Said {
    Value { value: String, ticket: Option<String>, days: Option<i64> },
    Locked { copy: bool },
    /// The user has to say something about it.
    Asked,
    Declined,
    Error { code: String, text: String },
}

fn understood(v: &Value) -> Said {
    let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    match (v["state"].as_str().unwrap_or_default(), v["why"].as_str().unwrap_or_default()) {
        ("value", _) => Said::Value { value: text("value"), ticket: v["copy"].as_str().map(Into::into), days: v["days"].as_i64() },
        ("waiting", "locked") => Said::Locked { copy: v["copy"] == true },
        ("waiting", _) => Said::Asked,
        ("declined", _) => Said::Declined,
        ("error", _) => Said::Error { code: text("code"), text: text("text") },
        _ => Said::Error { code: "version".into(), text: "Perecix Safe has given an answer that this Perecix Scripts does not know: update it".into() },
    }
}

/// What to do about it, for the user.
fn empty(entry: &str, field: &str) -> String {
    let (name, other) = match field {
        "password" => ("Password", " A token goes there too, or into an entry of the type Keys (from Safe 1.4.1)."),
        "username" => ("Username", ""),
        "code" => ("2FA code", ""),
        own => return format!("the entry \"{entry}\" in Perecix Safe has no field \"{own}\", or it is empty: open the entry and fill it in, then try again"),
    };
    format!("the {name} field of the entry \"{entry}\" is empty in Perecix Safe: open the entry and fill it in, then try again.{other}")
}

#[cfg(windows)]
fn channel() -> String {
    let user: String = std::env::var("USERNAME").unwrap_or_default().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    format!(r"\\.\pipe\perecix-safe-apps-{user}")
}
#[cfg(unix)]
fn channel() -> String {
    std::env::home_dir().unwrap_or_default().join("Library/Application Support/George Safe/apps.sock").to_string_lossy().into_owned()
}

#[cfg(windows)]
fn open(name: &str) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const BUSY: i32 = 231;
    let mut tries = 0;
    loop {
        // The Safe may only learn who we are, not act in our name (SECURITY_IDENTIFICATION).
        match std::fs::OpenOptions::new().read(true).write(true).security_qos_flags(0x0001_0000).open(name) {
            Err(e) if e.raw_os_error() == Some(BUSY) && tries < 100 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            r => return r,
        }
    }
}
#[cfg(unix)]
fn open(name: &str) -> std::io::Result<std::os::unix::net::UnixStream> {
    std::os::unix::net::UnixStream::connect(name)
}

impl Reader {
    /// `channel`: of a Safe made for a trial.
    pub fn new(channel: Option<String>) -> Self {
        Self(Arc::new(Inner { channel, ..Inner::default() }))
    }

    /// None if there is nobody there: the Safe does not run, is an older one, or this is turned off in it.
    fn call(&self, who: &Identity, mut m: Value) -> Option<Value> {
        m["script"] = json!(who);
        self.send(m)
    }

    fn send(&self, mut m: Value) -> Option<Value> {
        let mut f = open(self.0.channel.clone().unwrap_or_else(channel).as_str()).ok()?;
        m["v"] = 1.into();
        writeln!(f, "{m}").ok()?;
        let mut line = String::new();
        BufReader::new(f).read_line(&mut line).ok()?;
        serde_json::from_str(&line).ok()
    }

    /// How this app stands with the Safe, for the settings page. Nothing is asked from the user.
    pub fn state(&self) -> Value {
        let Some(v) = self.send(json!({ "want": "status" })) else {
            if self.0.channel.is_some() {
                return json!({ "state": "stopped" });
            }
            let all = Installed::read();
            return json!({ "state": match all.version(TITLE) {
                None => "missing",
                Some(v) if !v.is_empty() && !meta::new_enough(v, KNOWS_STATE) => "old",
                Some(_) => "stopped",
            } });
        };
        match (v["state"].as_str().unwrap_or_default(), v["code"].as_str().unwrap_or_default()) {
            ("status", _) => {
                let state = if v["connected"] == true { "connected" } else if v["expired"] == true { "expired" } else { "free" };
                json!({ "state": state, "expires": v["expires"], "reads": v["reads"] })
            }
            ("waiting", _) | ("error", "locked") => json!({ "state": "locked" }),
            ("error", code @ ("off" | "no-vault")) => json!({ "state": code }),
            // 1.3.0 does not know this question.
            ("error", "bad-question") => json!({ "state": "old" }),
            _ => json!({ "state": "error", "text": v["text"] }),
        }
    }

    /// Has the Safe ask the user to connect this app, and waits for the answer. It ends also when `cancel` is called, or the
    /// button is pressed again.
    pub fn connect(&self) -> Value {
        let me = self.0.connecting.fetch_add(1, Relaxed) + 1;
        let (mut show, mut silent) = (true, None::<Instant>);
        while self.0.connecting.load(Relaxed) == me {
            match self.send(json!({ "want": "connect", "show": show })) {
                Some(v) if v["state"] == "waiting" => (show, silent) = (false, None),
                Some(v) if v["state"] == "declined" => return v,
                Some(_) => return self.state(),
                // For a moment nobody may be there, when the Safe is restarted.
                None if silent.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(5) => return self.state(),
                None => {}
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        json!({ "state": "cancelled" })
    }

    /// Nobody waits for the connection any more: the question goes away in the Safe too.
    pub fn cancel(&self) {
        self.0.connecting.fetch_add(1, Relaxed);
    }

    fn ask(&self, who: &Identity, run: &str, entry: &str, field: &str, show: bool) -> Option<Said> {
        let ticket = self.0.kept.lock().iter().find(|k| k.is(run, entry, field)).map(|k| k.ticket.clone());
        let said = understood(&self.call(who, json!({ "want": "value", "entry": entry, "field": field, "show": show, "copy": ticket }))?);
        match &said {
            Said::Value { value, ticket, .. } => {
                self.forget(run, entry, field);
                // Not of a run that is over by now.
                let runs = self.0.runs.lock();
                if let Some(ticket) = ticket.clone().filter(|_| runs.iter().any(|r| r == run)) {
                    self.0.kept.lock().push(Kept { run: run.into(), entry: entry.into(), field: field.into(), value: value.clone(), ticket, at: Instant::now() });
                }
            }
            Said::Locked { .. } | Said::Asked => {}
            // It may not be read any more.
            Said::Declined | Said::Error { .. } => self.forget(run, entry, field),
        }
        Some(said)
    }

    fn forget(&self, run: &str, entry: &str, field: &str) {
        self.0.kept.lock().retain(|k| !k.is(run, entry, field));
    }

    /// None: it can't be read this way (see `call`).
    pub fn read(&self, act: &Act, entry: &str, field: &str) -> Result<Option<String>, ActError> {
        let (Some(who), run) = (act.identity(), act.run_id()) else { return Ok(None) };
        let mut said = match self.ask(who, &run, entry, field, true) {
            None if self.wake(act)? => self.ask(who, &run, entry, field, true),
            s => s,
        };
        loop {
            let waits = match said {
                None => return Ok(None),
                Some(Said::Value { value, days, .. }) => {
                    act.hide(&value);
                    if let Some(d) = days {
                        act.event("safe-ends", Some(&d.to_string()));
                    }
                    return Ok(Some(value));
                }
                Some(Said::Locked { copy }) => {
                    let kept = self.0.kept.lock().iter().find(|k| copy && k.is(&run, entry, field) && k.at.elapsed() < LONGEST).map(|k| k.value.clone());
                    if let Some(v) = kept {
                        act.hide(&v);
                        act.event("safe-kept", None);
                        return Ok(Some(v));
                    }
                    "safe"
                }
                Some(Said::Asked) => "safe-allow",
                Some(Said::Declined) => return Err(ActError::new(format!("it was declined in Perecix Safe: {entry}"))),
                Some(Said::Error { code, .. }) if code == "off" => return Ok(None),
                Some(Said::Error { code, .. }) if code == "no-field" => return Err(ActError::new(empty(entry, field))),
                Some(Said::Error { text, .. }) => return Err(ActError::new(text)),
            };
            let (mut next, mut silent) = (None, None);
            act.hold(waits, || {
                let s = self.ask(who, &run, entry, field, false);
                // For a moment nobody may be there, when the Safe is restarted.
                let quiet = s.is_none() && silent.get_or_insert_with(Instant::now).elapsed() < Duration::from_secs(5);
                if s.is_some() {
                    silent = None;
                }
                let same = matches!((&s, waits), (Some(Said::Locked { .. }), "safe") | (Some(Said::Asked), "safe-allow"));
                next = s;
                !quiet && !same
            })?;
            said = next;
        }
    }

    /// Starts the Safe if it does not run. Whether somebody is on its channel after that.
    fn wake(&self, act: &Act) -> Result<bool, ActError> {
        let there = || open(self.0.channel.clone().unwrap_or_else(channel).as_str()).is_ok();
        if self.0.channel.is_some() || safe::window().is_some() || win::open_from_start(TITLE).is_err() {
            return Ok(there());
        }
        let (start, mut seen) = (Instant::now(), None);
        while start.elapsed() < Duration::from_secs(20) {
            if act.stopped() {
                return Err(ActError::new("stopped"));
            }
            if there() {
                return Ok(true);
            }
            // Its window is there but its channel is not: an older one, or it is turned off.
            if safe::window().is_some() && seen.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(3) {
                return Ok(false);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Ok(false)
    }

    /// Reads at the start of a run what it may read without a question, for the case that the Safe is locked by the time it is
    /// needed. If it is locked already, the user sees it now, not in the middle of the night.
    pub fn run_begins(&self, run: &str, who: Option<&Identity>, source: &str, entries: Vec<String>) {
        self.0.runs.lock().push(run.into());
        let Some(who) = who.cloned().filter(|_| source.contains("safe.get") || source.contains("auth")) else { return };
        let (me, run, source) = (self.clone(), run.to_string(), source.to_string());
        let mut left = entries;
        std::thread::spawn(move || {
            let mut show = true;
            while !left.is_empty() && me.0.runs.lock().contains(&run) {
                left.retain(|entry| {
                    let Some(v) = me.call(&who, json!({ "want": "allowed", "entry": entry, "show": show })) else { return true };
                    show = false;
                    if v["why"] == "locked" {
                        return true;
                    }
                    for f in v["fields"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                        let needed = f == "password" || source.contains(&format!("\"{f}\"")) || source.contains(&format!("'{f}'"));
                        if needed && f != "code" && !me.0.kept.lock().iter().any(|k| k.is(&run, entry, f)) {
                            me.ask(&who, &run, entry, f, false);
                        }
                    }
                    false
                });
                std::thread::sleep(Duration::from_secs(2));
            }
        });
    }

    pub fn run_over(&self, run: &str) {
        self.0.runs.lock().retain(|r| r != run);
        self.0.kept.lock().retain(|k| k.run != run);
    }
}

impl Kept {
    fn is(&self, run: &str, entry: &str, field: &str) -> bool {
        self.run == run && self.entry.eq_ignore_ascii_case(entry) && self.field == field
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_of_the_safe() {
        assert_eq!(understood(&json!({ "state": "value", "value": "x", "days": null, "copy": "t" })), Said::Value { value: "x".into(), ticket: Some("t".into()), days: None });
        assert_eq!(understood(&json!({ "state": "waiting", "why": "locked", "copy": true })), Said::Locked { copy: true });
        assert_eq!(understood(&json!({ "state": "waiting", "why": "connect" })), Said::Asked);
        assert_eq!(understood(&json!({ "state": "declined" })), Said::Declined);
        assert!(matches!(understood(&json!({ "state": "something new" })), Said::Error { code, .. } if code == "version"));
    }

    #[test]
    fn nobody_there() {
        let r = Reader::new(Some(if cfg!(windows) { r"\\.\pipe\perecix-nobody-is-there".into() } else { "/nobody/is/there".into() }));
        let who = Identity { id: "a".into(), name: "A".into(), hash: String::new() };
        assert!(r.ask(&who, "run", "Sample", "password", true).is_none());
        assert_eq!(r.state(), json!({ "state": "stopped" }));
    }
}
