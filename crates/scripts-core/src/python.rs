//! Python: the app's own, with uv. Every script with packages has its own environment.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sha2::{Digest, Sha256};

use crate::library::Content;
use crate::meta::Meta;

/// The version of Python the scripts get, if they do not ask for another.
pub const VERSION: &str = "3.13";

const FILES: [(&str, &str); 7] = [
    ("start.py", include_str!("../../../python/start.py")),
    ("perecix/__init__.py", include_str!("../../../python/perecix/__init__.py")),
    ("perecix/_main.py", include_str!("../../../python/perecix/_main.py")),
    ("perecix/_flow.py", include_str!("../../../python/perecix/_flow.py")),
    ("perecix/_link.py", include_str!("../../../python/perecix/_link.py")),
    ("perecix/_steps.py", include_str!("../../../python/perecix/_steps.py")),
    ("perecix/_do.py", include_str!("../../../python/perecix/_do.py")),
];

pub struct Python {
    /// Only the app writes into it.
    dir: PathBuf,
    uv: PathBuf,
    /// In tests: this one, without uv.
    fixed: Option<PathBuf>,
}

fn quiet(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(c, 0x0800_0000); // CREATE_NO_WINDOW
    c.stdin(Stdio::null())
}

impl Python {
    pub fn new(dir: &Path, uv: PathBuf, fixed: Option<PathBuf>) -> std::io::Result<Self> {
        for (name, text) in FILES {
            let f = dir.join("sdk").join(name);
            std::fs::create_dir_all(f.parent().unwrap_or(dir))?;
            if std::fs::read_to_string(&f).ok().as_deref() != Some(text) {
                std::fs::write(&f, text)?;
            }
        }
        Ok(Self { dir: dir.into(), uv, fixed })
    }

    pub fn start_file(&self) -> PathBuf {
        self.dir.join("sdk").join("start.py")
    }

    fn uv(&self, args: &[&str]) -> Result<String, String> {
        let mut c = Command::new(&self.uv);
        // Its settings come only from here: files and variables of the user's own uv do not count.
        for (k, _) in std::env::vars_os().filter(|(k, _)| k.to_string_lossy().to_uppercase().starts_with("UV_")) {
            c.env_remove(k);
        }
        c.args(["--no-config", "--no-progress", "--color", "never"]).args(args);
        c.env("UV_PYTHON_INSTALL_DIR", self.dir.join("versions")).env("UV_CACHE_DIR", self.dir.join("cache"));
        c.env("UV_PYTHON_PREFERENCE", "only-managed").env("UV_PYTHON_INSTALL_REGISTRY", "0").env("UV_PYTHON_INSTALL_BIN", "0");
        let out = quiet(&mut c).output().map_err(|e| format!("uv: {e}"))?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
        } else {
            let text = String::from_utf8_lossy(&out.stderr);
            Err(text.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("uv failed").trim().to_string())
        }
    }

    fn wanted(meta: &Meta) -> &str {
        if meta.python.trim().is_empty() { VERSION } else { meta.python.trim() }
    }

    /// The one already here for this.
    pub fn find(&self, wanted: &str) -> Option<PathBuf> {
        if let Some(f) = &self.fixed {
            return Some(f.clone());
        }
        // Ours if it is good enough, so that not every `>=3.12` brings another one.
        for w in [format!("{wanted},=={VERSION}.*"), wanted.to_string()] {
            let w = if wanted == VERSION { VERSION.to_string() } else { w };
            if let Ok(p) = self.uv(&["python", "find", "--no-python-downloads", &w]) {
                return Some(PathBuf::from(p));
            }
        }
        None
    }

    /// Downloads Python if it is not here yet.
    pub fn ready(&self, wanted: &str) -> Result<PathBuf, String> {
        if let Some(p) = self.find(wanted) {
            return Ok(p);
        }
        self.uv(&["python", "install", wanted])?;
        self.find(wanted).ok_or_else(|| format!("there is no Python {wanted}"))
    }

    /// The exact versions and checksums of the packages, for approving the script.
    pub fn lock(&self, meta: &Meta) -> Result<String, String> {
        if meta.packages.is_empty() {
            return Ok(String::new());
        }
        let python = self.ready(Self::wanted(meta))?;
        let list = self.dir.join(format!("packages-{}.in", std::process::id()));
        std::fs::write(&list, meta.packages.join("\n")).map_err(|e| e.to_string())?;
        let r = self.uv(&["pip", "compile", "--no-build", "--generate-hashes", "--no-header", "--no-annotate", "--python", &python.to_string_lossy(), &list.to_string_lossy()]);
        let _ = std::fs::remove_file(&list);
        r
    }

    fn environment(&self, meta: &Meta, lock: &str) -> PathBuf {
        let h = Sha256::digest(format!("{}\n{lock}", Self::wanted(meta)));
        self.dir.join("environments").join(h.iter().take(12).map(|b| format!("{b:02x}")).collect::<String>())
    }

    fn inside(env: &Path) -> PathBuf {
        env.join(if cfg!(windows) { "Scripts/python.exe" } else { "bin/python" })
    }

    pub fn is_ready(&self, meta: &Meta, lock: &str) -> bool {
        if meta.packages.is_empty() { self.find(Self::wanted(meta)).is_some() } else { self.environment(meta, lock).join("ready").exists() }
    }

    /// The Python that runs the script, with its packages installed.
    pub fn prepare(&self, meta: &Meta, lock: &str) -> Result<PathBuf, String> {
        let python = self.ready(Self::wanted(meta))?;
        if meta.packages.is_empty() {
            return Ok(python);
        }
        let env = self.environment(meta, lock);
        if !env.join("ready").exists() {
            let list = env.join("packages.txt");
            self.uv(&["venv", "--clear", "--python", &python.to_string_lossy(), &env.to_string_lossy()])?;
            std::fs::write(&list, lock).map_err(|e| e.to_string())?;
            // Only finished packages: building one would run its own code already now.
            self.uv(&["pip", "sync", "--no-build", "--require-hashes", "--python", &Self::inside(&env).to_string_lossy(), &list.to_string_lossy()])?;
            std::fs::write(env.join("ready"), "").map_err(|e| e.to_string())?;
        }
        Ok(Self::inside(&env))
    }

    /// The steps of a script, without running it: `{ steps, error?, line? }`.
    pub fn describe(&self, content: &Content) -> Result<serde_json::Value, String> {
        use std::io::Write;
        let python = self.find(VERSION).ok_or("Python is not ready yet")?;
        let mut c = Command::new(python);
        quiet(&mut c).args(["-I"]).arg(self.start_file()).arg("describe").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut p = c.spawn().map_err(|e| e.to_string())?;
        if let Some(mut i) = p.stdin.take() {
            let _ = i.write_all(content.source.as_bytes());
        }
        let out = p.wait_with_output().map_err(|e| e.to_string())?;
        serde_json::from_slice(&out.stdout).map_err(|_| "the script could not be read".into())
    }
}
