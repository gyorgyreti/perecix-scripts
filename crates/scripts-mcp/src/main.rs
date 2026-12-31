//! Started by the AI program. It has no rights of its own, and does nothing but pass the calls on to the running app.

use std::collections::HashSet;
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};

use scripts_mcp::pipe;
use scripts_mcp::protocol::{Backend, Server};
use serde_json::{json, Value};

struct App(String);

impl Backend for App {
    fn call(&self, client: &str, tool: &str, args: &Value) -> Result<Value, String> {
        pipe::call(&self.0, client, tool, args)
    }
}

fn say(v: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}").and_then(|()| out.flush());
}

fn main() {
    // The other name is for the trials.
    let app = Arc::new(App(std::env::var("PERECIX_SCRIPTS_PIPE").unwrap_or_else(|_| pipe::name())));
    let server = Arc::new(Server::default());
    let cancelled: Arc<Mutex<HashSet<String>>> = Arc::default();
    let mut going = Vec::new();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(m) = serde_json::from_str::<Value>(&line) else {
            say(&json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "Parse error" } }));
            continue;
        };
        match m["method"].as_str() {
            Some("notifications/cancelled") => {
                cancelled.lock().unwrap().insert(m["params"]["requestId"].to_string());
            }
            // One may wait for a run while the others are answered.
            Some("tools/call") => {
                let (app, server, cancelled) = (app.clone(), server.clone(), cancelled.clone());
                going.retain(|t: &std::thread::JoinHandle<()>| !t.is_finished());
                going.push(std::thread::spawn(move || {
                    let r = server.answer(&m, &*app);
                    if !cancelled.lock().unwrap().remove(&m["id"].to_string()) {
                        r.iter().for_each(say);
                    }
                }));
            }
            _ => server.answer(&m, &*app).iter().for_each(say),
        }
    }
}
