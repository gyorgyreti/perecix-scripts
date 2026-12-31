//! What is in a window: its buttons and fields, by the names that screen readers read too.

use std::time::{Duration, Instant};

use parking_lot::Mutex;
use scripts_core::engine::ActError;

use super::ax::{El, Names, Values};
use super::win::{self, Win};
use crate::text::plain;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Button,
    Field,
    /// A list to choose from: it can be pressed, and it has a value.
    Choice,
    Row,
    Text,
    /// Only holds the others.
    Frame,
    Other,
}
pub const BUTTON: Kind = Kind::Button;
pub const ROW: Kind = Kind::Row;
pub const TEXT: Kind = Kind::Text;

#[derive(Clone)]
pub struct Thing {
    pub e: El,
    pub name: String,
    pub kind: Kind,
    pub password: bool,
    pub enabled: bool,
    pub offscreen: bool,
}

/// More than this is not read out of one window.
const MOST: usize = 20_000;
const LONGEST: Duration = Duration::from_secs(15);

const ASKED: [&str; 11] = ["AXRole", "AXSubrole", "AXTitle", "AXDescription", "AXValue", "AXPlaceholderValue", "AXTitleUIElement", "AXEnabled", "AXPosition", "AXSize", "AXChildren"];

fn kind_of(role: &str, inside: &str) -> Kind {
    match role {
        "AXButton" | "AXLink" | "AXMenuItem" | "AXMenuBarItem" | "AXMenuButton" | "AXCheckBox" | "AXRadioButton" | "AXDisclosureTriangle" => Kind::Button,
        "AXPopUpButton" => Kind::Choice,
        "AXTextField" | "AXTextArea" | "AXComboBox" | "AXIncrementor" | "AXDateField" | "AXTimeField" => Kind::Field,
        "AXRow" | "AXCell" => Kind::Row,
        // A choice of a list on a web page is told as a text.
        "AXStaticText" | "AXGroup" if inside == "AXList" => Kind::Row,
        "AXStaticText" => Kind::Text,
        "AXWindow" | "AXSheet" | "AXDrawer" | "AXGroup" | "AXScrollArea" | "AXSplitGroup" | "AXSplitter" | "AXLayoutArea" | "AXLayoutItem" | "AXToolbar" | "AXTabGroup" | "AXList" | "AXTable" | "AXOutline" | "AXColumn" | "AXBrowser"
        | "AXWebArea" | "AXHeading" | "AXScrollBar" | "AXUnknown" => Kind::Frame,
        _ => Kind::Other,
    }
}

fn is_kind(kind: &str, t: &Thing) -> bool {
    match kind {
        "password" => t.password,
        "field" => matches!(t.kind, Kind::Field | Kind::Choice),
        "button" => matches!(t.kind, Kind::Button | Kind::Choice),
        _ => t.kind != Kind::Frame,
    }
}

/// Programs made with web pages tell what is in them only when they are asked to.
fn wake(pid: u32) {
    static DONE: Mutex<Vec<u32>> = Mutex::new(Vec::new());
    let mut done = DONE.lock();
    if done.contains(&pid) {
        return;
    }
    done.push(pid);
    if let Some(a) = El::app(pid) {
        // The first is for those made with Electron, the second for browsers.
        if !a.set("AXManualAccessibility", true) && ["com.google.Chrome", "com.microsoft.edgemac", "com.brave.Browser", "org.chromium.Chromium"].contains(&Win::of(a.clone()).bundle().as_str()) {
            a.set("AXEnhancedUserInterface", true);
        }
    }
}

struct Reader {
    names: Names,
    end: Instant,
    /// Of the window.
    frame: Option<[f64; 4]>,
    out: Vec<Thing>,
}

impl Reader {
    fn read(&mut self, e: El, inside: &str, depth: usize) {
        if self.out.len() >= MOST || depth > 100 || Instant::now() > self.end {
            return;
        }
        let v: Values = e.all(&self.names);
        let role = v.text(0);
        if role.is_empty() {
            return;
        }
        let (kind, password) = (kind_of(&role, inside), v.text(1) == "AXSecureTextField");
        let mut name = if kind == Kind::Text { v.text(4) } else { String::new() };
        for i in [2, 3] {
            if name.trim().is_empty() {
                name = v.text(i);
            }
        }
        if name.trim().is_empty() && !matches!(kind, Kind::Frame | Kind::Text) {
            name = match v.one(6) {
                Some(l) => l.text("AXValue").filter(|t| !t.is_empty()).or_else(|| l.text("AXTitle")).unwrap_or_default(),
                None => String::new(),
            };
        }
        if kind == Kind::Field && name.trim().is_empty() {
            name = v.text(5);
            if name.trim().is_empty() {
                // What is written before it, as people read it: `Name: [    ]`.
                name = self.out.last().filter(|t| t.kind == Kind::Text && t.name.trim_end().ends_with(':')).map(|t| t.name.clone()).unwrap_or_default();
            }
        }
        if kind == Kind::Choice && name.trim().is_empty() {
            name = v.text(4);
        }
        let frame = v.frame(8);
        let offscreen = match (frame, self.frame) {
            (Some([x, y, w, h]), Some([wx, wy, ww, wh])) => w < 1.0 || h < 1.0 || x >= wx + ww || y >= wy + wh || x + w <= wx || y + h <= wy,
            _ => false,
        };
        let (children, at) = (v.many(10), self.out.len());
        // A frame without a name tells nothing.
        let told = kind != Kind::Frame || !name.trim().is_empty();
        if told {
            self.out.push(Thing { e, name, kind, password, enabled: v.yes(7) != Some(false), offscreen });
        }
        for c in children {
            self.read(c, &role, depth + 1);
        }
        if told && kind == Kind::Row && self.out[at].name.trim().is_empty() {
            // It is read as what is in it.
            self.out[at].name = self.out[at + 1..].iter().map(|t| t.name.trim()).filter(|n| !n.is_empty()).collect::<Vec<_>>().join(" ");
        }
    }
}

