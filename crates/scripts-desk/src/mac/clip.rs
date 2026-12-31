//! The clipboard, and whether there is a password on it.

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSPasteboard;
use objc2_foundation::NSString;
use scripts_core::engine::ActError;

const TEXT: &str = "public.utf8-plain-text";
/// Password managers mark what they copy (nspasteboard.org).
const SECRET: &str = "org.nspasteboard.ConcealedType";

fn with<T>(f: impl FnOnce(&NSPasteboard) -> T) -> T {
    autoreleasepool(|_| f(&NSPasteboard::generalPasteboard()))
}

/// Changes with everything that is put on it.
pub fn number() -> u32 {
    with(|p| p.changeCount() as u32)
}

pub fn marked_secret() -> bool {
    with(|p| p.types().is_some_and(|all| all.containsObject(&NSString::from_str(SECRET))))
}

pub fn clear() -> Result<(), ActError> {
    with(|p| p.clearContents());
    Ok(())
}

pub fn text() -> Result<String, ActError> {
    Ok(with(|p| p.stringForType(&NSString::from_str(TEXT)).map(|s| s.to_string()).unwrap_or_default()))
}

pub fn set(text: &str) -> Result<(), ActError> {
    let done = with(|p| {
        p.clearContents();
        p.setString_forType(&NSString::from_str(text), &NSString::from_str(TEXT))
    });
    if done { Ok(()) } else { Err(ActError::new("the clipboard could not be used")) }
}
