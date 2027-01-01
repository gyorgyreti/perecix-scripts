//! Presses the copy buttons of Perecix Safe, as a hand would. The master password is only the user's: while the Safe is
//! locked, the script waits.

use std::time::{Duration, Instant};

use scripts_core::engine::ActError;

use crate::uia::{Thing, Uia, BUTTON, ROW, TEXT};
use crate::{clip, win};

const TITLE: &str = "Perecix Safe";

/// Hungarian and English, as the Safe writes them.
const SEARCH: [&str; 2] = ["Keresés", "Search"];
const PASSWORDS: [&str; 2] = ["Jelszavak", "Passwords"];
const COPY: [&str; 2] = ["Másolás", "Copy"];
const LABELS: [(&str, [&str; 2]); 3] = [("username", ["Felhasználónév", "Username"]), ("password", ["Jelszó", "Password"]), ("code", ["2FA-kód", "2FA code"])];

pub fn is_safe(w: win::Win) -> bool {
    #[cfg(windows)]
    return w.program().eq_ignore_ascii_case("george-safe");
    // Also the one of the trials.
    #[cfg(target_os = "macos")]
    w.bundle().starts_with("hu.gyorgyreti.georgesafe")
}

/// Its big window. The tab and the panel have no such title.
pub fn window() -> Option<win::Win> {
    win::all().into_iter().find(|w| w.title() == TITLE && is_safe(*w))
}

pub fn unlocked(things: &[Thing]) -> bool {
    !things.iter().any(|t| t.password) && things.iter().any(|t| t.kind == BUTTON && PASSWORDS.iter().any(|p| t.name.starts_with(p)))
}

/// Where the page of the open entry begins: under its name it says when it was changed.
fn page(things: &[Thing]) -> Option<usize> {
    let last = things.iter().rposition(|t| t.kind == ROW)?;
    things[last..].iter().position(|t| t.name.starts_with("Módosítva") || t.name.starts_with("Changed")).map(|i| i + last)
}

/// The copy button of what is asked, in the open entry. The things are in the order of reading: a label, its value, its buttons.
fn button<'a>(things: &'a [Thing], field: &str) -> Option<&'a Thing> {
    let labels = LABELS.iter().find(|l| l.0 == field)?.1;
    let t = &things[page(things)?..];
    let is_button = |t: &Thing| t.kind == BUTTON;
    // A label comes after the buttons of the one before it. A value with the same text does not.
    let label = (1..t.len()).find(|i| is_button(&t[i - 1]) && !is_button(&t[*i]) && labels.contains(&t[*i].name.as_str()))?;
    // Its value may be in more than one piece.
    let first = (label + 2..t.len().min(label + 8)).find(|i| is_button(&t[*i]))?;
    let buttons = &t[first..];
    buttons.iter().take_while(|t| is_button(t)).find(|t| COPY.contains(&t.name.as_str()))
}

/// The rows that may be this entry. A row is read as `S Sample someone`: the letter of its picture, its name, its user. Where
/// the name ends can't be seen, only on the page of the entry.
fn rows<'a>(things: &'a [Thing], entry: &str) -> Vec<&'a Thing> {
    let may = |name: &str| name.split_once(' ').and_then(|n| n.1.trim_start().strip_prefix(entry)).is_some_and(|r| r.is_empty() || r.starts_with(char::is_whitespace));
    things.iter().filter(|t| t.kind == ROW && may(&t.name)).collect()
}

/// The name of the entry whose page is open.
fn open_entry(things: &[Thing]) -> Option<&str> {
    things[..page(things)?].iter().rev().find(|t| t.kind == TEXT && !t.name.is_empty()).map(|t| t.name.as_str())
}