pub struct Uia;

impl Uia {
    pub fn new() -> Result<Self, ActError> {
        Ok(Self)
    }

    /// Everything in the window, in the order it is read.
    pub fn things(&self, w: Win) -> Result<Vec<Thing>, ActError> {
        let e = w.el().filter(|_| w.exists()).ok_or_else(|| ActError::new("the window could not be read"))?;
        wake(w.pid());
        let mut r = Reader { names: Names::new(&ASKED), end: Instant::now() + LONGEST, frame: e.frame(), out: Vec::new() };
        for c in e.many("AXChildren") {
            r.read(c, "AXWindow", 0);
        }
        Ok(r.out)
    }

    /// The best match in the window and in the questions it has opened.
    pub fn find(&self, w: Win, kind: &str, name: Option<&str>) -> Result<Option<Thing>, ActError> {
        let wanted = name.map(plain);
        let mut best: Option<(u8, Thing)> = None;
        let popups: Vec<Win> = win::of_program(w.pid()).into_iter().filter(|p| p.owned_by(w)).collect();
        for w in std::iter::once(w).chain(popups) {
            let things = match self.things(w) {
                Ok(t) => t,
                // It may be gone by now.
                Err(_) if best.is_some() => continue,
                Err(e) => return Err(e),
            };
            for t in things.into_iter().filter(|t| is_kind(kind, t)) {
                let n = plain(&t.name);
                let mut rank = match &wanted {
                    None => 0,
                    Some(x) if n == *x => 0,
                    Some(x) if n.starts_with(x.as_str()) => 1,
                    Some(x) if n.contains(x.as_str()) => 2,
                    _ => continue,
                } * 4;
                rank += u8::from(!t.enabled) * 2 + u8::from(t.offscreen);
                if best.as_ref().is_none_or(|b| rank < b.0) {
                    best = Some((rank, t));
                }
            }
        }
        Ok(best.map(|b| b.1))
    }
}

impl Thing {
    /// Presses it without the mouse, if it can be.
    pub fn press(&self) -> bool {
        self.e.act("AXPress")
    }
    /// `press` was the same.
    pub fn waits(&self) -> bool {
        true
    }
    pub fn invoke(&self) -> bool {
        self.press()
    }
    pub fn default_action(&self) -> bool {
        self.press() || self.e.act("AXOpen") || self.e.set("AXSelected", true)
    }
    pub fn show(&self) {
        if self.offscreen {
            self.e.act("AXScrollToVisible");
        }
    }
    pub fn focus(&self) -> Result<(), ActError> {
        if self.e.set("AXFocused", true) { Ok(()) } else { Err(ActError::new(format!("the field could not be chosen: {}", self.name))) }
    }
    pub fn has_focus(&self) -> bool {
        self.e.yes("AXFocused") == Some(true) || El::app(self.e.pid()).and_then(|a| a.one("AXFocusedUIElement")).is_some_and(|f| f == self.e || f.one("AXParent").is_some_and(|p| p == self.e))
    }
    pub fn middle(&self) -> Option<(i32, i32)> {
        let [x, y, w, h] = self.e.frame()?;
        (w >= 1.0 && h >= 1.0).then_some(((x + w / 2.0) as i32, (y + h / 2.0) as i32))
    }
    pub fn text(&self) -> Result<String, ActError> {
        if self.password {
            return Err(ActError::new("a password can't be read"));
        }
        Ok(self.written().unwrap_or_else(|| self.name.clone()))
    }
    /// What is written into the field, if it tells.
    pub fn written(&self) -> Option<String> {
        if self.password || !matches!(self.kind, Kind::Field | Kind::Choice | Kind::Text) {
            return None;
        }
        self.e.text("AXValue")
    }
    /// Whether there is anything in a field for a password, if it tells. What it gives is only as many dots, and even their number
    /// goes no further.
    pub fn filled(&self) -> Option<bool> {
        if self.password { self.e.text("AXValue").map(|v| !v.is_empty()) } else { None }
    }
}
