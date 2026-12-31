//! The line between the program of the AI and the running app: one JSON there, one back.

use std::io::{BufRead, BufReader, Write};

use serde_json::{json, Value};

/// Reading and writing, but not making another end of the same pipe (FILE_CREATE_PIPE_INSTANCE).
#[cfg(windows)]
pub const RIGHTS: u32 = 0x0012_019B;

/// Each signed-in user has their own app.
#[cfg(windows)]
pub fn name() -> String {
    use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    let mut s = 0;
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut s) };
    format!(r"\\.\pipe\perecix-scripts-{s}")
}

#[cfg(windows)]
fn open(name: &str) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const BUSY: i32 = 231;
    let mut tries = 0;
    loop {
        // The app may only learn who we are, not act in our name (SECURITY_IDENTIFICATION).
        match std::fs::OpenOptions::new().access_mode(RIGHTS).security_qos_flags(0x0001_0000).open(name) {
            Err(e) if e.raw_os_error() == Some(BUSY) && tries < 100 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            r => return r,
        }
    }
}

/// The socket is in the app's own folder, which only the user can open.
#[cfg(unix)]
pub fn name() -> String {
    std::env::home_dir().unwrap_or_default().join("Library/Application Support/Perecix Scripts/ai.sock").to_string_lossy().into_owned()
}

#[cfg(unix)]
fn open(name: &str) -> std::io::Result<std::os::unix::net::UnixStream> {
    std::os::unix::net::UnixStream::connect(name)
}

pub fn call(name: &str, client: &str, tool: &str, args: &Value) -> Result<Value, String> {
    let mut f = open(name).map_err(|_| "Perecix Scripts is not running. Ask the user to start it.".to_string())?;
    let gone = |_| "Perecix Scripts did not answer.".to_string();
    writeln!(f, "{}", json!({ "client": client, "tool": tool, "args": args })).map_err(gone)?;
    let mut line = String::new();
    BufReader::new(f).read_line(&mut line).map_err(gone)?;
    let v: Value = serde_json::from_str(&line).map_err(|_| "Perecix Scripts did not answer.".to_string())?;
    match v["error"].as_str() {
        Some(e) => Err(e.into()),
        None => Ok(v["value"].clone()),
    }
}