fn until(stopped: &dyn Fn() -> bool, secs: u64, f: &mut dyn FnMut() -> bool) -> Result<bool, ActError> {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if stopped() {
            return Err(ActError::new("stopped"));
        }
        if f() {
            return Ok(true);
        }
        if Instant::now() > end {
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// Finds the entry and presses its copy button. `wait`: until the user unlocks the Safe; `before`: right before the press.
pub fn press(uia: &Uia, entry: &str, field: &str, wait: impl FnOnce(&mut dyn FnMut() -> bool) -> Result<(), ActError>, stopped: &dyn Fn() -> bool, before: impl FnOnce()) -> Result<(), ActError> {
    if !LABELS.iter().any(|l| l.0 == field) {
        return Err(ActError::new(format!("from the Safe username, password or code can be copied, not {field}")));
    }
    let read = || {
        // While it draws itself it can't be read for a moment, which does not mean that there is nothing in it.
        let end = Instant::now() + Duration::from_secs(2);
        loop {
            match window().map(|w| uia.things(w)) {
                Some(Ok(t)) => return t,
                Some(Err(_)) if Instant::now() < end && !stopped() => std::thread::sleep(Duration::from_millis(100)),
                _ => return Vec::new(),
            }
        }
    };
    let list = |t: &Thing| t.kind == BUTTON && PASSWORDS.iter().any(|p| t.name.starts_with(p));
    // The page needs a moment to appear.
    until(stopped, 8, &mut || read().iter().any(|t| t.password || list(t)))?;
    if !unlocked(&read()) {
        if let Some(w) = window() {
            let _ = w.front();
        }
        wait(&mut || unlocked(&read()))?;
    }
    // To the list of passwords, from wherever it is.
    let mut asked = false;
    let there = until(stopped, 6, &mut || {
        let t = read();
        if t.iter().any(|t| SEARCH.contains(&t.name.as_str())) && !rows(&t, entry).is_empty() {
            return true;
        }
        asked = asked || t.iter().find(|t| list(t)).is_some_and(Thing::invoke);
        false
    })?;
    if !there {
        return Err(ActError::new(format!("there is no such entry in the Safe: {entry}")));
    }
    // One name can be the beginning of another: only the page of the entry tells which it is.
    let many = rows(&read(), entry).len();
    if many > 20 {
        return Err(ActError::new(format!("the Safe has too many entries that begin like this: {entry}")));
    }
    let open = |i: usize| -> Result<bool, ActError> {
        let t = read();
        let row = rows(&t, entry).get(i).map(|r| (r.name.clone(), r.default_action()));
        let Some((row, true)) = row else { return Err(ActError::new("the entry could not be opened in the Safe")) };
        let mut name = None;
        until(stopped, 4, &mut || {
            name = open_entry(&read()).map(String::from);
            // The page before it may still be there.
            name.as_ref().is_some_and(|n| row.split_once(' ').is_some_and(|r| r.1.trim_start().starts_with(n.as_str())))
        })?;
        Ok(name.as_deref() == Some(entry))
    };
    let mut right = Vec::new();
    for i in 0..many {
        if open(i)? {
            right.push(i);
        }
    }
    match right[..] {
        [] => return Err(ActError::new(format!("there is no such entry in the Safe: {entry}"))),
        [i] if i + 1 == many => {}
        [i] => {
            open(i)?;
        }
        _ => return Err(ActError::new(format!("the Safe has more than one entry with this name: {entry}"))),
    }
    if !until(stopped, 3, &mut || button(&read(), field).is_some())? {
        return Err(ActError::new(format!("the copy button found no {field} in the entry \"{entry}\" of Perecix Safe. If it is a key, connect the Safe in Perecix Scripts under Settings › Safe, then the script can read it")));
    }
    let t = read();
    before();
    if open_entry(&t) == Some(entry) && button(&t, field).is_some_and(Thing::invoke) { Ok(()) } else { Err(ActError::new("the copy button of the Safe could not be pressed")) }
}

/// The number of the clipboard with the copied thing on it comes back.
pub fn copy(uia: &Uia, entry: &str, field: &str, wait: impl FnOnce(&mut dyn FnMut() -> bool) -> Result<(), ActError>, stopped: &dyn Fn() -> bool) -> Result<u32, ActError> {
    let was_open = window().is_some();
    if !was_open {
        // It runs in only one copy: starting it again opens its window.
        win::open_from_start(TITLE)?;
        if !until(stopped, 20, &mut || window().is_some())? {
            return Err(ActError::new("Perecix Safe did not open"));
        }
    }
    let mut number = 0;
    press(uia, entry, field, wait, stopped, || number = clip::number())?;
    if !until(stopped, 4, &mut || clip::number() != number)? {
        return Err(ActError::new("the Safe did not copy anything"));
    }
    // It empties the clipboard first, then puts the text on it: the last number is the one that counts.
    std::thread::sleep(Duration::from_millis(120));
    if let Some(w) = window().filter(|_| !was_open) {
        w.close(); // it only hides, the Safe goes on
    }
    Ok(clip::number())
}
