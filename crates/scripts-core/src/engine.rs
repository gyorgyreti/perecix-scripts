//! Runs the scripts: starts Python, answers what it asks, and keeps everything that happens.
//!
//! What a script asks of the computer (clicking, the Safe, the clipboard) is done by the app (`Host`).

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};
use serde_json::{json, Value};

use crate::inputs::{self, Wrong};
use crate::library::{Content, Library, Standing};
use crate::mask::Mask;
use crate::meta::Meta;
use crate::programs::{self, Installed, Need};
use crate::python::Python;
use crate::run::{redact, Run, State, Step, StepState, Turn, Who, Why};
use crate::stats::{Entry, Stats};
use crate::{now, now_ms, read_json, write_json};

const KEPT_RUNS: usize = 300;
/// It is cut only after the secrets have been taken out: half of one would not be found.
const LONGEST_LINE: usize = 4000;
/// Scripts in scripts in scripts.
const DEEPEST: usize = 6;

/// What could not be done: a word for the program, a text for people.
#[derive(Clone, Debug, PartialEq)]
pub struct ActError {
    pub code: &'static str,
    pub text: String,
}

/// The code of `ActError::unreadable`.
pub const UNREADABLE: &str = "unreadable";

impl ActError {
    /// Nothing could be seen in a window now. While it opens, closes or draws itself this passes, so it is worth looking again.
    pub fn unreadable(why: &str) -> Self {
        let why = if why.is_empty() { String::new() } else { format!(": {why}") };
        Self { code: UNREADABLE, text: format!("the window could not be read{why}") }
    }
    pub fn new(text: impl Into<String>) -> Self {
        Self { code: "", text: text.into() }
    }
    pub fn not_allowed(what: &str) -> Self {
        Self { code: "not-allowed", text: format!("\"{what}\" is not in the script's uses") }
    }
}

/// The app around the engine.
pub trait Host: Send + Sync + 'static {
    /// Does what the script asks; it may take long.
    fn act(&self, act: &Act, what: &str, data: &Value) -> Result<Value, ActError>;
    /// The step is over, or somebody else finishes it: it can't keep the mouse. If it has `failed`, nor what it has copied.
    fn step_over(&self, _run: &str, _step: &str, _failed: bool) {}
    fn run_over(&self, _run: &Run) {}
    /// A run has just been started, of this script, which may ask for these entries of the Safe.
    fn run_begins(&self, _run: &str, _who: Option<&Identity>, _source: &str, _entries: Vec<String>) {}
    fn changed(&self, _run: &Run) {}
}

/// Why a script does not start.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum StartError {
    NoSuchScript,
    NotApproved,
    Broken { text: String },
    OtherSystem { systems: Vec<String> },
    Missing { needs: Vec<Need> },
    Inputs { wrong: Vec<Wrong> },
    AlreadyRunning,
    Python { text: String },
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoSuchScript => f.write_str("There is no such script."),
            Self::NotApproved => f.write_str("Did not start. The user has not approved this script as it is now."),
            Self::Broken { text } => write!(f, "Did not start. The script is wrong: {text}"),
            Self::OtherSystem { systems } => write!(f, "Did not start. It runs only on {}.", systems.join(", ")),
            Self::Missing { needs } => {
                let list: Vec<String> = needs.iter().map(|n| if n.version.is_empty() { n.name.clone() } else { format!("{} {} or newer", n.name, n.version) }).collect();
                write!(f, "Did not start. Missing from this computer: {}.", list.join(", "))
            }
            Self::Inputs { wrong } => {
                let list: Vec<String> = wrong.iter().map(|w| if w.at.is_empty() { w.text.clone() } else { format!("{}: {}", w.at, w.text) }).collect();
                write!(f, "Did not start. The inputs are wrong: {}", list.join("; "))
            }
            Self::AlreadyRunning => f.write_str("Did not start. It is already running."),
            Self::Python { text } => write!(f, "Did not start. Python is not ready: {text}"),
        }
    }
}

/// How somebody ends their turn.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Done(Value),
    /// The script should try the failed step again.
    Retry,
    /// It can't be done: the run fails.
    GiveUp,
}

/// Python with everything it starts. Dropping it ends them all, except what a script has left running with `launch`.
struct Process {
    child: Child,
    #[cfg(windows)]
    job: windows_sys::Win32::Foundation::HANDLE,
}
#[cfg(windows)]
unsafe impl Send for Process {}

