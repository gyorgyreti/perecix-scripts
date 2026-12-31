//! The mouse and the keyboard, as if a hand did it.

use std::time::Duration;

use scripts_core::engine::ActError;
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetCursorPos};

fn send(all: &[INPUT]) -> Result<(), ActError> {
    let n = unsafe { SendInput(all, std::mem::size_of::<INPUT>() as i32) };
    if n as usize == all.len() { Ok(()) } else { Err(ActError::new("Windows did not take the key or the click")) }
}

fn key(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}
fn mouse(flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

pub fn click(x: i32, y: i32, times: u32) -> Result<(), ActError> {
    unsafe { SetCursorPos(x, y) }.map_err(|e| ActError::new(e.message()))?;
    std::thread::sleep(Duration::from_millis(40));
    for _ in 0..times {
        send(&[mouse(MOUSEEVENTF_LEFTDOWN), mouse(MOUSEEVENTF_LEFTUP)])?;
        std::thread::sleep(Duration::from_millis(40));
    }
    Ok(())
}

/// A key that means nothing: Windows lets a program bring a window forward only if the last key was its own.
pub fn nudge() {
    let _ = send(&[key(0xE8, 0, KEYBD_EVENT_FLAGS(0)), key(0xE8, 0, KEYEVENTF_KEYUP)]);
}

const HELD: [u16; 8] = [0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0x5B, 0x5C];

/// The user may still hold the keys that started the script: with them, a letter would be a command.
pub fn wait_for_hands() {
    for _ in 0..100 {
        if !HELD.iter().any(|k| unsafe { GetAsyncKeyState(*k as i32) } < 0) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let up: Vec<INPUT> = HELD.iter().filter(|k| unsafe { GetAsyncKeyState(**k as i32) } < 0).map(|k| key(*k, 0, KEYEVENTF_KEYUP)).collect();
    let _ = send(&up);
}

/// The virtual keys of `Ctrl+Shift+S`, the held ones first.
pub fn parse(keys: &str) -> Result<Vec<u16>, ActError> {
    let unknown = |k: &str| ActError::new(format!("unknown key: {k}"));
    let mut parts: Vec<&str> = keys.split('+').map(str::trim).collect();
    if keys.trim() == "+" || keys.trim().ends_with("++") {
        // Ctrl++
        parts.truncate(parts.len().saturating_sub(2));
        parts.push("+");
    }
    let mut out = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        let vk = match p.to_lowercase().as_str() {
            "ctrl" | "control" => 0x11,
            "shift" => 0x10,
            "alt" => 0x12,
            "win" | "windows" => 0x5B,
            "enter" | "return" => 0x0D,
            "tab" => 0x09,
            "esc" | "escape" => 0x1B,
            "space" => 0x20,
            "backspace" => 0x08,
            "delete" | "del" => 0x2E,
            "insert" => 0x2D,
            "home" => 0x24,
            "end" => 0x23,
            "pageup" => 0x21,
            "pagedown" => 0x22,
            "left" => 0x25,
            "up" => 0x26,
            "right" => 0x27,
            "down" => 0x28,
            f if f.len() > 1 && f.starts_with('f') => match f[1..].parse::<u16>() {
                Ok(n @ 1..=24) => 0x6F + n,
                _ => return Err(unknown(p)),
            },
            c if c.chars().count() == 1 => {
                let mut u = [0u16; 2];
                let c = c.chars().next().unwrap_or(' ').encode_utf16(&mut u)[0];
                let k = unsafe { VkKeyScanW(c) };
                if k == -1 {
                    return Err(unknown(p));
                }
                if k & 0x100 != 0 && !out.contains(&0x10) {
                    out.push(0x10);
                }
                (k & 0xFF) as u16
            }
            _ => return Err(unknown(p)),
        };
        if i + 1 < parts.len() && ![0x10, 0x11, 0x12, 0x5B].contains(&vk) {
            return Err(ActError::new(format!("{p} can't be held")));
        }
        out.push(vk);
    }
    Ok(out)
}

pub fn press(keys: &[u16]) -> Result<(), ActError> {
    let far = |k: u16| if [0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x2D, 0x2E, 0x5B].contains(&k) { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
    let scan = |k: u16| unsafe { MapVirtualKeyW(k as u32, MAPVK_VK_TO_VSC) } as u16;
    // Some programs look at what is held only when they get to the key, so there is a little time between them.
    let down = keys.iter().map(|k| key(*k, scan(*k), far(*k)));
    let up = keys.iter().rev().map(|k| key(*k, scan(*k), far(*k) | KEYEVENTF_KEYUP));
    let mut result = Ok(());
    for k in down.chain(up) {
        // What is down has to come up, even if there was an error.
        result = send(&[k]).and(result);
        std::thread::sleep(Duration::from_millis(15));
    }
    std::thread::sleep(Duration::from_millis(30));
    result
}

pub fn select_all() -> Result<(), ActError> {
    press(&[0x11, 0x41])
}
pub fn delete() -> Result<(), ActError> {
    press(&[0x2E])
}
pub fn paste() -> Result<(), ActError> {
    press(&[0x11, 0x56])
}

/// One letter, whatever keyboard is set.
pub fn letter(units: &[u16]) -> Result<(), ActError> {
    let mut all: Vec<INPUT> = units.iter().map(|u| key(0, *u, KEYEVENTF_UNICODE)).collect();
    all.extend(units.iter().map(|u| key(0, *u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)));
    send(&all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert_eq!(parse("Ctrl+Shift+Enter").unwrap(), [0x11, 0x10, 0x0D]);
        assert_eq!((parse("F5").unwrap(), parse("ctrl+s").unwrap()), (vec![0x74], vec![0x11, 0x53]));
        assert_eq!(parse("Win+Up").unwrap(), [0x5B, 0x26]);
        assert!(parse("Ctrl++").unwrap().len() >= 2);
        for bad in ["", "Enter+S", "F99", "Nothing", "Ctrl+"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
