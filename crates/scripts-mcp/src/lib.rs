//! What an AI program sees of Perecix Scripts. The program started by the AI (`main.rs`) speaks the protocol, and passes
//! every call on to the running app, which decides about it.

pub mod pipe;
pub mod protocol;

use serde_json::{json, Value};

/// How a script is written, for the AI that writes one.
pub const GUIDE: &str = include_str!("guide.md");

/// The longest that one call waits, in seconds: AI programs give up on a call after a while.
pub const LONGEST: u64 = 50;

pub fn tools() -> Value {
    let run = json!({ "type": "string", "description": "The id of the run" });
    let tool = |name: &str, title: &str, text: &str, props: Value, required: &[&str], changes: bool| {
        json!({
            "name": name, "title": title, "description": text,
            "inputSchema": { "type": "object", "properties": props, "required": required, "additionalProperties": false },
            "annotations": { "readOnlyHint": !changes, "destructiveHint": changes, "openWorldHint": changes },
        })
    };
    json!([
        tool("list_scripts", "List the scripts", "The user's approved scripts, with the JSON Schema of their inputs, and whether you may start them.", json!({}), &[], false),
        tool("start_run", "Start a script", "Starts a script the user has allowed you to start. It answers at once with the id of the run; then call wait_for_run.",
            json!({ "script": { "type": "string" }, "inputs": { "type": "object", "description": "By the script's own schema (list_scripts)" } }), &["script"], true),
        tool("wait_for_run", "Wait for a run", &format!("Waits until it is your turn or the script is over, for at most {LONGEST} seconds, then tells how it stands. Call it again while the run is neither over nor waiting for you. When it is your turn (your_turn), do what is asked there, then call continue_run."),
            json!({ "run": run, "seconds": { "type": "integer", "minimum": 0, "maximum": LONGEST } }), &["run"], false),
        tool("list_runs", "List the runs", "The scripts that run now, and the last ones that have ended.", json!({}), &[], false),
        tool("continue_run", "End your turn", "Tells that your turn in a run is over, and the script goes on. done: you have done the task, and give back every value it asks for. retry: the script should try its failed step again. cannot: it can't be done, the run fails. Never say done if it is not.",
            json!({ "run": run, "step": { "type": "string", "description": "From your_turn" }, "outcome": { "enum": ["done", "retry", "cannot"] }, "result": { "type": "object", "description": "The values named in your_turn.returns" } }), &["run", "step", "outcome"], true),
        tool("cancel_run", "Stop a run", "Stops a run that you have started.", json!({ "run": run }), &["run"], true),
        tool("script_guide", "How to write a script", "The guide to writing a script. Read it before propose_script.", json!({}), &[], false),
        tool("get_script", "Read a script", "The source and the schema of a script, to propose a change of it.", json!({ "script": { "type": "string" } }), &["script"], false),
        tool("propose_script", "Propose a script", "Puts a new script, or a change of one, before the user. It can run only after they have read and approved it in Perecix Scripts.",
            json!({
                "script": { "type": "string", "pattern": "^[a-z0-9_][a-z0-9_-]{0,59}$", "description": "The id of the script: a new one, or the one to be changed" },
                "source": { "type": "string", "description": "The whole Python source" },
                "schema": { "type": "string", "description": "The JSON Schema of its inputs, if it asks for any" },
                "note": { "type": "string", "description": "What it does or what has changed, in one or two sentences, in the user's language" },
            }), &["script", "source", "note"], true),
    ])
}
