//! With a real Python: `PERECIX_TEST_PYTHON`, or the one on the path.

use super::*;
use crate::tests::Folder;

#[derive(Default)]
struct Seen {
    acts: Mutex<Vec<String>>,
    over: Mutex<Vec<State>>,
    unlocked: AtomicBool,
}
struct App(Arc<Seen>);

impl Host for App {
    fn act(&self, act: &Act, what: &str, data: &Value) -> Result<Value, ActError> {
        self.0.acts.lock().push(what.into());
        match what {
            "safe.copy" => {
                act.secret();
                act.hold("safe", || self.0.unlocked.load(Ordering::Acquire))?;
                Ok(Value::Null)
            }
            "safe.get" => {
                act.hide("made-up \"tokén\"");
                Ok(act.identity().map(|i| format!("made-up \"tokén\"{}", if i.hash.len() == 64 { "" } else { "?" })).into())
            }
            "clipboard.get" => Err(ActError::not_allowed("clipboard")),
            _ => Ok(json!({ "what": what, "keys": data.as_object().map(serde_json::Map::len) })),
        }
    }
    fn run_over(&self, run: &Run) {
        self.0.over.lock().push(run.state);
    }
}

struct Try {
    e: Arc<Engine>,
    seen: Arc<Seen>,
    d: Folder,
}

fn python() -> PathBuf {
    std::env::var_os("PERECIX_TEST_PYTHON").map(PathBuf::from).unwrap_or_else(|| if cfg!(windows) { "python".into() } else { "python3".into() })
}
fn open(d: &std::path::Path, seen: &Arc<Seen>) -> Arc<Engine> {
    let library = Library::new(&d.join("files"), &d.join("kept")).unwrap();
    let python = Python::new(&d.join("python"), PathBuf::new(), Some(python())).unwrap();
    Engine::new(library, python, d.join("kept"), Box::new(App(seen.clone()))).unwrap()
}

