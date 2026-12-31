use std::future::Future;
use std::task::{Context, Poll, Waker};

use super::*;
use crate::library::Standing;
use crate::tests::Folder;

/// The made-up cloud never waits.
fn done<T>(f: impl Future<Output = T>) -> T {
    match std::pin::pin!(f).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(v) => v,
        Poll::Pending => panic!("it waits"),
    }
}

#[derive(Default)]
struct Cloud {
    files: Mutex<Vec<(String, u64, Vec<u8>)>>,
    no_upload: AtomicBool,
    /// Something the user does just then.
    meanwhile: Mutex<Option<Box<dyn FnOnce()>>>,
    uploads: std::sync::atomic::AtomicUsize,
}

impl Drive for Cloud {
    type Error = &'static str;
    async fn list(&self) -> Result<Vec<RemoteFile>, Self::Error> {
        Ok(self.files.lock().iter().map(|f| RemoteFile { id: f.0.clone(), version: Some(f.1.to_string()) }).collect())
    }
    async fn download(&self, id: &str) -> Result<Vec<u8>, Self::Error> {
        self.files.lock().iter().find(|f| f.0 == id).map(|f| f.2.clone()).ok_or("404")
    }
    async fn upload(&self, id: Option<&str>, body: Vec<u8>) -> Result<RemoteFile, Self::Error> {
        if self.no_upload.load(Ordering::SeqCst) {
            return Err("offline");
        }
        if let Some(f) = self.meanwhile.lock().take() {
            f();
        }
        let n = self.uploads.fetch_add(1, Ordering::SeqCst) as u64 + 1000;
        let mut files = self.files.lock();
        let id = id.map_or(format!("f{n}"), String::from);
        files.retain(|f| f.0 != id);
        files.push((id.clone(), n, body));
        Ok(RemoteFile { id, version: Some(n.to_string()) })
    }
    async fn delete(&self, id: &str) -> Result<(), Self::Error> {
        self.files.lock().retain(|f| f.0 != id);
        Ok(())
    }
}

impl Cloud {
    fn text(&self) -> String {
        self.files.lock().iter().map(|f| String::from_utf8_lossy(&f.2).into_owned()).collect()
    }
    fn put(&self, text: &str) {
        *self.files.lock() = vec![("x".into(), 1, text.as_bytes().to_vec())];
    }
}

struct Computer {
    l: Library,
    s: Sync,
    d: Folder,
}

impl Computer {
    fn new() -> Self {
        let d = Folder::new();
        let (l, s) = (Library::new(&d.0.join("files"), &d.0.join("own")).unwrap(), Sync::new(&d.0.join("own")));
        s.use_account("a@example.com");
        s.choose(&l, &[]).unwrap();
        Self { l, s, d }
    }
    /// Changed `ago` seconds before now.
    fn write(&self, id: &str, source: &str, ago: u64) {
        self.l.write(id, &c(source)).unwrap();
        std::fs::File::options().write(true).open(self.l.file(id)).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(ago)).unwrap();
        self.s.dirty.store(true, Ordering::SeqCst);
    }
    fn round(&self, cloud: &Cloud) -> Outcome {
        done(self.s.round(cloud, &self.l)).unwrap()
    }
    fn source(&self, id: &str) -> Option<String> {
        self.l.content(id).map(|c| c.source)
    }
    fn aside(&self) -> usize {
        std::fs::read_dir(self.l.folder().join("deleted")).map_or(0, |d| d.count())
    }
}

fn c(source: &str) -> Content {
    Content { source: source.into(), schema: String::new() }
}

#[test]
fn a_script_gets_over_but_not_its_approval() {
    let (cloud, a, b) = (Cloud::default(), Computer::new(), Computer::new());
    a.l.write("x", &Content { source: "print(1)".into(), schema: "{}".into() }).unwrap();
    a.l.approve("x", &a.l.content("x").unwrap(), String::new()).unwrap();
    assert_eq!(a.round(&cloud), Outcome { here: false, there: true });
    assert_eq!(b.round(&cloud), Outcome { here: true, there: false });
    assert_eq!(b.l.content("x"), a.l.content("x"));
    assert_eq!((b.l.script("x").unwrap().standing, b.l.runnable("x").is_none()), (Standing::New, true));
    assert_eq!(a.l.script("x").unwrap().standing, Standing::Approved);
    // Then there is nothing to do.
    b.s.dirty.store(true, Ordering::SeqCst);
    assert_eq!((a.round(&cloud), b.round(&cloud)), Default::default());

    // What was approved here does not run in its new form until it is approved again.
    b.l.approve("x", &b.l.content("x").unwrap(), String::new()).unwrap();
    a.write("x", "print(2)", 0);
    a.round(&cloud);
    assert!(b.round(&cloud).here);
    assert_eq!((b.source("x").as_deref(), b.l.script("x").unwrap().standing, b.l.runnable("x").is_none()), (Some("print(2)"), Standing::Changed, true));
    assert_eq!(b.aside(), 0, "nothing of the user's was lost, so nothing has to be kept");
}

