//! The AI programs: what they ask through `perecix-scripts-mcp`, and who may ask. An AI can start only what the user has
//! allowed for that script, and it can never approve anything.

use std::time::Duration;

use scripts_core::engine::Answer;
use scripts_core::library::{Content, Proposal, Standing};
use scripts_core::run::{Run, StepState, Who};
use scripts_core::{inputs, meta::Meta, now};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::settings::Client;
use crate::state::{self, AppState};

const LINES: usize = 25;

/// Whether this program has been let in; the first time, the user is asked.
fn enter(app: &AppHandle, client: &str) -> Result<(), String> {
    let st = app.state::<AppState>();
    let name: String = client.chars().filter(|c| !c.is_control()).take(60).collect::<String>().trim().into();
    // These two are the user in the runs.
    if name.trim().is_empty() || ["you", "hotkey"].contains(&name.trim().to_lowercase().as_str()) {
        return Err("The AI program did not tell its name.".into());
    }
    let (allowed, new) = {
        let mut s = st.settings.lock();
        if !s.mcp {
            return Err("The user has switched off the AI connection in Perecix Scripts.".into());
        }
        let many = s.clients.len() >= 20;
        match s.clients.iter_mut().find(|c| c.name == name) {
            Some(c) => {
                let old = now() - c.last.min(now()) > 60;
                c.last = now();
                (c.allowed, old)
            }
            None if many => return Err("Too many AI programs have asked to be let in. The user has to remove some in Perecix Scripts › Settings › AIs.".into()),
            None => {
                s.clients.push(Client { name: name.clone(), allowed: None, last: now() });
                (None, true)
            }
        }
    };
    if new {
        st.save_settings();
        state::info_changed(app);
    }
    match allowed {
        Some(true) => Ok(()),
        Some(false) => Err(format!("The user does not allow {name} to use Perecix Scripts.")),
        None => Err(format!("The user has not decided yet whether {name} may use Perecix Scripts. Ask them to allow it in Perecix Scripts › Settings › AIs, then try again.")),
    }
}

/// How a run stands, without what belongs to a password.
fn view(r: &Run, client: &str, whole: bool) -> Value {
    let turns: Vec<Value> = r
        .steps
        .iter()
        .filter_map(|s| {
            let t = s.turn.as_ref().filter(|t| t.who == Who::Ai && (t.by.is_empty() || t.by == client))?;
            Some(json!({ "step": s.id, "name": s.name, "task": t.text, "error": t.error, "returns": t.returns, "can_retry": t.can_retry }))
        })
        .collect();
    let you: Vec<&str> = r.steps.iter().filter(|s| s.turn.as_ref().is_some_and(|t| t.who == Who::You)).map(|s| s.name.as_str()).collect();
    let mut v = json!({ "run": r.id, "script": r.script, "name": r.name, "state": r.state, "started_by": r.by, "over": r.state.over() });
    if !turns.is_empty() {
        v["your_turn"] = turns.into();
    }
    if !you.is_empty() {
        v["the_user_is_asked_about"] = json!(you);
    }
    if !r.error.is_empty() {
        v["error"] = r.error.clone().into();
    }
    if whole {
        v["steps"] = r.steps.iter().map(|s| json!({ "name": s.name, "state": s.state, "result": if s.secret || s.state != StepState::Done { Value::Null } else { s.result.clone() } })).collect();
        v["result"] = r.result.clone();
        let hidden = |id: &Option<String>| id.as_ref().is_some_and(|id| r.steps.iter().any(|s| s.id == *id && s.secret));
        let lines: Vec<&str> = r.log.iter().filter(|l| l.level != "event" && !hidden(&l.step)).map(|l| l.text.as_str()).collect();
        v["log"] = json!(lines[lines.len().saturating_sub(LINES)..]);
    }
    v
}

