//! What Perecix Scripts knows without a window.

pub mod engine;
pub mod inputs;
pub mod library;
pub mod mask;
pub mod meta;
pub mod programs;
pub mod python;
pub mod run;
pub mod seal;
pub mod stats;
pub mod sync;

use std::path::Path;

use serde::de::DeserializeOwned;
use serde::Serialize;

/// Seconds since 1970.
pub fn now() -> u64 {
    now_ms() / 1000
}
pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// Whole or not at all, also if the computer stops in the middle.
pub fn write_json(path: &Path, v: &impl Serialize) -> std::io::Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let part = path.with_extension(format!("part{}", N.fetch_add(1, Ordering::Relaxed)));
    let mut f = std::fs::File::create(&part)?;
    f.write_all(&serde_json::to_vec_pretty(v)?)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&part, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&part);
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    /// An empty folder for one test.
    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new() -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static N: AtomicU64 = AtomicU64::new(0);
            let d = std::env::temp_dir().join(format!("perecix-scripts-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
            std::fs::create_dir_all(&d).unwrap();
            Self(d)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
