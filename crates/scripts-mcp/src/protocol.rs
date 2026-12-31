//! The Model Context Protocol: the one without a handshake (2026-07-28), and the older ones that begin with `initialize`.

use serde_json::{json, Value};

const NOW: &str = "2026-07-28";
const OLDER: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
const INSTRUCTIONS: &str = "Perecix Scripts runs the user's own scripts on their computer. Some steps of a script may be yours: start it with start_run, then call wait_for_run until it is over, and whenever it is your turn, do the task and call continue_run. You can also write scripts: read script_guide, then propose_script; the user approves every script before it can run.";

/// What passes the calls on: the name of the AI program, the tool, its arguments.
pub trait Backend: Send + Sync {
    fn call(&self, client: &str, tool: &str, args: &Value) -> Result<Value, String>;
}

#[derive(Default)]
pub struct Server {
    /// From the handshake of the older versions.
    client: std::sync::Mutex<String>,
}

fn error(code: i64, message: &str) -> Value {
    json!({ "code": code, "message": message })
}

impl Server {
    /// The answer to one message; `None` if it needs none.
    pub fn answer(&self, m: &Value, backend: &dyn Backend) -> Option<Value> {
        let id = m.get("id").filter(|i| i.is_string() || i.is_number());
        let Some(method) = m["method"].as_str() else {
            // An answer to something we have never asked, or nothing we know.
            return id.filter(|_| m.get("result").is_none() && m.get("error").is_none()).map(|i| json!({ "jsonrpc": "2.0", "id": i, "error": error(-32600, "Invalid request") }));
        };
        let id = id?;
        let body = match self.one(method, &m["params"], backend) {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
            Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": e }),
        };
        Some(body)
    }

    fn one(&self, method: &str, p: &Value, backend: &dyn Backend) -> Result<Value, Value> {
        let me = json!({ "name": "perecix-scripts", "title": "Perecix Scripts", "version": env!("CARGO_PKG_VERSION") });
        if method == "initialize" {
            let asked = p["protocolVersion"].as_str().unwrap_or_default();
            *self.client.lock().unwrap() = p["clientInfo"]["name"].as_str().unwrap_or_default().into();
            let version = if OLDER.contains(&asked) { asked } else { OLDER[0] };
            return Ok(json!({ "protocolVersion": version, "capabilities": { "tools": {} }, "serverInfo": me, "instructions": INSTRUCTIONS }));
        }
        let meta = &p["_meta"];
        let version = meta.get("io.modelcontextprotocol/protocolVersion").and_then(Value::as_str);
        if let Some(v) = version.filter(|v| *v != NOW) {
            let mut e = error(-32022, "Unsupported protocol version");
            e["data"] = json!({ "supported": [NOW], "requested": v });
            return Err(e);
        }
        if version.is_some() && !meta["io.modelcontextprotocol/clientCapabilities"].is_object() {
            return Err(error(-32602, "_meta needs io.modelcontextprotocol/clientCapabilities"));
        }
        let mut r = match method {
            "server/discover" if version.is_none() => return Err(error(-32602, "_meta needs io.modelcontextprotocol/protocolVersion")),
            "server/discover" => json!({ "supportedVersions": [NOW], "capabilities": { "tools": {} }, "instructions": INSTRUCTIONS, "ttlMs": 3_600_000, "cacheScope": "public" }),
            "ping" if version.is_none() => json!({}),
            "tools/list" => json!({ "tools": crate::tools(), "ttlMs": 3_600_000, "cacheScope": "public" }),
            "tools/call" => {
                let name = p["name"].as_str().unwrap_or_default();
                if !crate::tools().as_array().is_some_and(|t| t.iter().any(|t| t["name"] == name)) {
                    return Err(error(-32602, &format!("Unknown tool: {name}")));
                }
                let client = meta["io.modelcontextprotocol/clientInfo"]["name"].as_str().map(String::from).unwrap_or_else(|| self.client.lock().unwrap().clone());
                let done = if name == "script_guide" { Ok(crate::GUIDE.into()) } else { backend.call(&client, name, p.get("arguments").unwrap_or(&json!({}))) };
                let failed = done.is_err();
                let text = match done {
                    Ok(Value::String(s)) | Err(s) => s,
                    Ok(v) => serde_json::to_string_pretty(&v).unwrap_or_default(),
                };
                json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
            }
            _ => return Err(error(-32601, &format!("Method not found: {method}"))),
        };
        if version.is_some() {
            r["resultType"] = "complete".into();
            r["_meta"] = json!({ "io.modelcontextprotocol/serverInfo": me });
        }
        Ok(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Echo;
    impl Backend for Echo {
        fn call(&self, client: &str, tool: &str, args: &Value) -> Result<Value, String> {
            if tool == "cancel_run" { Err("no".into()) } else { Ok(json!([client, tool, args])) }
        }
    }
    fn ask(s: &Server, method: &str, params: Value) -> Value {
        s.answer(&json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }), &Echo).unwrap()
    }
    fn meta(version: &str) -> Value {
        json!({ "io.modelcontextprotocol/protocolVersion": version, "io.modelcontextprotocol/clientInfo": { "name": "New", "version": "1" }, "io.modelcontextprotocol/clientCapabilities": {} })
    }

