//! What is in a window: its buttons and fields, by the names that screen readers read too.

use scripts_core::engine::ActError;
use windows::core::Interface;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, BM_CLICK};

use crate::text::plain;
use crate::win::{self, Win};

pub const BUTTON: UIA_CONTROLTYPE_ID = UIA_ButtonControlTypeId;
pub const ROW: UIA_CONTROLTYPE_ID = UIA_ListItemControlTypeId;
pub const TEXT: UIA_CONTROLTYPE_ID = UIA_TextControlTypeId;

pub struct Uia {
    a: IUIAutomation,
    cache: IUIAutomationCacheRequest,
}

#[derive(Clone)]
pub struct Thing {
    pub e: IUIAutomationElement,
    pub name: String,
    pub kind: UIA_CONTROLTYPE_ID,
    pub password: bool,
    pub enabled: bool,
    pub offscreen: bool,
}

fn failed(e: windows::core::Error) -> ActError {
    ActError::new(format!("the window could not be read: {}", e.message()))
}

fn is_kind(kind: &str, t: &Thing) -> bool {
    let k = t.kind;
    match kind {
        "password" => t.password,
        "field" => [UIA_EditControlTypeId, UIA_ComboBoxControlTypeId, UIA_DocumentControlTypeId, UIA_SpinnerControlTypeId].contains(&k),
        "button" => [UIA_ButtonControlTypeId, UIA_SplitButtonControlTypeId, UIA_HyperlinkControlTypeId, UIA_MenuItemControlTypeId, UIA_TabItemControlTypeId, UIA_CheckBoxControlTypeId, UIA_RadioButtonControlTypeId].contains(&k),
        _ => k != UIA_WindowControlTypeId && k != UIA_PaneControlTypeId,
    }
}