impl Process {
    fn new(child: Child) -> Self {
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::System::JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_BREAKAWAY_OK, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            };
            let job = unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;
                SetInformationJobObject(job, JobObjectExtendedLimitInformation, std::ptr::from_ref(&limits).cast(), std::mem::size_of_val(&limits) as u32);
                AssignProcessToJobObject(job, child.as_raw_handle() as _);
                job
            };
            Self { child, job }
        }
        #[cfg(not(windows))]
        Self { child }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.job);
        }
        // It leads a group of its own (`spawn`). Until it is waited for, no other process can have its number.
        #[cfg(unix)]
        unsafe {
            libc::killpg(self.child.id() as i32, libc::SIGKILL);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Which script it is, for the Safe: what the user allows there holds for this content.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Identity {
    pub id: String,
    pub name: String,
    pub hash: String,
}

pub struct Live {
    run: Mutex<Run>,
    /// None if what runs is not what the user has approved (a trial step by step).
    identity: Option<Identity>,
    mask: Mutex<Mask>,
    was: Mutex<(State, bool)>,
    changed: Condvar,
    meta: Meta,
    schema: String,
    input: Mutex<Option<ChildStdin>>,
    process: Mutex<Option<Process>>,
    secret_nodes: Vec<String>,
    /// Before the next step of a run that goes step by step.
    go: AtomicBool,
    dirty: AtomicBool,
    depth: usize,
}

impl Live {
    fn over(&self) -> bool {
        self.run.lock().ended != 0
    }
    fn reply(&self, id: u64, answer: Result<Value, ActError>) {
        let line = match answer {
            Ok(v) => json!({ "id": id, "value": v }),
            Err(e) => json!({ "id": id, "error": e.text, "code": e.code }),
        };
        if let Some(i) = self.input.lock().as_mut() {
            let _ = writeln!(i, "{line}").and_then(|()| i.flush());
        }
    }
}

pub struct Engine {
    pub library: Library,
    pub python: Python,
    pub stats: Stats,
    host: Box<dyn Host>,
    dir: PathBuf,
    live: Mutex<BTreeMap<String, Arc<Live>>>,
    count: AtomicU64,
    /// The AI has this many seconds for its turn, then the user is asked.
    pub ai_patience: AtomicU64,
}

/// What a script asks, while it is being done.
pub struct Act<'a> {
    engine: &'a Arc<Engine>,
    live: &'a Arc<Live>,
    pub step: Option<String>,
}

impl Act<'_> {
    pub fn meta(&self) -> &Meta {
        &self.live.meta
    }
    pub fn run_id(&self) -> String {
        self.live.run.lock().id.clone()
    }
    pub fn stopped(&self) -> bool {
        self.live.over()
    }
    /// An event for the log, as a word of the app.
    pub fn event(&self, what: &str, data: Option<&str>) {
        self.engine.change(self.live, |r| r.say(now(), "event", what, data, self.step.as_deref()));
    }
    pub fn identity(&self) -> Option<&Identity> {
        self.live.identity.as_ref()
    }
    /// The script knows it from now on, but nobody can read it from what the script says.
    pub fn hide(&self, secret: &str) {
        self.live.mask.lock().add(secret);
    }
    /// From here on an AI can't get this step.
    pub fn secret(&self) {
        self.engine.change(self.live, |r| {
            if let Some(s) = self.step.as_deref().and_then(|s| r.step(s)) {
                s.secret = true;
            }
        });
    }
    /// Waits for the user. It goes on by itself when `ready`, or when the user says so in the app.
    pub fn hold(&self, what: &str, mut ready: impl FnMut() -> bool) -> Result<(), ActError> {
        let Some(step) = self.step.clone() else { return Err(ActError::new("this works only inside a step")) };
        let turn = Turn { who: Who::You, why: Why::Hold, text: what.into(), error: String::new(), returns: BTreeMap::new(), can_retry: false, since: now(), by: String::new(), ask: 0 };
        self.engine.change(self.live, |r| {
            r.say(now(), "event", "hold", Some(what), Some(&step));
            if let Some(s) = r.step(&step) {
                s.turn = Some(turn);
            }
        });
        loop {
            if self.stopped() {
                return Err(ActError::new("stopped"));
            }
            if ready() {
                self.engine.change(self.live, |r| {
                    if let Some(s) = r.step(&step) {
                        s.turn = None;
                    }
                });
                return Ok(());
            }
            let mut r = self.live.run.lock();
            if r.step(&step).is_none_or(|s| s.turn.is_none()) {
                return Ok(());
            }
            self.live.changed.wait_for(&mut r, Duration::from_millis(250));
        }
    }
    /// While the run is paused.
    pub fn while_paused(&self) {
        self.engine.while_paused(self.live);
    }
}

