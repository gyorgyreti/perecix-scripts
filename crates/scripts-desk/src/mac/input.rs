//! The mouse and the keyboard, as if a hand did it.

use std::time::Duration;

use objc2_core_foundation::{CFRetained, CGPoint};
use objc2_core_graphics::{CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGEventType, CGMouseButton};
use scripts_core::engine::ActError;

const COMMAND: u16 = 55;
const SHIFT: u16 = 56;
const OPTION: u16 = 58;
const CONTROL: u16 = 59;
const DELETE: u16 = 117;
pub const ENTER: u16 = 36;
pub const TAB: u16 = 48;

const HELD: [(u16, CGEventFlags); 4] = [(COMMAND, CGEventFlags::MaskCommand), (SHIFT, CGEventFlags::MaskShift), (OPTION, CGEventFlags::MaskAlternate), (CONTROL, CGEventFlags::MaskControl)];

fn failed() -> ActError {
    ActError::new("the Mac did not take the key or the click")
}
fn send(e: &CGEvent) {
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(e));
}
fn key(code: u16, down: bool) -> Result<CFRetained<CGEvent>, ActError> {
    CGEvent::new_keyboard_event(None, code, down).ok_or_else(failed)
}

pub fn cursor() -> (i32, i32) {
    let p = CGEvent::location(CGEvent::new(None).as_deref());
    (p.x.round() as i32, p.y.round() as i32)
}

pub fn click(x: i32, y: i32, times: u32) -> Result<(), ActError> {
    let at = CGPoint { x: x.into(), y: y.into() };
    let mouse = |kind, n: u32| -> Result<(), ActError> {
        let e = CGEvent::new_mouse_event(None, kind, at, CGMouseButton::Left).ok_or_else(failed)?;
        CGEvent::set_flags(Some(&e), CGEventFlags(0));
        // Which click it is of a double one.
        CGEvent::set_integer_value_field(Some(&e), CGEventField::MouseEventClickState, n.into());
        send(&e);
        std::thread::sleep(Duration::from_millis(if n == 0 { 40 } else { 20 }));
        Ok(())
    };
    mouse(CGEventType::MouseMoved, 0)?;
    for n in 1..=times {
        mouse(CGEventType::LeftMouseDown, n)?;
        mouse(CGEventType::LeftMouseUp, n)?;
    }
    Ok(())
}

