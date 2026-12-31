//! Writes a text into the field that has the keyboard.

use std::collections::HashMap;
use std::time::Duration;

use scripts_core::engine::ActError;

use super::input;
use super::win::Win;

/// It needs the keys: a field that is emptied from outside does not always tell its own program.
pub fn clear(_: Win) -> Result<bool, ActError> {
    Ok(false)
}

/// `go_on` is asked before every few letters.
pub fn text(_: Win, t: &str, mut go_on: impl FnMut() -> Result<(), ActError>) -> Result<(), ActError> {
    let mut keys = HashMap::new();
    for (n, c) in t.replace("\r\n", "\n").chars().enumerate() {
        if n % 8 == 0 {
            go_on()?;
        }
        if c == '\n' || c == '\t' {
            // It may do something: press the button of the window, go to the next field.
            input::press(&[if c == '\n' { input::ENTER } else { input::TAB }])?;
            std::thread::sleep(Duration::from_millis(60));
            go_on()?;
            continue;
        }
        input::letter(c, *keys.entry(c).or_insert_with(|| input::key_of(c)))?;
        std::thread::sleep(Duration::from_millis(6));
    }
    Ok(())
}