impl Engine {
    /// `dir`: where the runs are kept; only the app writes there.
    pub fn new(library: Library, python: Python, dir: PathBuf, host: Box<dyn Host>) -> std::io::Result<Arc<Self>> {
        std::fs::create_dir_all(dir.join("runs"))?;
        let e = Arc::new(Self { library, python, stats: Stats::new(dir.join("stats.jsonl")), host, dir, live: Mutex::default(), count: AtomicU64::new(0), ai_patience: AtomicU64::new(30 * 60) });
        e.recall();
        let weak = Arc::downgrade(&e);
        std::thread::spawn(move || {
            while let Some(e) = weak.upgrade() {
                e.tick();
                drop(e);
                std::thread::sleep(Duration::from_millis(500));
            }
        });
        Ok(e)
    }

    fn run_file(&self, id: &str) -> PathBuf {
        self.dir.join("runs").join(format!("{id}.json"))
    }

    /// The runs of before. Those that were going on then have been interrupted.
    fn recall(&self) {
        let mut runs: Vec<Run> = std::fs::read_dir(self.dir.join("runs")).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "json")).filter_map(|e| read_json(&e.path())).collect();
        runs.sort_by(|a, b| b.id.cmp(&a.id));
        for r in runs.drain(KEPT_RUNS.min(runs.len())..) {
            let _ = std::fs::remove_file(self.run_file(&r.id));
        }
        let mut live = self.live.lock();
        for mut r in runs {
            if r.ended == 0 {
                r.close(now(), State::Interrupted, String::new());
                let _ = write_json(&self.run_file(&r.id), &r);
            }
            live.insert(r.id.clone(), Arc::new(Self::finished(r)));
        }
    }

    fn finished(r: Run) -> Live {
        Live { was: Mutex::new((r.state, false)), run: Mutex::new(r), identity: None, mask: Mutex::default(), changed: Condvar::new(), meta: Meta::default(), schema: String::new(), input: Mutex::default(), process: Mutex::default(), secret_nodes: vec![], go: AtomicBool::new(false), dirty: AtomicBool::new(false), depth: 0 }
    }

    // ---- What the app sees

    /// The newest first, without their logs.
    pub fn runs(&self) -> Vec<Run> {
        let all: Vec<Arc<Live>> = self.live.lock().values().rev().cloned().collect();
        all.iter().map(|l| { let r = l.run.lock(); Run { log: vec![], flow: Value::Null, ..r.clone() } }).collect()
    }
    pub fn run(&self, id: &str) -> Option<Run> {
        self.get(id).map(|l| l.run.lock().clone())
    }
    fn get(&self, id: &str) -> Option<Arc<Live>> {
        self.live.lock().get(id).cloned()
    }
    pub fn busy(&self) -> bool {
        self.live.lock().values().any(|l| !l.over())
    }

    /// Why it could not be started now; an empty list: it can.
    pub fn needs(&self, meta: &Meta, id: &str) -> Vec<Need> {
        programs::needs(meta, &Installed::read(), &self.library.prefs(id).paths)
    }

    /// Changes a run, counts its time, and tells everybody.
    fn change<T>(&self, l: &Arc<Live>, f: impl FnOnce(&mut Run) -> T) -> T {
        let children = |id: &str| self.get(id).map(|c| c.run.lock().state);
        let (out, copy) = {
            // The states of the runs inside, before this one is locked.
            let inside: BTreeMap<String, State> = {
                let ids: Vec<String> = l.run.lock().steps.iter().filter_map(|s| s.child.clone()).collect();
                ids.into_iter().filter_map(|c| children(&c).map(|s| (c, s))).collect()
            };
            let look = |id: &str| inside.get(id).copied();
            let mut r = l.run.lock();
            let mut was = l.was.lock();
            *was = r.settle(now_ms(), *was, &look);
            let out = f(&mut r);
            *was = r.settle(now_ms(), *was, &look);
            (out, r.clone())
        };
        l.changed.notify_all();
        l.dirty.store(true, Ordering::Release);
        self.host.changed(&copy);
        if let Some(p) = copy.parent.as_deref().and_then(|p| self.get(p)).filter(|p| !p.over()) {
            self.follow(&p);
        }
        out
    }

    /// The state of a run follows that of the one inside it.
    fn follow(&self, l: &Arc<Live>) {
        self.change(l, |_| ());
    }

    fn tick(&self) {
        let all: Vec<Arc<Live>> = self.live.lock().values().cloned().collect();
        let patience = self.ai_patience.load(Ordering::Relaxed);
        for l in all {
            let late: Vec<String> = {
                let r = l.run.lock();
                let late = |t: &Turn| t.who == Who::Ai && now().saturating_sub(t.since) >= patience;
                if r.ended != 0 { vec![] } else { r.steps.iter().filter(|s| s.turn.as_ref().is_some_and(late)).map(|s| s.id.clone()).collect() }
            };
            for s in late {
                self.to_user(&l, &s, "ai-late");
            }
            if l.dirty.swap(false, Ordering::AcqRel) {
                let r = l.run.lock().clone();
                let _ = write_json(&self.run_file(&r.id), &r);
            }
        }
    }

    // ---- Starting

    pub fn start(self: &Arc<Self>, id: &str, inputs: Value, by: &str) -> Result<String, StartError> {
        let a = match self.library.runnable(id) {
            Some(a) => a,
            None if self.library.content(id).is_none() => return Err(StartError::NoSuchScript),
            None => return Err(StartError::NotApproved),
        };
        self.launch(id, a.content, &a.lock, inputs, by, false, None)
    }

    /// Step by step, started by the user in the app's window with this content in sight. It need not be approved.
    pub fn try_out(self: &Arc<Self>, id: &str, content: Content, inputs: Value) -> Result<String, StartError> {
        let meta = Meta::read(id, &content.source).map_err(|text| StartError::Broken { text })?;
        let lock = self.python.lock(&meta).map_err(|text| StartError::Python { text })?;
        self.launch(id, content, &lock, inputs, "you", true, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn launch(self: &Arc<Self>, id: &str, content: Content, lock: &str, inputs: Value, by: &str, stepwise: bool, inside: Option<(&Arc<Live>, &str)>) -> Result<String, StartError> {
        let meta = Meta::read(id, &content.source).map_err(|text| StartError::Broken { text })?;
        if !meta.systems.iter().any(|s| s == programs::THIS) {
            return Err(StartError::OtherSystem { systems: meta.systems });
        }
        let needs: Vec<Need> = self.needs(&meta, id).into_iter().filter(|n| !n.ok).collect();
        if !needs.is_empty() {
            return Err(StartError::Missing { needs });
        }
        let inputs = if inputs.is_null() { json!({}) } else { inputs };
        inputs::check(&content.schema, &inputs).map_err(|wrong| StartError::Inputs { wrong })?;
        if let Some(e) = inputs::safe_entries(&content.schema, &inputs).into_iter().find(|e| !meta.may("safe", e)) {
            return Err(StartError::Inputs { wrong: vec![Wrong { at: String::new(), text: format!("the script may not use this Safe entry: {e}") }] });
        }
        let python = self.python.prepare(&meta, lock).map_err(|text| StartError::Python { text })?;
        let flow = self.python.describe(&content).map_err(|text| StartError::Python { text })?;
        if let Some(e) = flow["error"].as_str() {
            return Err(StartError::Broken { text: format!("{e} (line {})", flow["line"]) });
        }
        let mut secret_nodes = Vec::new();
        find_secret(&flow["steps"], &mut secret_nodes);

        let prefs = self.library.prefs(id);
        let at = now_ms();
        // They sort by time.
        let run_id = format!("{at:013}-{:03}", self.count.fetch_add(1, Ordering::Relaxed) % 1000);
        let mut run = Run {
            id: run_id.clone(), script: id.into(), name: meta.name.clone(), version: meta.version, by: by.into(), parent: inside.map(|p| p.0.run.lock().id.clone()), inputs: inputs.clone(), flow: flow["steps"].clone(),
            ai_on_error: prefs.ai_on_error, stepwise, state: State::Running, paused: false, steps: vec![], log: vec![], result: json!({}), error: String::new(), started: at / 1000, ended: 0, work_ms: 0, ai_ms: 0, you_ms: 0, counted: at,
        };
        run.say(at / 1000, "event", "started", Some(by), None);
        let identity = self.library.runnable(id).filter(|a| a.content == content).map(|_| Identity { id: id.into(), name: meta.name.clone(), hash: content.hash() });
        let mut entries: Vec<String> = meta.of("safe").filter(|e| *e != "*").map(Into::into).collect();
        for e in inputs::safe_entries(&content.schema, &inputs) {
            if !entries.iter().any(|x| x.eq_ignore_ascii_case(&e)) {
                entries.push(e);
            }
        }
        let live = Arc::new(Live {
            identity, mask: Mutex::new(Mask::naming(meta.uses.iter().filter_map(|u| u.strip_prefix("safe:")).map(|e| e.trim().to_string()))), run: Mutex::new(run), was: Mutex::new((State::Running, true)), changed: Condvar::new(), meta, schema: content.schema.clone(), input: Mutex::default(), process: Mutex::default(), secret_nodes,
            go: AtomicBool::new(false), dirty: AtomicBool::new(true), depth: inside.map_or(0, |p| p.0.depth + 1),
        });
        {
            let mut all = self.live.lock();
            // Another one at the same time would do everything twice.
            if inside.is_none() && all.values().any(|l| !l.over() && l.run.lock().script == id) {
                return Err(StartError::AlreadyRunning);
            }
            all.insert(run_id.clone(), live.clone());
        }
        self.host.run_begins(&run_id, live.identity.as_ref(), &content.source, entries);
        if let Err(e) = self.spawn(&live, &python, &content.source) {
            self.end(&live, State::Failed, e.to_string());
            return Err(StartError::Python { text: e.to_string() });
        }
        if let Some((parent, step)) = inside {
            self.change(parent, |r| {
                if let Some(s) = r.step(step) {
                    s.child = Some(run_id.clone());
                }
            });
        }
        self.change(&live, |_| ());
        Ok(run_id)
    }

    fn spawn(self: &Arc<Self>, l: &Arc<Live>, python: &std::path::Path, source: &str) -> std::io::Result<()> {
        let mut c = Command::new(python);
        c.args(["-I", "-u"]).arg(self.python.start_file()).arg("run").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // CREATE_NO_WINDOW
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut c, 0);
        // Beside its file, as if it had been started there.
        c.current_dir(self.library.folder());
        let mut child = c.spawn()?;
        let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        *l.process.lock() = Some(Process::new(child));
        let script = l.run.lock().script.clone();
        if let Some(mut i) = stdin {
            let start = json!({ "name": format!("{script}.py"), "source": source, "inputs": l.run.lock().inputs, "uses": l.meta.uses });
            writeln!(i, "{start}").and_then(|()| i.flush())?;
            *l.input.lock() = Some(i);
        }
        if let Some(err) = stderr {
            let (e, l) = (self.clone(), l.clone());
            std::thread::spawn(move || {
                for line in BufReader::new(err).split(b'\n').map_while(Result::ok) {
                    let text = l.mask.lock().text(&String::from_utf8_lossy(&line));
                    if !text.trim().is_empty() && !l.over() {
                        e.change(&l, |r| r.say(now(), "output", text.trim_end(), None, None));
                    }
                }
            });
        }
        if let Some(out) = stdout {
            let (e, l) = (self.clone(), l.clone());
            std::thread::spawn(move || {
                for line in BufReader::new(out).split(b'\n').map_while(Result::ok) {
                    if let Ok(m) = serde_json::from_slice::<Value>(&line) {
                        e.told(&l, m);
                    }
                }
                if !l.over() {
                    e.end(&l, State::Failed, "the script ended unexpectedly".into());
                }
            });
        }
        Ok(())
    }

    // ---- What the script says

    fn told(self: &Arc<Self>, l: &Arc<Live>, m: Value) {
        // Only what it asks to be done may have a secret of the Safe in it.
        let m = match m["t"].as_str() {
            Some("act") => m,
            Some("script") if l.mask.lock().value(m["inputs"].clone()) != m["inputs"] => {
                return l.reply(m["id"].as_u64().unwrap_or_default(), Err(ActError::new("what was read from the Safe can't be given to another script: that one can read it itself")));
            }
            _ => {
                let mask = l.mask.lock();
                // These are the engine's own.
                let own = |k: &str| ["t", "id", "step", "node", "parent"].contains(&k);
                m.as_object().cloned().unwrap_or_default().into_iter().map(|(k, v)| if own(&k) { (k, v) } else { let v = mask.value(v); (k, v) }).collect()
            }
        };
        let step = m["step"].as_str().unwrap_or_default().to_string();
        let text = |k: &str| m[k].as_str().unwrap_or_default().to_string();
        match m["t"].as_str().unwrap_or_default() {
            "log" => self.change(l, |r| r.say(now(), &text("level"), &text("text").chars().take(LONGEST_LINE).collect::<String>(), None, m["step"].as_str())),
            "result" => self.change(l, |r| {
                if let (Some(to), Some(from)) = (r.result.as_object_mut(), m["values"].as_object()) {
                    to.extend(from.clone());
                }
            }),
            "keep" => self.change(l, |r| {
                if let Some(s) = r.step(&step) {
                    s.keeps = true;
                }
            }),
            "retry" => self.change(l, |r| r.say(now(), "event", "retry", Some(&text("error")), Some(&step))),
            "end" => self.step_over(l, &step, StepState::Done, "", Some(m["result"].clone())),
            "skip" => self.step_over(l, &step, StepState::Skipped, "", None),
            // Because of something in it, which has been told already.
            "failed" => self.step_over(l, &step, StepState::Failed, &text("error"), None),
            "over" => match m["error"].as_str() {
                Some(e) => self.end(l, State::Failed, e.into()),
                None => self.end(l, State::Done, String::new()),
            },
            // The rest is a question.
            kind => {
                let (e, l, kind) = (self.clone(), l.clone(), kind.to_string());
                std::thread::spawn(move || e.asked(&l, &kind, &m));
            }
        }
    }

    fn step_over(&self, l: &Arc<Live>, id: &str, state: StepState, error: &str, result: Option<Value>) {
        let run = l.run.lock().id.clone();
        self.host.step_over(&run, id, state != StepState::Done);
        self.change(l, |r| {
            let mut name = None;
            if let Some(s) = r.step(id).filter(|s| s.state == StepState::Running) {
                s.state = state;
                s.ended = now();
                s.turn = None;
                s.error = redact(error);
                s.result = result.unwrap_or_default();
                name = Some(s.name.clone());
            }
            if let Some(n) = name {
                let what = match state { StepState::Done => "step-done", StepState::Failed => "step-failed", _ => "step-skipped" };
                r.say(now(), "event", what, Some(&n), Some(id));
            }
        });
    }

    fn while_paused(&self, l: &Live) {
        let mut r = l.run.lock();
        while r.paused && r.ended == 0 {
            l.changed.wait_for(&mut r, Duration::from_millis(500));
        }
    }

    fn asked(self: &Arc<Self>, l: &Arc<Live>, kind: &str, m: &Value) {
        let id = m["id"].as_u64().unwrap_or_default();
        let text = |k: &str| m[k].as_str().unwrap_or_default().to_string();
        let step = text("step");
        let returns: BTreeMap<String, String> = m["returns"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().into())).collect();
        match kind {
            "begin" => {
                if l.run.lock().stepwise {
                    self.change(l, |r| {
                        r.paused = true;
                        r.say(now(), "event", "next", Some(&text("name")), None);
                    });
                    l.go.store(false, Ordering::Release);
                }
                self.while_paused(l);
                self.change(l, |r| {
                    let secret = l.secret_nodes.contains(&text("node"));
                    if let Some(s) = r.step(&step) {
                        (s.state, s.turn, s.child, s.tries) = (StepState::Running, None, None, m["tries"].as_u64().unwrap_or(1) as u32);
                    } else {
                        r.steps.push(new_step(&step, &text("node"), &text("name"), m["parent"].as_str(), secret));
                    }
                });
                l.reply(id, Ok(Value::Null));
            }
            "turn" => {
                let who = if text("who") == "ai" { Who::Ai } else { Who::You };
                self.while_paused(l);
                let key = format!("{}#t{id}", text("node"));
                self.change(l, |r| {
                    let mut s = new_step(&key, &text("node"), &text("name"), m["parent"].as_str(), false);
                    s.turn = Some(Turn { who, why: Why::Turn, text: text("text"), error: String::new(), returns, can_retry: false, since: now(), by: String::new(), ask: id });
                    r.steps.push(s);
                    r.say(now(), "event", if who == Who::Ai { "turn-ai" } else { "turn-you" }, Some(&text("name")), Some(&key));
                });
            }
            "fail" => {
                let run = l.run.lock().id.clone();
                self.host.step_over(&run, &step, true);
                let error = redact(&text("error"));
                self.change(l, |r| {
                    let ai = r.ai_on_error && !r.steps.iter().any(|s| s.id == step && s.secret);
                    let who = if ai { Who::Ai } else { Who::You };
                    r.say(now(), "error", &error, None, Some(&step));
                    r.say(now(), "event", if ai { "to-ai" } else { "to-you" }, None, Some(&step));
                    if let Some(s) = r.step(&step) {
                        s.error = error.clone();
                        s.turn = Some(Turn { who, why: Why::Failed, text: text("task"), error, returns, can_retry: m["once"] != true, since: now(), by: String::new(), ask: id });
                    }
                });
            }
            "script" => {
                let r = self.other_script(l, &step, &text("name"), &m["inputs"]);
                l.reply(id, r);
            }
            "act" => {
                self.while_paused(l);
                let act = Act { engine: self, live: l, step: m["step"].as_str().map(Into::into) };
                let r = self.host.act(&act, &text("what"), m);
                l.reply(id, r);
            }
            _ => l.reply(id, Err(ActError::new(format!("unknown question: {kind}")))),
        }
    }

    fn other_script(self: &Arc<Self>, l: &Arc<Live>, step: &str, id: &str, inputs: &Value) -> Result<Value, ActError> {
        if !l.meta.may("script", id) {
            return Err(ActError::not_allowed(&format!("script:{id}")));
        }
        if l.depth >= DEEPEST {
            return Err(ActError::new("too many scripts in each other"));
        }
        let a = self.library.runnable(id).ok_or_else(|| ActError::new(format!("{id}: {}", StartError::NotApproved)))?;
        let by = l.run.lock().by.clone();
        let run = self.launch(id, a.content, &a.lock, inputs.clone(), &by, false, Some((l, step))).map_err(|e| ActError::new(format!("{id}: {e}")))?;
        let Some(child) = self.get(&run) else { return Err(ActError::new("gone")) };
        let mut r = child.run.lock();
        while r.ended == 0 {
            child.changed.wait_for(&mut r, Duration::from_millis(500));
            if l.over() {
                drop(r);
                self.stop(&run);
                return Err(ActError::new("stopped"));
            }
        }
        match r.state {
            State::Done => Ok(r.result.clone()),
            State::Stopped => Err(ActError::new(format!("{} was stopped", r.name))),
            _ => Err(ActError::new(format!("{}: {}", r.name, r.error))),
        }
    }

    fn end(&self, l: &Arc<Live>, state: State, error: String) {
        let done = self.change(l, |r| {
            if r.ended != 0 {
                return None;
            }
            r.close(now(), state, error);
            let what = match state { State::Done => "done", State::Failed => "failed", _ => "stopped" };
            r.say(now(), "event", what, None, None);
            Some(r.clone())
        });
        *l.input.lock() = None;
        *l.process.lock() = None;
        let Some(r) = done else { return };
        self.stats.add(&Entry { script: r.script.clone(), name: r.name.clone(), at: r.started, work_ms: r.work_ms, wait_ms: r.ai_ms + r.you_ms });
        self.host.run_over(&r);
    }

    // ---- What the user or an AI does with a run

    pub fn stop(&self, id: &str) {
        let Some(l) = self.get(id) else { return };
        if l.over() {
            return;
        }
        let children: Vec<String> = l.run.lock().steps.iter().filter(|s| s.state == StepState::Running).filter_map(|s| s.child.clone()).collect();
        self.end(&l, State::Stopped, String::new());
        children.iter().for_each(|c| self.stop(c));
    }
    pub fn stop_all(&self) {
        let ids: Vec<String> = self.live.lock().iter().filter(|(_, l)| !l.over()).map(|(k, _)| k.clone()).collect();
        ids.iter().for_each(|id| self.stop(id));
    }

    /// Before its next step or its next move. `false`: it goes on (in a step by step run: until the next one).
    pub fn pause(&self, id: &str, on: bool) {
        if let Some(l) = self.get(id).filter(|l| !l.over()) {
            self.change(&l, |r| r.paused = on);
            l.go.store(!on, Ordering::Release);
        }
    }

    /// Ends the turn of a step. `by`: `you`, or the name of an AI, which can only answer what is the AI's.
    pub fn answer(&self, run: &str, step: &str, by: &str, answer: Answer) -> Result<(), String> {
        let l = self.get(run).ok_or("there is no such run")?;
        let you = by == "you";
        let turn = {
            let mut r = l.run.lock();
            let t = r.step(step).and_then(|s| s.turn.clone()).ok_or("nobody is waited for here")?;
            if !you && t.who != Who::Ai {
                return Err("this is the user's turn, not the AI's".into());
            }
            t
        };
        if let Answer::Done(v) = &answer {
            let missing: Vec<&str> = turn.returns.keys().filter(|k| v.get(k.as_str()).is_none()).map(String::as_str).collect();
            if !missing.is_empty() {
                return Err(format!("the result has to have: {}", missing.join(", ")));
            }
        }
        if answer == Answer::Retry && !turn.can_retry {
            return Err("this step can't be tried again".into());
        }
        // Nobody else has answered it in the meantime.
        let mine = self.change(&l, |r| {
            let s = r.step(step)?;
            let t = s.turn.take_if(|t| t.ask == turn.ask && t.since == turn.since)?;
            if t.why != Why::Hold && matches!(answer, Answer::Done(_)) {
                s.by = by.into();
            }
            let what = match &answer { Answer::Done(_) => "answered", Answer::Retry => "again", Answer::GiveUp => "given-up" };
            r.say(now(), "event", what, Some(by), Some(step));
            Some(t)
        });
        let Some(t) = mine else { return Err("it has already gone on".into()) };
        match (t.why, answer) {
            (Why::Hold, Answer::GiveUp) => self.stop(run),
            (Why::Hold, _) => {}
            (Why::Turn, Answer::GiveUp) => {
                self.step_over(&l, step, StepState::Failed, "", None);
                l.reply(t.ask, Err(ActError { code: "given-up", text: "the task could not be done".into() }));
            }
            (Why::Turn, Answer::Done(v)) => {
                self.step_over(&l, step, StepState::Done, "", Some(v.clone()));
                l.reply(t.ask, Ok(v));
            }
            (Why::Turn, Answer::Retry) => {}
            (Why::Failed, Answer::Retry) => l.reply(t.ask, Ok(json!({ "do": "retry" }))),
            (Why::Failed, Answer::Done(v)) => {
                self.step_over(&l, step, StepState::Done, "", Some(v.clone()));
                l.reply(t.ask, Ok(json!({ "do": "result", "result": v })));
            }
            (Why::Failed, Answer::GiveUp) => {
                self.step_over(&l, step, StepState::Failed, &t.error, None);
                l.reply(t.ask, Ok(json!({ "do": "fail" })));
            }
        }
        Ok(())
    }

    /// The user takes over what the AI has got.
    pub fn take(&self, run: &str, step: &str) {
        if let Some(l) = self.get(run) {
            self.to_user(&l, step, "taken");
        }
    }
    /// The user gives it to an AI, or to another one than now. A step with a password never.
    pub fn hand_over(&self, run: &str, step: &str) -> Result<(), String> {
        let l = self.get(run).ok_or("there is no such run")?;
        self.change(&l, |r| {
            let s = r.step(step).filter(|s| !s.secret).ok_or("an AI can't get this step")?;
            let t = s.turn.as_mut().filter(|t| t.why != Why::Hold).ok_or("nobody is waited for here")?;
            (t.who, t.since, t.by) = (Who::Ai, now(), String::new());
            r.say(now(), "event", "to-ai", None, Some(step));
            Ok(())
        })
    }
    /// An AI has seen that it is its turn.
    pub fn claim(&self, run: &str, step: &str, by: &str) {
        if let Some(l) = self.get(run) {
            self.change(&l, |r| {
                if let Some(t) = r.step(step).and_then(|s| s.turn.as_mut()).filter(|t| t.who == Who::Ai) {
                    t.by = by.into();
                }
            });
        }
    }

    fn to_user(&self, l: &Arc<Live>, step: &str, why: &str) {
        self.change(l, |r| {
            let Some(t) = r.step(step).and_then(|s| s.turn.as_mut()).filter(|t| t.who == Who::Ai) else { return };
            t.who = Who::You;
            r.say(now(), "event", why, None, Some(step));
        });
    }

    /// For an AI: waits until it is its turn or the script is over, but not longer than this.
    pub fn wait(&self, id: &str, most: Duration) -> Option<Run> {
        let l = self.get(id)?;
        let end = Instant::now() + most;
        let mut r = l.run.lock();
        while r.ended == 0 && !r.steps.iter().any(|s| s.turn.as_ref().is_some_and(|t| t.who == Who::Ai)) && !l.changed.wait_until(&mut r, end).timed_out() {}
        Some(r.clone())
    }

    pub fn standing(&self, id: &str) -> Option<Standing> {
        self.library.script(id).map(|s| s.standing)
    }
    pub fn schema_of(&self, run: &str) -> Option<String> {
        self.get(run).map(|l| l.schema.clone())
    }
}

fn new_step(id: &str, node: &str, name: &str, parent: Option<&str>, secret: bool) -> Step {
    Step {
        id: id.into(), node: node.into(), name: name.into(), parent: parent.map(Into::into), state: StepState::Running, turn: None, child: None, secret, by: String::new(), keeps: false, tries: 1, error: String::new(), result: Value::Null,
        started: now(), ended: 0,
    }
}

fn find_secret(steps: &Value, out: &mut Vec<String>) {
    for s in steps.as_array().into_iter().flatten() {
        if s["secret"] == true {
            out.extend(s["id"].as_str().map(Into::into));
        }
        find_secret(&s["children"], out);
        find_secret(&s["otherwise"], out);
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