/// The user may still hold the keys that started the script: with them, a letter would be a command.
pub fn wait_for_hands() {
    let held = HELD.iter().fold(0, |a, h| a | h.1.0);
    for _ in 0..100 {
        if CGEventSource::flags_state(CGEventSourceStateID::HIDSystemState).0 & held == 0 {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The key that writes this letter on the keyboard now set, and whether Shift is needed for it. The system does not tell what
/// the other keys write with Shift, only the letters are sure. (It tells nothing until it was first asked on the main thread:
/// `prepare`.)
pub fn key_of(c: char) -> Option<(u16, bool)> {
    let small = c.to_lowercase().next().filter(|_| c.to_lowercase().count() == 1)?;
    let writes = |code: u16| {
        let e = CGEvent::new_keyboard_event(None, code, true)?;
        let (mut b, mut n) = ([0u16; 4], 0);
        unsafe { CGEvent::keyboard_get_unicode_string(Some(&e), 4, &mut n, b.as_mut_ptr()) };
        let mut u = [0u16; 2];
        (b[..(n as usize).min(4)] == *small.encode_utf16(&mut u)).then_some((code, small != c))
    };
    // The keys with a letter, a number or a mark; the rest of the codes are Enter, the arrows and the like.
    (0..=50u16).filter(|k| ![ENTER, TAB].contains(k)).find_map(writes)
}

/// The codes of `Cmd+Shift+S`, the held ones first.
pub fn parse(keys: &str) -> Result<Vec<u16>, ActError> {
    let unknown = |k: &str| ActError::new(format!("unknown key: {k}"));
    let mut parts: Vec<&str> = keys.split('+').map(str::trim).collect();
    if keys.trim() == "+" || keys.trim().ends_with("++") {
        // Cmd++
        parts.truncate(parts.len().saturating_sub(2));
        parts.push("+");
    }
    let mut out = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        let code = match p.to_lowercase().as_str() {
            "cmd" | "command" | "win" | "windows" => COMMAND,
            "ctrl" | "control" => CONTROL,
            "alt" | "option" => OPTION,
            "shift" => SHIFT,
            "enter" | "return" => ENTER,
            "tab" => TAB,
            "esc" | "escape" => 53,
            "space" => 49,
            "backspace" => 51,
            "delete" | "del" => DELETE,
            "home" => 115,
            "end" => 119,
            "pageup" => 116,
            "pagedown" => 121,
            "left" => 123,
            "right" => 124,
            "down" => 125,
            "up" => 126,
            f if f.len() > 1 && f.starts_with('f') => {
                const F: [u16; 20] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90];
                *f[1..].parse::<usize>().ok().and_then(|n| F.get(n.checked_sub(1)?)).ok_or_else(|| unknown(p))?
            }
            c if c.chars().count() == 1 => {
                // `c` is small already: `Cmd+S` is not with Shift.
                key_of(c.chars().next().unwrap_or(' ')).ok_or_else(|| ActError::new(format!("no key writes this without Shift: {p}")))?.0
            }
            _ => return Err(unknown(p)),
        };
        if i + 1 < parts.len() && !HELD.iter().any(|h| h.0 == code) {
            return Err(ActError::new(format!("{p} can't be held")));
        }
        out.push(code);
    }
    Ok(out)
}

pub fn press(keys: &[u16]) -> Result<(), ActError> {
    let mut held = CGEventFlags(0);
    let mut one = |code: u16, down: bool| -> Result<(), ActError> {
        let e = key(code, down)?;
        match HELD.iter().find(|h| h.0 == code) {
            Some((_, f)) => held = CGEventFlags(if down { held.0 | f.0 } else { held.0 & !f.0 }),
            // The arrows and the F keys have marks of their own, which are in the event already.
            None => {}
        }
        let own = CGEvent::flags(Some(&e)).0 & (CGEventFlags::MaskNumericPad.0 | CGEventFlags::MaskSecondaryFn.0);
        CGEvent::set_flags(Some(&e), CGEventFlags(held.0 | own));
        send(&e);
        std::thread::sleep(Duration::from_millis(15));
        Ok(())
    };
    let mut result = Ok(());
    for (code, down) in keys.iter().map(|k| (*k, true)).chain(keys.iter().rev().map(|k| (*k, false))) {
        // What is down has to come up, even if there was an error.
        result = one(code, down).and(result);
    }
    std::thread::sleep(Duration::from_millis(30));
    result
}

pub fn select_all() -> Result<(), ActError> {
    press(&parse("Cmd+A")?)
}
pub fn delete() -> Result<(), ActError> {
    press(&[DELETE])
}
pub fn paste() -> Result<(), ActError> {
    press(&parse("Cmd+V")?)
}

/// One letter, whatever keyboard is set. With its own key if it has one: some programs look at that.
pub fn letter(c: char, key_of: Option<(u16, bool)>) -> Result<(), ActError> {
    let mut u = [0u16; 2];
    let u = c.encode_utf16(&mut u);
    let (code, shift) = key_of.unwrap_or((0, false));
    for down in [true, false] {
        let e = key(code, down)?;
        CGEvent::set_flags(Some(&e), if shift { CGEventFlags::MaskShift } else { CGEventFlags(0) });
        unsafe { CGEvent::keyboard_set_unicode_string(Some(&e), u.len() as _, u.as_ptr()) };
        send(&e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert_eq!(parse("Cmd+Shift+Enter").unwrap(), [COMMAND, SHIFT, ENTER]);
        assert_eq!((parse("F5").unwrap(), parse("Option+Up").unwrap()), (vec![96], vec![OPTION, 126]));
        for bad in ["", "Enter+S", "F99", "F0", "Nothing", "Cmd+"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