fn call(app: &AppHandle, client: &str, tool: &str, args: &Value) -> Result<Value, String> {
    enter(app, client)?;
    let st = app.state::<AppState>();
    let (e, l) = (&st.engine, &st.engine.library);
    let text = |k: &str| args[k].as_str().unwrap_or_default();
    // What is shown to it is its own turn from then on.
    let show = |r: Run| {
        for s in r.steps.iter().filter(|s| s.turn.as_ref().is_some_and(|t| t.who == Who::Ai && t.by.is_empty())) {
            e.claim(&r.id, &s.id, client);
        }
        view(&r, client, true)
    };
    match tool {
        "list_scripts" => Ok(l
            .scripts()
            .into_iter()
            .filter(|s| s.standing == Standing::Approved && s.error.is_none())
            .map(|s| {
                let missing: Vec<String> = e.needs(&s.meta, &s.id).into_iter().filter(|n| !n.ok).map(|n| n.name).collect();
                let schema = l.approved(&s.id).and_then(|a| inputs::schema(&a.content.schema).ok().flatten());
                json!({ "script": s.id, "name": s.meta.name, "description": s.meta.description, "you_may_start_it": s.prefs.ai_start, "missing_programs": missing, "inputs": schema })
            })
            .collect()),
        "start_run" => {
            let id = text("script");
            if l.script(id).is_none() {
                return Err(format!("There is no such script: {id}"));
            }
            if !l.prefs(id).ai_start {
                return Err("The user has not allowed an AI to start this script. They can allow it on the script's page in Perecix Scripts.".into());
            }
            let run = e.start(id, args["inputs"].clone(), client).map_err(|e| e.to_string())?;
            Ok(json!({ "run": run, "next": "wait_for_run" }))
        }
        "wait_for_run" => {
            let secs = args["seconds"].as_u64().unwrap_or(scripts_mcp::LONGEST).min(scripts_mcp::LONGEST);
            e.wait(text("run"), Duration::from_secs(secs)).map(show).ok_or_else(|| "There is no such run.".into())
        }
        "list_runs" => Ok(e.runs().iter().filter(|r| r.parent.is_none()).take(20).map(|r| view(r, client, false)).collect()),
        "continue_run" => {
            let r = e.run(text("run")).ok_or("There is no such run.")?;
            if let Some(t) = r.steps.iter().find(|s| s.id == text("step")).and_then(|s| s.turn.as_ref()).filter(|t| !t.by.is_empty() && t.by != client) {
                return Err(format!("{} has taken this turn.", t.by));
            }
            let answer = match text("outcome") {
                "done" => Answer::Done(if args["result"].is_object() { args["result"].clone() } else { json!({}) }),
                "retry" => Answer::Retry,
                "cannot" => Answer::GiveUp,
                _ => return Err("outcome is done, retry or cannot".into()),
            };
            e.answer(text("run"), text("step"), client, answer)?;
            Ok(json!({ "next": "wait_for_run" }))
        }
        "cancel_run" => {
            let r = e.run(text("run")).ok_or("There is no such run.")?;
            if r.by != client {
                return Err("You have not started this run, so you can't stop it.".into());
            }
            e.stop(&r.id);
            Ok("Stopped.".into())
        }
        "get_script" => l.content(text("script")).map(|c| json!({ "source": c.source, "schema": c.schema })).ok_or_else(|| "There is no such script.".into()),
        "propose_script" => {
            let content = Content { source: text("source").into(), schema: text("schema").into() };
            if content.source.len() + content.schema.len() > 400_000 {
                return Err("The script is too long.".into());
            }
            Meta::read(text("script"), &content.source)?;
            inputs::schema(&content.schema)?;
            let flow = e.python.describe(&content)?;
            if let Some(m) = flow["error"].as_str() {
                return Err(format!("Line {}: {m}", flow["line"]));
            }
            l.propose(&Proposal { id: format!("p{}", scripts_core::now_ms()), script: text("script").into(), content, by: client.into(), note: text("note").chars().take(1000).collect(), at: now() })?;
            let _ = app.emit("scripts", ());
            Ok("The user can see it now under \u{201c}For approval\u{201d} in Perecix Scripts. It can run after they approve it.".into())
        }
        _ => Err(format!("Unknown tool: {tool}")),
    }
}