#[test]
fn the_newer_one_wins_and_the_other_is_kept() {
    let (cloud, a, b) = (Cloud::default(), Computer::new(), Computer::new());
    a.write("x", "first", 100);
    a.round(&cloud);
    b.round(&cloud);
    a.write("x", "older", 50);
    b.write("x", "newer", 20);
    b.round(&cloud);
    a.round(&cloud);
    b.round(&cloud);
    assert_eq!((a.source("x").as_deref(), b.source("x").as_deref()), (Some("newer"), Some("newer")));
    assert_eq!((a.aside(), b.aside()), (1, 0));
    // The same name on two computers that have not met yet.
    let n = Computer::new();
    n.write("x", "of a third", 5000);
    n.round(&cloud);
    assert_eq!((n.source("x").as_deref(), n.aside()), (Some("newer"), 1));
}

#[test]
fn a_slow_clock_does_not_lose_a_change() {
    let (cloud, a, b) = (Cloud::default(), Computer::new(), Computer::new());
    a.write("x", "first", 0);
    a.round(&cloud);
    b.round(&cloud);
    b.write("x", "second", 3600);
    b.round(&cloud);
    a.round(&cloud);
    assert_eq!(a.source("x").as_deref(), Some("second"));
}

#[test]
fn deleting_goes_over_but_a_missing_file_comes_back() {
    let (cloud, a, b) = (Cloud::default(), Computer::new(), Computer::new());
    a.write("x", "1", 10);
    a.write("y", "2", 10);
    a.round(&cloud);
    b.round(&cloud);
    // Not by the app: it may be a folder that was emptied by mistake.
    std::fs::remove_file(b.l.file("y")).unwrap();
    b.s.dirty.store(true, Ordering::SeqCst);
    b.round(&cloud);
    assert_eq!(b.source("y").as_deref(), Some("2"));

    a.l.delete("x").unwrap();
    a.s.deleted("x");
    a.round(&cloud);
    assert!(b.round(&cloud).here);
    assert_eq!((b.l.ids(), b.aside()), (vec!["y".to_string()], 1));
    assert_eq!((a.round(&cloud), b.round(&cloud)), Default::default());
    // Made again with the same name.
    b.write("x", "again", 0);
    b.round(&cloud);
    a.round(&cloud);
    assert_eq!(a.source("x").as_deref(), Some("again"));
}

#[test]
fn a_change_after_the_deletion_stays() {
    let (cloud, a, b) = (Cloud::default(), Computer::new(), Computer::new());
    a.write("x", "1", 100);
    a.round(&cloud);
    b.round(&cloud);
    a.l.delete("x").unwrap();
    a.s.deleted("x");
    a.round(&cloud);
    std::thread::sleep(std::time::Duration::from_millis(30));
    b.write("x", "work of today", 0);
    b.round(&cloud);
    a.round(&cloud);
    assert_eq!((a.source("x").as_deref(), b.source("x").as_deref()), (Some("work of today"), Some("work of today")));
}

#[test]
fn kept_off_drive() {
    let (cloud, a, b) = (Cloud::default(), Computer::new(), Computer::new());
    a.write("mine", "private words", 10);
    a.write("x", "1", 10);
    a.s.choose(&a.l, &["mine".into()]).unwrap();
    a.round(&cloud);
    b.round(&cloud);
    assert!(!cloud.text().contains("private") && !cloud.text().contains("mine"));
    assert_eq!(b.l.ids(), ["x"]);

    let off = |c: &Computer, id: &str, on: bool| {
        let mut p = c.l.prefs(id);
        p.local_only = on;
        c.l.set_prefs(id, &p).unwrap();
        c.s.local_only(id, on);
    };
    // Withdrawn: it leaves Drive, and every computer keeps its own.
    a.write("x", "secret plan", 0);
    a.round(&cloud);
    b.round(&cloud);
    off(&a, "x", true);
    a.round(&cloud);
    b.round(&cloud);
    assert!(!cloud.text().contains("secret plan"));
    assert_eq!((a.source("x"), b.source("x"), b.l.prefs("x").local_only), (Some("secret plan".into()), Some("secret plan".into()), true));
    b.write("x", "a change on the other one", 0);
    b.round(&cloud);
    assert!(!cloud.text().contains("a change"));
    // And back, also without a change in it.
    off(&a, "x", false);
    a.round(&cloud);
    b.round(&cloud);
    assert!(cloud.text().contains("secret plan"));
    assert_eq!(b.source("x").as_deref(), Some("a change on the other one"), "b still keeps its own");
}

