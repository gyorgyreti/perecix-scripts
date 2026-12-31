//! One run of a script: its steps, whose turn it is, its log and its time.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

const MOST_LINES: usize = 4000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Running,
    Paused,
    /// Waits for the AI.
    Ai,
    /// Waits for the user.
    You,
    Done,
    Failed,
    Stopped,
    /// The computer or the app stopped in the middle of it.
    Interrupted,
}

impl State {
    pub fn over(self) -> bool {
        matches!(self, State::Done | State::Failed | State::Stopped | State::Interrupted)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    Ai,
    You,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Why {
    /// The script says so: this part is theirs.
    Turn,
    /// The step has failed.
    Failed,
    /// Something is needed from the user, and then the step goes on by itself: `Turn::text` is `safe`, `mouse`, ...
    Hold,
}

/// Somebody has to do something before the script can go on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    pub who: Who,
    pub why: Why,
    pub text: String,
    pub error: String,
    /// What has to be given back, with a description of each.
    pub returns: BTreeMap<String, String>,
    pub can_retry: bool,
    pub since: u64,
    /// Which AI has taken it.
    pub by: String,
    /// The question of the script this is the answer to.
    #[serde(skip)]
    pub ask: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepState {
    Running,
    Done,
    Failed,
    Skipped,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub id: String,
    /// Which one it is on the picture (`_flow.py`).
    pub node: String,
    pub name: String,
    pub parent: Option<String>,
    pub state: StepState,
    pub turn: Option<Turn>,
    /// Another script runs in it.
    pub child: Option<String>,
    /// Its error is not for an AI.
    pub secret: bool,
    /// Who has finished it: empty if the script itself.
    pub by: String,
    /// A program that goes on until it is stopped.
    pub keeps: bool,
    pub tries: u32,
    pub error: String,
    pub result: Value,
    pub started: u64,
    pub ended: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub at: u64,
    /// `info`, `output`, `error`, or `event`: its text is a word of the app then, with `data`.
    pub level: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    pub step: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub id: String,
    pub script: String,
    pub name: String,
    pub version: u32,
    /// `you`, `hotkey`, or the name of the AI.
    pub by: String,
    pub parent: Option<String>,
    pub inputs: Value,
    /// The picture of its steps.
    pub flow: Value,
    /// An AI may finish what fails.
    pub ai_on_error: bool,
    /// Stops before every step.
    pub stepwise: bool,
    pub state: State,
    pub paused: bool,
    pub steps: Vec<Step>,
    pub log: Vec<Line>,
    pub result: Value,
    pub error: String,
    pub started: u64,
    pub ended: u64,
    pub work_ms: u64,
    pub ai_ms: u64,
    pub you_ms: u64,
    #[serde(skip)]
    pub(crate) counted: u64,
}

impl Run {
    pub fn step(&mut self, id: &str) -> Option<&mut Step> {
        self.steps.iter_mut().find(|s| s.id == id)
    }

    /// Those that are really going on: not the ones that only have others in them.
    fn active(&self) -> impl Iterator<Item = &Step> {
        self.steps.iter().filter(|s| s.state == StepState::Running && !self.steps.iter().any(|c| c.state == StepState::Running && c.parent.as_deref() == Some(&s.id)))
    }

    /// What it waits for; `child` tells the state of a run started by a step.
    fn look(&self, child: &dyn Fn(&str) -> Option<State>) -> (State, bool) {
        let (mut ai, mut you, mut working, mut any) = (false, false, false, false);
        for s in self.active() {
            any = true;
            match (&s.turn, s.child.as_deref().and_then(child)) {
                (Some(t), _) if t.who == Who::Ai => ai = true,
                (Some(_), _) | (_, Some(State::You)) => you = true,
                (_, Some(State::Ai)) => ai = true,
                _ => working = true,
            }
        }
        let working = working || !any;
        let state = if you {
            State::You
        } else if ai {
            State::Ai
        } else if self.paused {
            State::Paused
        } else {
            State::Running
        };
        (state, working && !self.paused)
    }

    /// Counts the time until now by what has been going on, then looks at what is going on from now.
    pub(crate) fn settle(&mut self, now: u64, was: (State, bool), child: &dyn Fn(&str) -> Option<State>) -> (State, bool) {
        let spent = now.saturating_sub(self.counted);
        self.counted = now;
        if self.ended != 0 {
            return was;
        }
        match was {
            (_, true) => self.work_ms += spent,
            (State::Ai, _) => self.ai_ms += spent,
            _ => self.you_ms += spent,
        }
        let is = self.look(child);
        self.state = is.0;
        is
    }

    pub fn say(&mut self, at: u64, level: &str, text: &str, data: Option<&str>, step: Option<&str>) {
        if self.log.len() >= MOST_LINES {
            self.log.drain(..MOST_LINES / 4);
        }
        self.log.push(Line { at, level: level.into(), text: redact(text), data: data.map(redact), step: step.map(Into::into) });
    }

    /// Everything still open ends with it.
    pub(crate) fn close(&mut self, now: u64, state: State, error: String) {
        self.state = state;
        self.error = redact(&error);
        self.ended = now;
        self.paused = false;
        for s in self.steps.iter_mut().filter(|s| s.state == StepState::Running) {
            // What runs until it is stopped has done its work.
            s.state = if state == State::Done || s.keeps && state == State::Stopped { StepState::Done } else { StepState::Skipped };
            s.turn = None;
            s.ended = now;
        }
    }
}

/// Takes out what may be a secret: keys and passwords as programs usually write them.
pub fn redact(text: &str) -> String {
    const MARKS: [&str; 12] = ["bearer ", "basic ", "password=", "password:", "passwd=", "pwd=", "token=", "token:", "secret=", "api_key=", "apikey=", "access_key="];
    let low = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let rest = &low[i..];
        let at_word = i == 0 || !low.as_bytes()[i - 1].is_ascii_alphanumeric();
        let hide = |from: usize| {
            let skip = text[from..].len() - text[from..].trim_start_matches([' ', '"', '\'']).len();
            let body = &text[from + skip..];
            from + skip + body.find(|c: char| c.is_whitespace() || "\"'&,;)}<".contains(c)).unwrap_or(body.len())
        };
        if let Some(m) = MARKS.iter().find(|m| at_word && rest.starts_with(**m)) {
            let end = hide(i + m.len());
            out.push_str(&text[i..i + m.len()]);
            out.push_str("•••");
            i = end;
        } else if rest.starts_with("://") {
            // https://name:password@host
            let host = &text[i + 3..];
            let end = host.find(|c: char| c == '/' || c.is_whitespace()).unwrap_or(host.len());
            out.push_str("://");
            i += 3;
            if let Some(a) = host[..end].rfind('@') {
                out.push_str("•••");
                i += a;
            }
        } else {
            let c = text[i..].chars().next().unwrap_or(' ');
            out.push(c);
            i += c.len_utf8();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_taken_out() {
        for (from, to) in [
            ("Authorization: Bearer abc.DEF-1 ok", "Authorization: Bearer ••• ok"),
            (r#"{"password": "x y"}"#, r#"{"password": "x y"}"#),
            ("url?token=abc&a=1", "url?token=•••&a=1"),
            ("Password: titok, tovább", "Password:•••, tovább"),
            ("git push https://me:pass@example.com/a", "git push https://•••@example.com/a"),
            ("https://example.com/a@b", "https://example.com/a@b"),
            ("árvíztűrő tükörfúrógép", "árvíztűrő tükörfúrógép"),
        ] {
            assert_eq!(redact(from), to);
        }
    }

    pub fn run() -> Run {
        Run {
            id: "r".into(), script: "a".into(), name: "A".into(), version: 1, by: "you".into(), parent: None, inputs: Value::Null, flow: Value::Null, ai_on_error: false, stepwise: false,
            state: State::Running, paused: false, steps: vec![], log: vec![], result: Value::Null, error: String::new(), started: 0, ended: 0, work_ms: 0, ai_ms: 0, you_ms: 0, counted: 0,
        }
    }
    fn step(id: &str, parent: Option<&str>, who: Option<Who>) -> Step {
        let turn = who.map(|who| Turn { who, why: Why::Turn, text: String::new(), error: String::new(), returns: BTreeMap::new(), can_retry: false, since: 0, by: String::new(), ask: 0 });
        Step { id: id.into(), node: id.into(), name: id.into(), parent: parent.map(Into::into), state: StepState::Running, turn, child: None, secret: false, by: String::new(), keeps: false, tries: 1, error: String::new(), result: Value::Null, started: 0, ended: 0 }
    }

    #[test]
    fn work_and_waiting_are_counted_apart() {
        let mut r = run();
        let none = |_: &str| None;
        let mut was = (State::Running, true);
        was = r.settle(100, was, &none);
        r.steps = vec![step("a", None, None), step("b", None, Some(Who::You))];
        was = r.settle(100, was, &none);
        assert_eq!(was, (State::You, true), "one works, the other waits: it is work, but the user is told");
        r.steps[0].state = StepState::Done;
        was = r.settle(300, was, &none);
        assert_eq!((r.work_ms, was), (300, (State::You, false)));
        r.steps[1].turn.as_mut().unwrap().who = Who::Ai;
        was = r.settle(1300, was, &none);
        r.settle(1350, was, &none);
        assert_eq!((r.work_ms, r.you_ms, r.ai_ms), (300, 1000, 50));
    }

    #[test]
    fn a_turn_inside_a_step_is_waiting() {
        let mut r = run();
        r.steps = vec![step("a", None, None), step("b", Some("a"), Some(Who::Ai))];
        assert_eq!(r.look(&|_| None), (State::Ai, false));
        r.steps = vec![Step { child: Some("x".into()), ..step("a", None, None) }];
        assert_eq!(r.look(&|_| Some(State::You)), (State::You, false), "the other script waits for the user");
        assert_eq!(r.look(&|_| Some(State::Running)), (State::Running, true));
    }
}
