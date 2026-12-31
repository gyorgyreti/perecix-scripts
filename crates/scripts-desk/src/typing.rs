//! Writes a text into the field that has the keyboard, and finds out whether it has arrived.

use std::time::Duration;

use scripts_core::engine::ActError;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::{EM_REPLACESEL, EM_SETSEL};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::input;
use crate::uia::Uia;
use crate::win::Win;

const ENTER: u16 = 0x0D;
const TAB: u16 = 0x09;

/// How the field takes the letters.
enum Way {
    /// Windows' own kind of field, also in Notepad: it gets every letter as a message, and answers when it is there.
    /// Letters from the keyboard are read late by the new Notepad: if they come fast, the last one is written for all.
    Letters { h: HWND, lines: bool },
    Keys { pause: Duration },
}

fn way(w: Win) -> Way {
    let mut i = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let thread = unsafe { GetWindowThreadProcessId(w.h(), None) };
    if unsafe { GetGUIThreadInfo(thread, &mut i) }.is_ok() && !i.hwndFocus.is_invalid() && Win(i.hwndFocus.0 as isize).class().to_lowercase().contains("edit") {
        let style = unsafe { GetWindowLongW(i.hwndFocus, GWL_STYLE) };
        return Way::Letters { h: i.hwndFocus, lines: style & ES_MULTILINE != 0 };
    }
    // The fields of the newer Windows windows, such as the one for a password, read the keyboard late too.
    let late = Uia::new().ok().and_then(|u| u.framework_in_use()).is_none_or(|f| f == "XAML");
    Way::Keys { pause: Duration::from_millis(if late { 40 } else { 1 }) }
}

fn tell(h: HWND, message: u32, w: usize, l: isize) -> Result<(), ActError> {
    let r = unsafe { SendMessageTimeoutW(h, message, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, 10_000, None) };
    if r.0 == 0 { Err(ActError::new("the window does not answer while typing")) } else { Ok(()) }
}

fn letter(h: HWND, unit: u16) -> Result<(), ActError> {
    tell(h, WM_CHAR, unit as usize, 1)
}

fn new_line(h: HWND) -> Result<(), ActError> {
    let line: Vec<u16> = "\r\n\0".encode_utf16().collect();
    tell(h, EM_REPLACESEL, 1, line.as_ptr() as isize)
}

/// Empties the field that has the keyboard. `false`: it is not of the kind that can be told to, so it needs the keys.
pub fn clear(w: Win) -> Result<bool, ActError> {
    let Way::Letters { h, .. } = way(w) else { return Ok(false) };
    tell(h, EM_SETSEL, 0, -1)?;
    tell(h, WM_CLEAR, 0, 0)?;
    Ok(true)
}

/// `go_on` is asked before every few letters.
pub fn text(w: Win, t: &str, mut go_on: impl FnMut() -> Result<(), ActError>) -> Result<(), ActError> {
    let t = t.replace("\r\n", "\n");
    let mut to = way(w);
    for (n, c) in t.chars().enumerate() {
        if n % 8 == 0 {
            go_on()?;
        }
        let mut u = [0u16; 2];
        match (&to, c) {
            (Way::Letters { h, lines: true }, '\n') => new_line(*h)?,
            // It may do something: press the button of the window, go to the next field.
            (Way::Keys { .. } | Way::Letters { lines: false, .. }, '\n' | '\t') => {
                input::press(&[if c == '\n' { ENTER } else { TAB }])?;
                std::thread::sleep(Duration::from_millis(60));
                go_on()?;
                to = way(w);
            }
            (Way::Letters { h, .. }, c) => {
                for s in c.encode_utf16(&mut u) {
                    letter(*h, *s)?;
                }
            }
            (Way::Keys { pause }, c) => {
                input::letter(c.encode_utf16(&mut u))?;
                std::thread::sleep(*pause);
            }
        }
    }
    Ok(())
}

/// Whether a text can be expected to be found in the field after it has been typed.
pub fn can_be_read_back(t: &str) -> bool {
    !t.trim().is_empty() && !t.contains('\t')
}

/// Whether the text is in the field. The field may have put spaces or marks into it, such as those of a phone number.
pub fn is_in(field: &str, t: &str) -> bool {
    let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let lines = |s: &str| s.replace("\r\n", "\n").replace('\r', "\n").replace('\u{a0}', " ");
    let (a, b) = (plain(field), plain(t));
    lines(field).contains(lines(t).trim_end()) || !b.is_empty() && a.contains(&b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_typed_is_found() {
        assert!(is_in("Első\rÁrvíztűrő 12.\r", "Első\nÁrvíztűrő 12.\n"));
        assert!(is_in("+36 (1) 234-5678", "+3612345678"));
        assert!(is_in("régi szöveg új", "új"));
        assert!(is_in("a = {b};", "= {b};"));
        assert!(!is_in("Szia\rttttttttttttttt\r", "Szia George!\n"));
        assert!(!is_in("", "a"));
        assert!(!is_in("...", "+++"));
        assert!(!can_be_read_back("név\tjelszó") && !can_be_read_back("\n") && can_be_read_back("a\n"));
    }

    /// Into the Notepad that PERECIX_TEST_NOTEPAD starts, with the real keyboard: only on a machine that is thrown away.
    #[test]
    #[ignore]
    fn notepad_gets_every_letter() {
        let Some(notepad) = std::env::var_os("PERECIX_TEST_NOTEPAD") else { return };
        let file = std::env::temp_dir().join("perecix-typing.txt");
        std::fs::write(&file, "").unwrap();
        std::process::Command::new(notepad).arg(&file).spawn().unwrap();
        let uia = Uia::new().unwrap();
        let mut field = None;
        for _ in 0..120 {
            std::thread::sleep(Duration::from_millis(500));
            field = crate::win::find("perecix-typing").and_then(|w| Some((w, uia.find(w, "field", None).ok()??)));
            if field.is_some() {
                break;
            }
        }
        let (w, t) = field.expect("Notepad has not opened");
        // The Start menu is open on a new Windows.
        input::press(&[0x1B]).unwrap();
        std::thread::sleep(Duration::from_secs(3));
        let all = "Szia George!\nEzt a Perecix Scripts írta.\nÁrvíztűrő tükörfúrógép, 1234567890.\n(a+b)={c}[d] ~^'\"@#$%&*!? €\tUPPER 😀\n";
        for n in 0..10 {
            w.front().unwrap();
            t.focus().unwrap();
            assert!(clear(w).unwrap());
            let mine = format!("{all}{n}. ");
            text(w, &mine, || Ok(())).unwrap();
            input::press(&[0x11, 0x53]).unwrap();
            let there = t.text().unwrap().replace("\r\n", "\n").replace('\r', "\n");
            assert_eq!(there.trim_end(), mine.trim_end(), "at {n}");
            std::thread::sleep(Duration::from_millis(1500));
            let saved = std::fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
            assert_eq!(saved.trim_start_matches('\u{feff}').trim_end(), mine.trim_end(), "saved, at {n}");
        }
        println!("way: {}", if matches!(way(w), Way::Letters { .. }) { "letters" } else { "keys" });
    }
}