    #[test]
    fn the_older_protocol() {
        let s = Server::default();
        let r = ask(&s, "initialize", json!({ "protocolVersion": "2025-06-18", "clientInfo": { "name": "Old", "version": "1" }, "capabilities": {} }));
        assert_eq!((&r["result"]["protocolVersion"], &r["result"]["capabilities"]), (&json!("2025-06-18"), &json!({ "tools": {} })));
        assert!(s.answer(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), &Echo).is_none());
        assert_eq!(ask(&s, "ping", json!({}))["result"], json!({}));
        let r = ask(&s, "tools/call", json!({ "name": "start_run", "arguments": { "script": "a" } }));
        let text: Value = serde_json::from_str(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!((text, r["result"].get("resultType")), (json!(["Old", "start_run", { "script": "a" }]), None));
        assert_eq!(ask(&s, "initialize", json!({ "protocolVersion": "1999-01-01" }))["result"]["protocolVersion"], OLDER[0]);
    }

    #[test]
    fn the_present_one() {
        let s = Server::default();
        let r = ask(&s, "server/discover", json!({ "_meta": meta(NOW) }));
        assert_eq!((&r["result"]["resultType"], &r["result"]["supportedVersions"]), (&json!("complete"), &json!([NOW])));
        assert_eq!(ask(&s, "server/discover", json!({ "_meta": meta("1900-01-01") }))["error"]["code"], -32022);
        assert_eq!(ask(&s, "tools/list", json!({ "_meta": { "io.modelcontextprotocol/protocolVersion": NOW } }))["error"]["code"], -32602);
        let r = ask(&s, "tools/list", json!({ "_meta": meta(NOW) }));
        assert!(r["result"]["tools"].as_array().unwrap().len() == 9 && r["result"]["ttlMs"].is_number());
        let r = ask(&s, "tools/call", json!({ "_meta": meta(NOW), "name": "list_runs" }));
        assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("New"));
        assert_eq!(ask(&s, "tools/call", json!({ "_meta": meta(NOW), "name": "cancel_run" }))["result"]["isError"], true);
        assert!(ask(&s, "tools/call", json!({ "_meta": meta(NOW), "name": "script_guide" }))["result"]["content"][0]["text"].as_str().unwrap().contains("step("));
    }

    #[test]
    fn what_is_not_known() {
        let s = Server::default();
        assert_eq!(ask(&s, "resources/list", json!({}))["error"]["code"], -32601);
        assert_eq!(ask(&s, "tools/call", json!({ "name": "format_disk" }))["error"]["code"], -32602);
        assert_eq!(s.answer(&json!({ "id": 3 }), &Echo).unwrap()["error"]["code"], -32600);
        assert!(s.answer(&json!({ "id": 3, "result": {} }), &Echo).is_none());
    }
}