impl Uia {
    pub fn new() -> Result<Self, ActError> {
        win::com();
        unsafe {
            let a: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).map_err(failed)?;
            let cache = a.CreateCacheRequest().map_err(failed)?;
            for p in [UIA_NamePropertyId, UIA_ControlTypePropertyId, UIA_IsPasswordPropertyId, UIA_IsEnabledPropertyId, UIA_IsOffscreenPropertyId] {
                cache.AddProperty(p).map_err(failed)?;
            }
            Ok(Self { a, cache })
        }
    }

    /// What draws the field that has the keyboard, such as `XAML` or `Chrome`.
    pub fn framework_in_use(&self) -> Option<String> {
        unsafe { self.a.GetFocusedElement().and_then(|e| e.CurrentFrameworkId()) }.ok().map(|f| f.to_string())
    }

    /// Everything in the window, in the order it is read.
    pub fn things(&self, w: Win) -> Result<Vec<Thing>, ActError> {
        unsafe {
            let root = self.a.ElementFromHandle(w.h()).map_err(failed)?;
            let every = self.a.CreateTrueCondition().map_err(failed)?;
            let found = root.FindAllBuildCache(TreeScope_Descendants, &every, &self.cache).map_err(failed)?;
            let mut out = Vec::new();
            for i in 0..found.Length().unwrap_or(0) {
                let Ok(e) = found.GetElement(i) else { continue };
                out.push(Thing {
                    name: e.CachedName().map(|n| n.to_string()).unwrap_or_default(),
                    kind: e.CachedControlType().unwrap_or_default(),
                    password: e.CachedIsPassword().is_ok_and(|b| b.as_bool()),
                    enabled: e.CachedIsEnabled().is_ok_and(|b| b.as_bool()),
                    offscreen: e.CachedIsOffscreen().is_ok_and(|b| b.as_bool()),
                    e,
                });
            }
            Ok(out)
        }
    }

    /// The best match in the window and in the menus it has opened.
    pub fn find(&self, w: Win, kind: &str, name: Option<&str>) -> Result<Option<Thing>, ActError> {
        let wanted = name.map(plain);
        let mut best: Option<(u8, Thing)> = None;
        let popups: Vec<Win> = win::all().into_iter().filter(|p| p.owned_by(w)).collect();
        for w in std::iter::once(w).chain(popups) {
            let things = match self.things(w) {
                Ok(t) => t,
                // A menu may be gone by now.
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
                // The row rather than the text in it.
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
    fn pattern<T: Interface>(&self, id: UIA_PATTERN_ID) -> Option<T> {
        unsafe { self.e.GetCurrentPatternAs::<T>(id) }.ok()
    }
    /// Presses a classic button without the mouse, and without waiting for what it does. While an `invoke` waits, nothing can
    /// be read in that program: neither the question the button has opened, nor its window for a password.
    pub fn press(&self) -> bool {
        let Ok(h) = (unsafe { self.e.CurrentNativeWindowHandle() }) else { return false };
        if h.is_invalid() || !Win(h.0 as isize).class().to_lowercase().contains("button") {
            return false;
        }
        unsafe { PostMessageW(Some(h), BM_CLICK, WPARAM(0), LPARAM(0)) }.is_ok()
    }
    /// The programs whose `invoke` is known to wait.
    pub fn waits(&self) -> bool {
        unsafe { self.e.CurrentFrameworkId() }.is_ok_and(|f| ["WinForm", "Win32"].contains(&f.to_string().as_str()))
    }
    /// Presses it without the mouse, if it can be.
    pub fn invoke(&self) -> bool {
        // Of the multithreaded apartment (`win::com`), so it can be called from any of its threads.
        struct Pattern(IUIAutomationInvokePattern);
        unsafe impl Send for Pattern {}
        let Some(p) = self.pattern(UIA_InvokePatternId).map(Pattern) else { return false };
        let (done, end) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let p = p;
            win::com();
            let _ = done.send(unsafe { p.0.Invoke() }.is_ok());
        });
        // Many programs answer only when what the button has opened, such as a question, is closed again. So no answer
        // means that it has been pressed.
        end.recv_timeout(std::time::Duration::from_secs(1)).unwrap_or(true)
    }
    pub fn default_action(&self) -> bool {
        self.invoke() || self.pattern::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId).is_some_and(|p| unsafe { p.DoDefaultAction() }.is_ok())
    }
    pub fn show(&self) {
        if let Some(p) = self.pattern::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId) {
            let _ = unsafe { p.ScrollIntoView() };
        }
    }
    pub fn focus(&self) -> Result<(), ActError> {
        unsafe { self.e.SetFocus() }.map_err(|e| ActError::new(format!("the field could not be chosen: {}", e.message())))
    }
    pub fn has_focus(&self) -> bool {
        unsafe { self.e.CurrentHasKeyboardFocus() }.is_ok_and(|b| b.as_bool())
    }
    pub fn middle(&self) -> Option<(i32, i32)> {
        let r = unsafe { self.e.CurrentBoundingRectangle() }.ok()?;
        (r.right > r.left && r.bottom > r.top).then_some(((r.left + r.right) / 2, (r.top + r.bottom) / 2))
    }
    pub fn text(&self) -> Result<String, ActError> {
        if self.password {
            return Err(ActError::new("a password can't be read"));
        }
        Ok(self.written().unwrap_or_else(|| self.name.clone()))
    }
    /// What is written into the field, if it tells.
    pub fn written(&self) -> Option<String> {
        if self.password {
            return None;
        }
        let read = |s: windows::core::Result<windows::core::BSTR>| s.map(|s| s.to_string()).ok();
        if let Some(v) = self.pattern::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|p| read(unsafe { p.CurrentValue() })) {
            return Some(v);
        }
        self.pattern::<IUIAutomationTextPattern>(UIA_TextPatternId).and_then(|p| read(unsafe { p.DocumentRange().and_then(|r| r.GetText(200_000)) }))
    }
    /// Whether there is anything in a field for a password. Windows does not tell it in a way that can be relied on.
    pub fn filled(&self) -> Option<bool> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[track_caller]
    fn until<T>(f: impl Fn() -> Option<T>) -> T {
        let start = Instant::now();
        loop {
            if let Some(t) = f() {
                return t;
            }
            assert!(start.elapsed() < Duration::from_secs(30), "it has not happened");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// It opens a window, so it is run on a desktop that is not shown: .github/scripts/tests-windows.sh
    #[test]
    #[ignore]
    fn a_button_that_asks_something_is_pressed_too() {
        let form = "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form -Property @{Text='Perecix button test'}; \
            $b = New-Object Windows.Forms.Button -Property @{Text='Ask'}; $f.Controls.Add($b); \
            $b.Add_Click({ [void][Windows.Forms.MessageBox]::Show($f, 'Sure?', 'Question', 'OKCancel'); $f.Text = 'Perecix button test: answered' }); [void]$f.ShowDialog()";
        let mut p = std::process::Command::new("powershell").args(["-NoProfile", "-Command", form]).spawn().unwrap();
        let r = std::panic::catch_unwind(|| {
            let uia = Uia::new().unwrap();
            let w = until(|| win::find("Perecix button test"));
            let ask = until(|| uia.find(w, "button", Some("Ask")).ok()?);
            let start = Instant::now();
            assert!(ask.waits() && ask.press());
            assert!(start.elapsed() < Duration::from_secs(3), "it waited for the answer");
            // What it has opened can be used at once.
            let ok = until(|| uia.find(w, "button", Some("OK")).ok()?);
            assert!(ok.press());
            assert!(start.elapsed() < Duration::from_secs(10), "the question could be answered only after {:?}", start.elapsed());
            until(|| w.title().contains("answered").then_some(()));
        });
        let _ = p.kill();
        let _ = p.wait();
        r.unwrap();
    }
}