impl Try {
    fn new() -> Self {
        let (d, seen) = (Folder::new(), Arc::new(Seen::default()));
        Self { e: open(&d.0, &seen), seen, d }
    }
    fn script(&self, id: &str, uses: &str, body: &str) {
        let source = format!("# /// script\n# tool.perecix.uses = [{uses}]\n# ///\nfrom perecix import *\n{body}\n");
        self.e.library.approve(id, &Content { source, schema: String::new() }, String::new()).unwrap();
    }
    fn start(&self, id: &str) -> String {
        self.e.start(id, Value::Null, "you").unwrap()
    }
    /// Waits for something to be true of the run.
    fn until(&self, id: &str, what: impl Fn(&Run) -> bool) -> Run {
        for _ in 0..1000 {
            let r = self.e.run(id).unwrap();
            if what(&r) {
                return r;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("it never came: {:#?}", self.e.run(id).unwrap());
    }
    fn over(&self, id: &str) -> Run {
        self.until(id, |r| r.state.over())
    }
    fn turn(&self, id: &str) -> Step {
        self.until(id, |r| r.steps.iter().any(|s| s.turn.is_some())).steps.into_iter().find(|s| s.turn.is_some()).unwrap()
    }
}

#[test]
fn a_script_runs_to_its_end() {
    let t = Try::new();
    t.script("a", "", "print('hello')\nwith step('One') as s:\n    s.result.x = 3\nwith step('Two'):\n    print('token=abc')\nresult(sum=s.result.x + 1)");
    let r = t.over(&t.start("a"));
    assert_eq!((r.state, &r.result, r.error.as_str()), (State::Done, &json!({ "sum": 4 }), ""));
    assert_eq!(r.steps.iter().map(|s| (s.name.as_str(), s.state)).collect::<Vec<_>>(), [("One", StepState::Done), ("Two", StepState::Done)]);
    assert!(r.log.iter().any(|l| l.text == "hello") && r.log.iter().any(|l| l.text == "token=•••" && l.step.is_some()));
    assert_eq!(r.flow.as_array().unwrap().len(), 2);
    // The app is told a moment after the run is over.
    for _ in 0..100 {
        if !t.seen.over.lock().is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(*t.seen.over.lock(), [State::Done]);
    let s = t.e.stats.since(0);
    assert!(s.len() == 1 && s[0].work_ms > 0 && s[0].wait_ms == 0);
}

#[test]
fn what_is_not_approved_does_not_start() {
    let t = Try::new();
    assert_eq!(t.e.start("a", Value::Null, "you"), Err(StartError::NoSuchScript));
    t.script("a", "", "print(1)");
    std::fs::write(t.e.library.file("a"), "print(2)").unwrap();
    assert_eq!(t.e.start("a", Value::Null, "you"), Err(StartError::NotApproved));
    t.script("b", "", "print(1)");
    assert!(matches!(t.e.start("b", json!({ "x": 1 }), "you"), Err(StartError::Inputs { .. })));
    t.script("c", "", "with step('a'):\n  print(");
    assert!(matches!(t.e.start("c", Value::Null, "you"), Err(StartError::Broken { .. })));
    let c = Content { source: "# /// script\n# tool.perecix.programs = [{ name = 'No such program', version = '>=2' }]\n# ///".into(), schema: String::new() };
    t.e.library.approve("d", &c, String::new()).unwrap();
    assert!(matches!(t.e.start("d", Value::Null, "you"), Err(StartError::Missing { needs }) if needs.len() == 1));
    assert!(t.e.runs().is_empty());
}

#[test]
fn turns_of_the_ai_and_of_the_user() {
    let t = Try::new();
    t.script("a", "", "r = ai.turn('Review', 'Look at it', returns={'good': 'is it'})\nyou.turn('Sign in', 'Do it')\nresult(good=r.good)");
    let id = t.start("a");
    let r = t.e.wait(&id, Duration::from_secs(20)).unwrap();
    assert_eq!(r.state, State::Ai);
    let s = t.turn(&id);
    assert!(t.e.answer(&id, &s.id, "Claude", Answer::Done(json!({}))).unwrap_err().contains("good"));
    t.e.answer(&id, &s.id, "Claude", Answer::Done(json!({ "good": true }))).unwrap();
    let r = t.until(&id, |r| r.state == State::You);
    let s = r.steps.iter().find(|s| s.turn.is_some()).unwrap();
    assert!(t.e.answer(&id, &s.id, "Claude", Answer::Done(json!({}))).unwrap_err().contains("user's turn"));
    std::thread::sleep(Duration::from_millis(100));
    t.e.answer(&id, &s.id, "you", Answer::Done(json!({}))).unwrap();
    let r = t.over(&id);
    assert_eq!((r.state, &r.result["good"], r.steps[0].by.as_str()), (State::Done, &json!(true), "Claude"));
    assert!(r.you_ms >= 100);
}

#[test]
fn a_failed_step_goes_to_who_may_get_it() {
    let t = Try::new();
    t.script("a", "", "n = 0\nwith step('Outer'):\n    with step('Inner', returns={'v': 'a number'}) as s:\n        n += 1\n        if n < 3: raise ValueError('no')\n        s.result.v = n\nresult(v=s.result.v)");
    // To the user, as the AI has not been allowed.
    let id = t.start("a");
    let s = t.turn(&id);
    assert_eq!((s.turn.as_ref().unwrap().who, s.error.as_str(), s.name.as_str()), (Who::You, "ValueError: no", "Inner"));
    t.e.answer(&id, &s.id, "you", Answer::Retry).unwrap();
    t.until(&id, |r| r.steps[1].tries == 2 && r.steps[1].turn.is_some());
    t.e.hand_over(&id, &s.id).unwrap();
    t.e.answer(&id, &s.id, "Claude", Answer::Done(json!({ "v": 8 }))).unwrap();
    assert_eq!(t.over(&id).result, json!({ "v": 8 }));
    // Giving it up ends the whole, and nobody is asked again about the outer one.
    let mut p = t.e.library.prefs("a");
    p.ai_on_error = true;
    t.e.library.set_prefs("a", &p).unwrap();
    let id = t.start("a");
    let s = t.turn(&id);
    assert_eq!(s.turn.unwrap().who, Who::Ai);
    t.e.answer(&id, &s.id, "Claude", Answer::GiveUp).unwrap();
    let r = t.over(&id);
    assert_eq!((r.state, r.error.as_str()), (State::Failed, "ValueError: no"));
    assert!(r.steps.iter().all(|s| s.state == StepState::Failed));
}

#[test]
fn a_step_with_the_safe_is_never_the_ais() {
    let t = Try::new();
    t.script("a", "'safe:X'", "with step('Sign in'):\n    safe.copy('X', 'password')\n    raise ValueError('no')");
    let mut p = t.e.library.prefs("a");
    p.ai_on_error = true;
    t.e.library.set_prefs("a", &p).unwrap();
    let id = t.start("a");
    let s = t.turn(&id);
    let turn = s.turn.unwrap();
    assert_eq!((turn.why, turn.text.as_str(), turn.who), (Why::Hold, "safe", Who::You));
    assert_eq!(t.e.run(&id).unwrap().state, State::You);
    t.seen.unlocked.store(true, Ordering::Release);
    let r = t.until(&id, |r| r.steps[0].turn.as_ref().is_some_and(|t| t.why == Why::Failed));
    assert_eq!(r.steps[0].turn.as_ref().unwrap().who, Who::You);
    assert!(t.e.hand_over(&id, &s.id).is_err());
    t.e.stop(&id);
    assert_eq!(t.over(&id).state, State::Stopped);
}

#[test]
fn stopping_ends_what_it_has_started() {
    let t = Try::new();
    let mark = t.d.0.join("alive");
    let m = mark.to_string_lossy().replace('\\', "/");
    let child = format!("import time\nwhile True:\n    open(r'{m}', 'w').close(); time.sleep(0.05)");
    t.script("a", "", &format!("import subprocess, sys, time\nwith step('Long'):\n    subprocess.Popen([sys.executable, '-c', {child:?}])\n    time.sleep(60)"));
    let id = t.start("a");
    for _ in 0..500 {
        if mark.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(mark.exists());
    assert_eq!(t.e.start("a", Value::Null, "you"), Err(StartError::AlreadyRunning));
    t.e.stop_all();
    assert_eq!(t.over(&id).state, State::Stopped);
    std::thread::sleep(Duration::from_millis(300));
    std::fs::remove_file(&mark).unwrap();
    std::thread::sleep(Duration::from_millis(400));
    assert!(!mark.exists(), "the program it has started is still running");
    assert!(!t.e.busy());
}

#[test]
fn what_is_launched_goes_on() {
    let t = Try::new();
    let mark = t.d.0.join("alive");
    let m = mark.to_string_lossy().replace('\\', "/");
    // It ends by itself.
    let child = format!("import time\nfor _ in range(60):\n    open(r'{m}', 'w').close(); time.sleep(0.05)");
    t.script("a", "\"run:*\"", &format!("import sys, time\nwith step('Launch'):\n    launch([sys.executable, '-c', {child:?}])\nwith step('Long'):\n    time.sleep(60)"));
    let id = t.start("a");
    t.until(&id, |r| r.steps.len() == 2);
    for _ in 0..500 {
        if mark.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    t.e.stop_all();
    assert_eq!(t.over(&id).state, State::Stopped);
    std::thread::sleep(Duration::from_millis(300));
    std::fs::remove_file(&mark).unwrap();
    std::thread::sleep(Duration::from_millis(600));
    assert!(mark.exists(), "it was ended together with the script");
    std::thread::sleep(Duration::from_millis(3000));
}

#[test]
fn pause_and_step_by_step() {
    let t = Try::new();
    let c = Content { source: "from perecix import *\nwith step('One'):\n    pass\nwith step('Two'):\n    pass".into(), schema: String::new() };
    let id = t.e.try_out("a", c, Value::Null).unwrap();
    let r = t.until(&id, |r| r.paused);
    assert_eq!((r.state, r.steps.len()), (State::Paused, 0));
    t.e.pause(&id, false);
    let r = t.until(&id, |r| r.paused && r.steps.len() == 1);
    assert_eq!(r.steps[0].name, "One");
    t.e.pause(&id, false);
    assert_eq!(t.over(&id).state, State::Done);
}

#[test]
fn a_script_in_a_script() {
    let t = Try::new();
    t.script("inner", "", "you.turn('Yes?', '')\nresult(n=7)");
    t.script("a", "'script:inner'", "with step('Other'):\n    r = script.run('inner')\nresult(n=r.n)");
    t.script("b", "", "with step('Other'):\n    script.run('inner')");
    let id = t.start("a");
    let r = t.until(&id, |r| r.state == State::You);
    let child = r.steps[0].child.clone().unwrap();
    let s = t.turn(&child);
    t.e.answer(&child, &s.id, "you", Answer::Done(json!({}))).unwrap();
    assert_eq!(t.over(&id).result, json!({ "n": 7 }));
    assert_eq!(t.e.run(&child).unwrap().parent, Some(id));
    let id = t.start("b");
    assert!(t.turn(&id).error.contains("not in the script's uses"));
    t.e.stop(&id);
    // Stopping the outer one stops the inner one.
    let id = t.start("a");
    let child = t.until(&id, |r| r.state == State::You).steps[0].child.clone().unwrap();
    t.e.stop(&id);
    assert_eq!(t.over(&child).state, State::Stopped);
}

#[test]
fn a_late_ai_and_what_the_app_does() {
    let t = Try::new();
    t.e.ai_patience.store(1, Ordering::Relaxed);
    t.script("a", "", "ai.turn('Review', '')");
    let id = t.start("a");
    t.until(&id, |r| r.state == State::Ai);
    let r = t.until(&id, |r| r.state == State::You);
    assert!(r.log.iter().any(|l| l.text == "ai-late"));
    t.e.stop(&id);
    t.script("b", "'clipboard'", "with step('Clip'):\n    clipboard.clear()\n    clipboard.get()");
    let id = t.start("b");
    assert!(t.turn(&id).error.contains("clipboard"));
    assert_eq!(*t.seen.acts.lock(), ["clipboard.clear", "clipboard.get"]);
    t.e.stop(&id);
}

#[test]
fn after_a_restart_the_runs_are_still_there() {
    let t = Try::new();
    t.script("a", "", "you.turn('Yes?', '')");
    let id = t.start("a");
    t.until(&id, |r| r.state == State::You);
    std::thread::sleep(Duration::from_millis(1200));
    let again = open(&t.d.0, &t.seen);
    let r = again.run(&id).unwrap();
    assert_eq!((r.state, r.steps[0].state), (State::Interrupted, StepState::Skipped));
    t.e.stop_all();
}

#[test]
fn what_comes_from_the_safe_does_not_get_out() {
    let t = Try::new();
    t.script("b", "", "result(x=inputs.get('x'))");
    t.script(
        "a",
        "'safe:Sample', 'script:b'",
        r#"
import base64, json, sys, urllib.parse
p = safe.get('Sample')
assert p == 'made-up "tokén"', 'it got something else'
with step('Says it'):
    print('it is', p, [p], json.dumps(p), urllib.parse.quote(p), base64.b64encode(p.encode()).decode())
    print('x' * 3995 + p)
    print(p, file=sys.stderr)
    import os; os.write(2, (p + '\n').encode())
with step('Gives ' + p, retry=0) as s:
    s.result.x = {p: [p]}
try:
    script.run('b', x=p)
except ScriptError as e:
    print('refused:', e)
result(y=p)
raise ValueError(p)
"#,
    );
    let r = t.over(&t.start("a"));
    let all = serde_json::to_string(&r).unwrap();
    assert!(r.state == State::Failed && r.error.contains("•••") && r.result["y"] == "•••" && r.steps[1].result["x"] == json!({ "•••": ["•••"] }), "{r:#?}");
    assert!(r.log.iter().any(|l| l.text.starts_with("refused: what was read from the Safe")), "{all}");
    for bad in ["made-up", "tokén", "u00e9n", "tok%C3", "bWFkZS11c"] {
        assert!(!all.contains(bad), "{bad}: {all}");
    }
}
