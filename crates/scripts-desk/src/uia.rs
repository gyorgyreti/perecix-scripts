//! What is in a window: its buttons and fields, by the names that screen readers read too.

use scripts_core::engine::ActError;
use windows::core::Interface;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Accessibility::*;

use crate::win::{self, Win};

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

/// Names as people see them: `&Save:` is `save`.
fn plain(s: &str) -> String {
    s.replace('&', "").trim().trim_end_matches([':', '…', '.']).split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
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
    /// Presses it without the mouse, if it can be.
    pub fn invoke(&self) -> bool {
        if let Some(p) = self.pattern::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
            return unsafe { p.Invoke() }.is_ok();
        }
        false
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
        let read = |s: windows::core::Result<windows::core::BSTR>| s.map(|s| s.to_string()).ok();
        if let Some(v) = self.pattern::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|p| read(unsafe { p.CurrentValue() })) {
            return Ok(v);
        }
        if let Some(v) = self.pattern::<IUIAutomationTextPattern>(UIA_TextPatternId).and_then(|p| read(unsafe { p.DocumentRange().and_then(|r| r.GetText(200_000)) })) {
            return Ok(v);
        }
        Ok(self.name.clone())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        assert_eq!(super::plain(" &Save  as… "), "save as");
        assert_eq!(super::plain("Jelszó:"), "jelszó");
    }
}
