use std::collections::HashMap;
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};
use scripts_core::engine::{Act, ActError, Identity, UNREADABLE};
use serde_json::{json, Value};

use crate::reader::Reader;
use crate::uia::{Thing, Uia};
use crate::win::{self, Win};
use crate::{clip, input, safe, text, typing, web};

/// The step that clicks now. The others wait until it is over: there is only one mouse.
#[derive(Default)]
struct Hands {
    of: Option<(String, String)>,
    /// Where we have left the mouse.
    mouse: Option<(i32, i32)>,
}

/// What was copied from the Safe, while it is on the clipboard.
struct Secret {
    run: String,
    number: u32,
}

#[derive(Default)]
pub struct Desk {
    hands: Mutex<Hands>,
    free: Condvar,
    windows: Mutex<HashMap<u64, (String, Win)>>,
    secret: Mutex<Option<Secret>>,
    reader: Reader,
}

type Answer = Result<Value, ActError>;

fn poll<T>(act: &Act, timeout: f64, mut f: impl FnMut() -> Result<Option<T>, ActError>) -> Result<Option<T>, ActError> {
    let end = Instant::now() + Duration::from_secs_f64(timeout.clamp(0.0, 86_400.0));
    loop {
        if act.stopped() {
            return Err(ActError::new("stopped"));
        }
        if let Some(v) = f()? {
            return Ok(Some(v));
        }
        if Instant::now() >= end {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// Like `poll`, for what is read from a window. One that is opening, closing or drawing itself can't be read for a moment: only
/// if it could not be read at all is it an error. So `f` may only look, never press or type.
fn look<T>(act: &Act, timeout: f64, mut f: impl FnMut() -> Result<Option<T>, ActError>) -> Result<Option<T>, ActError> {
    let (mut was_read, mut unread) = (false, None);
    let seen = poll(act, timeout, || match f() {
        Err(e) if e.code == UNREADABLE => {
            unread = Some(e);
            Ok(None)
        }
        r => {
            was_read = true;
            r
        }
    })?;
    match unread {
        Some(e) if seen.is_none() && !was_read => Err(e),
        _ => Ok(seen),
    }
}

impl Desk {
    /// `safe`: the channel of a Safe made for a trial.
    pub fn new(safe: Option<String>) -> Self {
        Self { reader: Reader::new(safe), ..Self::default() }
    }

    /// What reads from the Safe, for the settings page.
    pub fn safe(&self) -> Reader {
        self.reader.clone()
    }

    pub fn act(&self, act: &Act, what: &str, m: &Value) -> Answer {
        win::com();
        let free = act.step.is_none();
        let r = self.one(act, what, m);
        if free {
            // Outside a step it is over at once.
            self.let_go(&act.run_id(), "");
        }
        r
    }

    fn one(&self, act: &Act, what: &str, m: &Value) -> Answer {
        let text = |k: &str| m[k].as_str().unwrap_or_default();
        let timeout = m["timeout"].as_f64().unwrap_or(20.0);
        if ["ui.", "window.", "element."].iter().any(|k| what.starts_with(k)) || what == "safe.copy" {
            self.trusted(act)?;
        }
        match what {
            "ui.open" | "ui.window" => {
                let name = text("name");
                if name.trim().is_empty() || !act.meta().may("ui", name) {
                    return Err(ActError::not_allowed(&format!("ui:{name}")));
                }
                if what == "ui.open" && win::find(name).is_none() {
                    match m["program"].as_str() {
                        Some(p) => {
                            let stem = std::path::Path::new(p).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                            if !act.meta().may("run", &stem) {
                                return Err(ActError::not_allowed(&format!("run:{stem}")));
                            }
                            win::open(p)?;
                        }
                        None => win::open_from_start(name)?,
                    }
                }
                let w = poll(act, timeout, || Ok(win::find(name)))?.ok_or_else(|| ActError::new(format!("there is no such window: {name}")))?;
                self.keep(act, w)
            }
            "ui.password_window" => {
                if !act.meta().uses.iter().any(|u| u == "password-window") {
                    return Err(ActError::not_allowed("password-window"));
                }
                if cfg!(target_os = "macos") {
                    return Err(ActError::new("a Mac does not let other programs use its own window for a password; for one of another program there is ui.window"));
                }
                let w = poll(act, timeout, || Ok(win::password_window()))?.ok_or_else(|| ActError::new("Windows did not ask for a password"))?;
                self.keep(act, w)
            }
            "safe.copy" => {
                let entry = text("entry");
                self.copy_from_safe(act, entry, text("field"))?;
                Ok(Value::Null)
            }
            "safe.get" => {
                let entry = text("entry");
                self.may_read(act, entry)?;
                if act.identity().is_none() {
                    return Err(ActError::new("a script can read from the Safe only as the user has approved it: approve it first"));
                }
                let old = || ActError::new("Perecix Safe can't be read: it has to be 1.3.0 or newer, and connected in Perecix Scripts under Settings › Safe");
                self.reader.read(act, entry, m["field"].as_str().unwrap_or("password"))?.map(Value::from).ok_or_else(old)
            }
            "clipboard.clear" => clip::clear().map(|()| Value::Null),
            "clipboard.set" | "clipboard.get" if !act.meta().uses.iter().any(|u| u == "clipboard") => Err(ActError::not_allowed("clipboard")),
            "clipboard.set" => clip::set(text("text")).map(|()| Value::Null),
            "clipboard.get" => {
                if self.holds_secret() || clip::marked_secret() {
                    return Err(ActError::new("there is a password on the clipboard, a script can't read it"));
                }
                Ok(clip::text()?.into())
            }
            "http" => web::request(act, m, |entry| {
                self.may_read(act, entry)?;
                if let Some(p) = self.reader.read(act, entry, "password")? {
                    return Ok(p);
                }
                // An older Safe, or it is turned off there: with its copy button, as a hand would.
                self.trusted(act)?;
                self.copy_from_safe(act, entry, "password")?;
                let p = clip::text();
                if let Ok(p) = &p {
                    act.hide(p);
                }
                self.forget(None);
                self.let_go(&act.run_id(), act.step.as_deref().unwrap_or_default());
                p
            }),
            _ if what.starts_with("window.") => self.window(act, &what[7..], m, timeout),
            _ if what.starts_with("element.") => self.element(act, &what[8..], m, timeout),
            _ => Err(ActError::new(format!("unknown action: {what}"))),
        }
    }

    /// On a Mac the user has to let the app use other programs. The script waits for that.
    fn trusted(&self, act: &Act) -> Result<(), ActError> {
        if win::trusted() {
            return Ok(());
        }
        if act.step.is_none() {
            return Err(ActError::new("the Mac does not let Perecix Scripts use other programs yet: System Settings › Privacy & Security › Accessibility"));
        }
        act.hold("accessibility", win::trusted)
    }

    // ---- Windows

    fn keep(&self, act: &Act, w: Win) -> Answer {
        // Here a script could show and read any password, or approve itself.
        if safe::is_safe(w) || w.pid() == std::process::id() {
            return Err(ActError::not_allowed(&format!("ui:{}", w.title())));
        }
        let mut all = self.windows.lock();
        let run = act.run_id();
        let id = all.iter().find(|(_, v)| v.0 == run && v.1 == w).map(|(k, _)| *k).unwrap_or_else(|| all.keys().max().unwrap_or(&0) + 1);
        all.insert(id, (run, w));
        Ok(json!({ "id": id, "title": w.title() }))
    }

    fn of(&self, act: &Act, m: &Value) -> Result<Win, ActError> {
        let run = act.run_id();
        let w = m["window"].as_u64().and_then(|id| self.windows.lock().get(&id).filter(|w| w.0 == run).map(|w| w.1));
        w.ok_or_else(|| ActError::new("there is no such window"))
    }

    fn window(&self, act: &Act, what: &str, m: &Value, timeout: f64) -> Answer {
        let w = self.of(act, m)?;
        let text = m["text"].as_str().unwrap_or_default();
        match what {
            "focus" => {
                self.take(act)?;
                w.front()?;
            }
            "press" => {
                let keys = input::parse(m["keys"].as_str().unwrap_or_default())?;
                self.take(act)?;
                w.front()?;
                input::wait_for_hands();
                input::press(&keys)?;
            }
            "type" => {
                self.take(act)?;
                w.front()?;
                self.type_into(act, w, text)?;
            }
            "wait_closed" => {
                poll(act, timeout, || Ok((!w.exists() || !w.visible()).then_some(())))?.ok_or_else(|| ActError::new("the window is still open"))?;
            }
            "wait_connected" => self.connected(act, w, timeout)?,
            _ => return Err(ActError::new(format!("unknown action: window.{what}"))),
        }
        Ok(Value::Null)
    }

    #[cfg(not(windows))]
    fn connected(&self, _: &Act, _: Win, _: f64) -> Result<(), ActError> {
        Err(ActError::new("wait_connected works only on Windows yet; on a Mac wait for something in the window"))
    }

    /// A remote desktop shows the picture of the other computer in a window of its own kind.
    #[cfg(windows)]
    fn connected(&self, act: &Act, w: Win, timeout: f64) -> Result<(), ActError> {
        const PICTURE: [&str; 2] = ["IHWindowClass", "OPWindowClass"];
        let start = Instant::now();
        let mut since: Option<Instant> = None;
        poll(act, timeout, || {
            if start.elapsed() > Duration::from_secs(2) && win::password_window().is_some() {
                return Err(ActError::new("a password is asked for again: the first one may not have been accepted"));
            }
            let there = (w.exists() && w.has_child(&PICTURE)) || win::all().iter().any(|o| o.class() == "TscShellContainerClass" && o.has_child(&PICTURE));
            // For a moment it is there also when the connection fails.
            since = if there { since.or(Some(Instant::now())) } else { None };
            Ok(since.is_some_and(|s| s.elapsed() > Duration::from_millis(1500)).then_some(()))
        })?
        .ok_or_else(|| ActError::new(format!("the remote desktop did not connect in {timeout} seconds")))
    }

    // ---- Buttons and fields

    fn element(&self, act: &Act, what: &str, m: &Value, timeout: f64) -> Answer {
        let w = self.of(act, m)?;
        let (kind, name) = (m["kind"].as_str().unwrap_or("item"), m["name"].as_str());
        let uia = Uia::new()?;
        if what == "exists" {
            // While the window changes, Windows may leave out a part of it without an error, so one look is not enough for a no.
            let mut missed = 0;
            let there = look(act, 10.0, || {
                if !w.exists() {
                    return Ok(Some(false));
                }
                let there = uia.find(w, kind, name)?.is_some_and(|t| !t.offscreen);
                missed += 1;
                Ok((there || missed == 3).then_some(there))
            })?;
            return Ok((there == Some(true)).into());
        }
        let missing = || ActError::new(format!("there is no such {kind} in the window: {}", name.unwrap_or("-")));
        // What has just been opened may still be drawing itself.
        let t = look(act, if what == "wait" { timeout } else { 10.0 }, || {
            if !w.exists() {
                return Err(ActError::new("the window has been closed"));
            }
            Ok(uia.find(w, kind, name)?.filter(|t| t.enabled || what == "text"))
        })?
        .ok_or_else(missing)?;
        match what {
            "wait" => {}
            "text" => return Ok(t.text()?.into()),
            "click" | "double_click" => {
                self.take(act)?;
                t.show();
                // A button can be pressed even if something is in front of it.
                let (once, button) = (what == "click", what == "click" && kind == "button");
                if !(button && (t.press() || !t.waits() && t.invoke())) {
                    let r = self.click(w, &t, if once { 1 } else { 2 });
                    if r.is_err() && !(button && t.invoke()) {
                        return r.map(|_| Value::Null);
                    }
                }
            }
            "clear" | "type" | "paste" => {
                self.take(act)?;
                self.enter(w, &t)?;
                match what {
                    "clear" => {
                        if !typing::clear(w)? {
                            let before = t.written();
                            input::select_all()?;
                            input::delete()?;
                            // It may get to the keys late, and what is written next must not be deleted. An empty field may show
                            // something of its own, such as the places of a date.
                            if poll(act, 2.0, || Ok(t.written().is_none_or(|f| f.trim().is_empty()).then_some(())))?.is_none() && t.written() == before {
                                return Err(ActError::new("the field could not be emptied"));
                            }
                        }
                    }
                    "type" => {
                        let text = m["text"].as_str().unwrap_or_default();
                        self.type_into(act, w, text)?;
                        if m["check"] != false && text::can_be_read_back(text) {
                            // It may show it a little later. A field that does not tell what is in it is not checked.
                            let good = || !w.exists() || t.written().is_none_or(|f| f.chars().count() >= 190_000 || text::is_in(&f, text));
                            poll(act, 3.0, || Ok(good().then_some(())))?.ok_or_else(|| ActError::new("the field does not have in it what was typed"))?;
                        }
                    }
                    _ => {
                        let arrived = self.paste(act, w, &t, m["check"] != false);
                        // Also after an error: what has come from the Safe does not stay there.
                        self.forget(None);
                        arrived?;
                    }
                }
            }
            _ => return Err(ActError::new(format!("unknown action: element.{what}"))),
        }
        Ok(Value::Null)
    }

    fn click(&self, w: Win, t: &Thing, times: u32) -> Result<(), ActError> {
        w.front()?;
        let (x, y) = t.middle().ok_or_else(|| ActError::new(format!("it can't be seen: {}", t.name)))?;
        let there = win::at(x, y);
        if there != w && !there.owned_by(w) && there.pid() != w.pid() {
            return Err(ActError::new(format!("another window is in front of it: {}", there.title())));
        }
        input::wait_for_hands();
        input::click(x, y, times)?;
        self.hands.lock().mouse = Some(input::cursor());
        Ok(())
    }

    /// The writing goes into this field from now on, or there is an error.
    fn enter(&self, w: Win, t: &Thing) -> Result<(), ActError> {
        w.front()?;
        t.show();
        if t.focus().is_err() || !t.has_focus() {
            std::thread::sleep(Duration::from_millis(100));
            if !t.has_focus() {
                self.click(w, t, 1)?;
                std::thread::sleep(Duration::from_millis(100));
            }
            if !t.has_focus() {
                return Err(ActError::new(format!("the field could not be chosen: {}", t.name)));
            }
        }
        input::wait_for_hands();
        Ok(())
    }

    /// Pastes, and looks whether it has got there. What is on the clipboard is only compared here: it never gets into an error.
    fn paste(&self, act: &Act, w: Win, t: &Thing, check: bool) -> Result<(), ActError> {
        let copied = clip::text().unwrap_or_default();
        let (before, was_filled) = (t.written(), t.filled());
        input::paste()?;
        let start = Instant::now();
        let seen = poll(act, 3.0, || {
            // The other program reads the clipboard only now.
            if start.elapsed() < Duration::from_millis(400) {
                return Ok(None);
            }
            Ok(if check && w.exists() { text::pasted(&copied, before.as_deref(), t.written().as_deref(), was_filled, t.filled()) } else { Some(true) })
        })?;
        match seen {
            Some(true) => Ok(()),
            Some(false) => {
                act.event("paste-unknown", None);
                Ok(())
            }
            None => Err(ActError::new("what was pasted did not get into the field")),
        }
    }

    fn type_into(&self, act: &Act, w: Win, text: &str) -> Result<(), ActError> {
        input::wait_for_hands();
        typing::text(w, text, || {
            if act.stopped() {
                return Err(ActError::new("stopped"));
            }
            if w.is_front() { Ok(()) } else { Err(ActError::new("another window came forward while typing")) }
        })
    }

    // ---- The mouse, one step at a time

    fn take(&self, act: &Act) -> Result<(), ActError> {
        let me = (act.run_id(), act.step.clone().unwrap_or_default());
        let moved = {
            let mut h = self.hands.lock();
            let mut told = false;
            while h.of.as_ref().is_some_and(|o| *o != me) {
                if act.stopped() {
                    return Err(ActError::new("stopped"));
                }
                if !told {
                    act.event("mouse-taken", None);
                    told = true;
                }
                self.free.wait_for(&mut h, Duration::from_millis(250));
            }
            h.of = Some(me);
            let now = input::cursor();
            h.mouse.is_some_and(|m| (m.0 - now.0).abs() + (m.1 - now.1).abs() > 12)
        };
        if !win::input_desktop() {
            act.hold("locked", win::input_desktop)?;
        }
        if moved && act.step.is_some() {
            // The user works too: they say when it can go on.
            act.hold("mouse", || false)?;
        }
        self.hands.lock().mouse = Some(input::cursor());
        act.while_paused();
        if act.stopped() { Err(ActError::new("stopped")) } else { Ok(()) }
    }

    fn let_go(&self, run: &str, step: &str) {
        let mut h = self.hands.lock();
        if h.of.as_ref().is_some_and(|o| o.0 == run && o.1 == step) {
            *h = Hands::default();
            self.free.notify_all();
        }
    }

    // ---- The Safe

    fn may_read(&self, act: &Act, entry: &str) -> Result<(), ActError> {
        if entry.trim().is_empty() || !act.meta().may("safe", entry) {
            return Err(ActError::not_allowed(&format!("safe:{entry}")));
        }
        act.secret();
        Ok(())
    }

    fn copy_from_safe(&self, act: &Act, entry: &str, field: &str) -> Result<(), ActError> {
        self.may_read(act, entry)?;
        self.take(act)?;
        let uia = Uia::new()?;
        let number = safe::copy(&uia, entry, field, |ready| act.hold("safe", ready), &|| act.stopped())?;
        *self.secret.lock() = Some(Secret { run: act.run_id(), number });
        // The Safe may have needed the mouse of the user.
        self.hands.lock().mouse = Some(input::cursor());
        Ok(())
    }

    fn holds_secret(&self) -> bool {
        self.secret.lock().as_ref().is_some_and(|s| s.number == clip::number())
    }

    /// Empties the clipboard if what we have copied from the Safe is still on it. `run`: only if it was that one.
    fn forget(&self, run: Option<&str>) {
        let s = self.secret.lock().take_if(|s| run.is_none_or(|r| s.run == r));
        if s.is_some_and(|s| s.number == clip::number()) {
            let _ = clip::clear();
        }
    }

    pub fn step_over(&self, run: &str, step: &str, failed: bool) {
        if failed {
            self.forget(Some(run));
        }
        self.let_go(run, step);
    }

    pub fn run_begins(&self, run: &str, who: Option<&Identity>, source: &str, entries: Vec<String>) {
        self.reader.run_begins(run, who, source, entries);
    }

    pub fn run_over(&self, run: &str) {
        self.reader.run_over(run);
        self.forget(Some(run));
        self.windows.lock().retain(|_, w| w.0 != run);
        let mut h = self.hands.lock();
        if h.of.as_ref().is_some_and(|o| o.0 == run) {
            *h = Hands::default();
            self.free.notify_all();
        }
    }
}