/// One question and its answer.
async fn serve(app: AppHandle, one: impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin) {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    let mut both = BufReader::new(one);
    let mut line = String::new();
    // Longer than this is not a call, and one that says nothing does not hold a place.
    let read = tokio::time::timeout(Duration::from_secs(10), (&mut both).take(1_000_000).read_line(&mut line)).await;
    if !matches!(read, Ok(Ok(n)) if n > 0) {
        return;
    }
    let done = tauri::async_runtime::spawn_blocking(move || {
        let m: Value = serde_json::from_str(&line).map_err(|_| "not a call".to_string())?;
        call(&app, m["client"].as_str().unwrap_or_default(), m["tool"].as_str().unwrap_or_default(), &m["args"])
    })
    .await;
    let out = match done {
        Ok(Ok(v)) => json!({ "value": v }),
        Ok(Err(e)) => json!({ "error": e }),
        Err(_) => json!({ "error": "Perecix Scripts had an error." }),
    };
    let one = both.get_mut();
    let _ = one.write_all(format!("{out}\n").as_bytes()).await;
    let _ = one.flush().await;
    // It is read before the line is closed.
    let _ = tokio::time::timeout(Duration::from_secs(5), one.read_u8()).await;
}

#[cfg(unix)]
pub fn listen(app: AppHandle) {
    use std::os::unix::fs::PermissionsExt;

    #[cfg(feature = "drive")]
    let name = std::env::var("PERECIX_SCRIPTS_PIPE").unwrap_or_else(|_| std::env::temp_dir().join(format!("perecix-scripts-trial-{}.sock", std::process::id())).to_string_lossy().into_owned());
    #[cfg(not(feature = "drive"))]
    let name = scripts_mcp::pipe::name();

    tauri::async_runtime::spawn(async move {
        // The app runs in one copy, so what is there was left by one that could not tidy up.
        let _ = std::fs::remove_file(&name);
        let Ok(door) = tokio::net::UnixListener::bind(&name) else { return };
        // Its folder is the user's own already.
        let _ = std::fs::set_permissions(&name, std::fs::Permissions::from_mode(0o600));
        loop {
            match door.accept().await {
                Ok((one, _)) => {
                    tauri::async_runtime::spawn(serve(app.clone(), one));
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
            }
        }
    });
}

#[cfg(windows)]
pub fn listen(app: AppHandle) {
    use tokio::net::windows::named_pipe::{NamedPipeServer, PipeMode, ServerOptions};

    #[cfg(feature = "drive")]
    let name = std::env::var("PERECIX_SCRIPTS_PIPE").unwrap_or_else(|_| format!(r"\\.\pipe\perecix-scripts-trial-{}", std::process::id()));
    #[cfg(not(feature = "drive"))]
    let name = scripts_mcp::pipe::name();

    // The user's programs have fewer rights than we do: they may write here and read the answer, and nothing more.
    let make = move |first: bool| -> std::io::Result<NamedPipeServer> {
        let sid = crate::admin::user_sid();
        // In the trials the app itself has no more rights either, and it has to make the next end of the pipe.
        let user = if cfg!(feature = "drive") { 0x001F_01FF } else { scripts_mcp::pipe::RIGHTS };
        let rights = crate::admin::Rights::new(&format!("D:P(A;;0x{user:x};;;{sid})(A;;GA;;;BA)(A;;GA;;;SY)S:(ML;;NW;;;ME)"))?;
        let mut a = rights.attributes();
        unsafe { ServerOptions::new().pipe_mode(PipeMode::Byte).reject_remote_clients(true).first_pipe_instance(first).create_with_security_attributes_raw(&name, (&raw mut a).cast()) }
    };
    tauri::async_runtime::spawn(async move {
        let Ok(mut pipe) = make(true) else { return };
        loop {
            if pipe.connect().await.is_err() {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            let Ok(next) = make(false) else { return };
            tauri::async_runtime::spawn(serve(app.clone(), std::mem::replace(&mut pipe, next)));
        }
    });
}
