//! How often and how long: one line for every finished run. It stays on this computer.

use std::io::Write;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub script: String,
    pub name: String,
    /// Seconds since 1970.
    pub at: u64,
    /// The script worked this long; what ran beside each other counts once.
    pub work_ms: u64,
    pub wait_ms: u64,
}

pub struct Stats {
    file: PathBuf,
}

impl Stats {
    pub fn new(file: PathBuf) -> Self {
        Self { file }
    }
    pub fn add(&self, e: &Entry) {
        let Ok(line) = serde_json::to_string(e) else { return };
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(&self.file).and_then(|mut f| writeln!(f, "{line}"));
    }
    /// Those since then; 0: all.
    pub fn since(&self, at: u64) -> Vec<Entry> {
        let text = std::fs::read_to_string(&self.file).unwrap_or_default();
        text.lines().filter_map(|l| serde_json::from_str::<Entry>(l).ok()).filter(|e| e.at >= at).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_line_spoils_only_itself() {
        let d = crate::tests::Folder::new();
        let s = Stats::new(d.0.join("stats.jsonl"));
        let e = |at| Entry { script: "a".into(), name: "A".into(), at, work_ms: 5, wait_ms: 0 };
        s.add(&e(1));
        std::fs::OpenOptions::new().append(true).open(d.0.join("stats.jsonl")).unwrap().write_all(b"{\"scr\n").unwrap();
        s.add(&e(9));
        assert_eq!((s.since(0).len(), s.since(5)), (2, vec![e(9)]));
    }
}