#[test]
fn switched_off_while_it_goes_up() {
    let (cloud, a) = (Cloud::default(), std::sync::Arc::new(Computer::new()));
    a.write("x", "secret plan", 0);
    let also = a.clone();
    *cloud.meanwhile.lock() = Some(Box::new(move || {
        also.l.set_prefs("x", &crate::library::Prefs { local_only: true, ..Default::default() }).unwrap();
        also.s.local_only("x", true);
    }));
    a.round(&cloud);
    assert!(cloud.text().contains("secret plan"), "it was too late for this round");
    assert!(a.round(&cloud).there && !cloud.text().contains("secret plan"));
    assert_eq!(a.source("x").as_deref(), Some("secret plan"));
}

#[test]
fn nothing_is_written_over_that_can_not_be_read() {
    let a = Computer::new();
    a.write("x", "1", 0);
    for bad in ["", "not json", "[]", r#"{"format":1}"#, r#"{"format":2,"scripts":{}}"#] {
        let cloud = Cloud::default();
        cloud.put(bad);
        assert_eq!(done(a.s.round(&cloud, &a.l)), Err(Failed::Unreadable), "{bad}");
        assert_eq!(cloud.text(), bad);
        assert!(a.s.dirty.load(Ordering::SeqCst));
    }
    // One entry it does not know goes back as it was, and names stay in the folder.
    let cloud = Cloud::default();
    cloud.put(r#"{"format":1,"scripts":{"../evil":{"updated":9,"source":"bad"},"z":{"updated":9,"kind":"new"},"ok":{"updated":9,"source":"fine"}}}"#);
    a.round(&cloud);
    assert_eq!(a.l.ids(), ["ok", "x"]);
    assert!(!a.d.0.join("evil.py").exists());
    let v: Value = serde_json::from_str(&cloud.text()).unwrap();
    assert_eq!((&v["scripts"]["z"]["kind"], &v["scripts"]["../evil"]["source"], &v["scripts"]["x"]["source"]), (&json!("new"), &json!("bad"), &json!("1")));
}

#[test]
fn errors_lose_nothing() {
    let (cloud, a, b) = (Cloud::default(), Computer::new(), Computer::new());
    a.write("x", "1", 0);
    cloud.no_upload.store(true, Ordering::SeqCst);
    assert_eq!(done(a.s.round(&cloud, &a.l)), Err(Failed::Drive("offline")));
    cloud.no_upload.store(false, Ordering::SeqCst);
    assert!(a.round(&cloud).there);
    b.round(&cloud);
    // The folder is not there: that is not a deletion.
    std::fs::rename(a.l.folder(), a.d.0.join("away")).unwrap();
    a.s.dirty.store(true, Ordering::SeqCst);
    assert_eq!(done(a.s.round(&cloud, &a.l)), Err(Failed::Folder));
    b.s.dirty.store(true, Ordering::SeqCst);
    b.round(&cloud);
    assert_eq!(b.source("x").as_deref(), Some("1"));
}

#[test]
fn two_files_become_one() {
    let (cloud, a, b) = (Cloud::default(), Computer::new(), Computer::new());
    let other = Cloud::default();
    a.write("x", "1", 0);
    b.write("y", "2", 0);
    a.round(&cloud);
    b.round(&other);
    cloud.files.lock().push(other.files.lock().pop().map(|f| ("second".into(), f.1, f.2)).unwrap());
    a.round(&cloud);
    assert_eq!((a.l.ids(), cloud.files.lock().len()), (vec!["x".to_string(), "y".into()], 1));
}

#[test]
fn another_account_starts_again() {
    let (cloud, a) = (Cloud::default(), Computer::new());
    a.write("x", "1", 0);
    a.round(&cloud);
    a.s.use_account("a@example.com");
    assert!(a.s.chosen());
    a.s.use_account("b@example.com");
    assert!(!a.s.chosen() && !Sync::new(&a.d.0.join("own")).chosen());
}
