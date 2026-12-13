//! MCP server for the FORSCOM Decorations Database: exposes the same
//! lookups and edits as `awards-tui`'s CLI, over stdio, for an AI agent.
//!
//! No async runtime — a synchronous JSON-RPC-over-stdio loop, consistent
//! with the rest of the workspace (which has no tokio dependency anywhere).
//! Credentials are resolved exactly as the CLI/TUI do (`AWARDS_ROOT` → cwd →
//! `~/.config/awards-tui/`); this server never performs an interactive login
//! — a human must run `awards-tui --login` first if write tools are needed.

mod rpc;
mod timefmt;
mod tools;

use rpc::Outcome;
use serde_json::{json, Value};

const PROTOCOL_VERSION_FALLBACK: &str = "2025-06-18";

fn handle_initialize(params: &Value) -> Outcome {
    let protocol_version = params
        .get("protocolVersion")
        .and_then(|v| v.as_str())
        .unwrap_or(PROTOCOL_VERSION_FALLBACK);
    Outcome::Result(json!({
        "protocolVersion": protocol_version,
        "capabilities": { "tools": {} },
        "serverInfo": {
            "name": "awards-mcp",
            "version": env!("CARGO_PKG_VERSION"),
        },
        "instructions": "Look up, add, edit, delete, and rename FORSCOM Decorations Database awards, and run Clerk Assist checks/grants and audits. Every write tool requires confirm=true or it only returns a dry-run preview. Call auth_status first if a write tool reports it isn't authenticated.",
    }))
}

fn handle_tools_list() -> Outcome {
    let tools: Vec<Value> = tools::list()
        .into_iter()
        .map(|spec| {
            json!({
                "name": spec.name,
                "description": spec.description,
                "inputSchema": spec.input_schema,
            })
        })
        .collect();
    Outcome::Result(json!({ "tools": tools }))
}

fn handle_tools_call(params: &Value) -> Outcome {
    let Some(name) = params.get("name").and_then(|v| v.as_str()) else {
        return Outcome::Error {
            code: rpc::INVALID_PARAMS,
            message: "\"tools/call\" requires a \"name\" string".to_string(),
        };
    };
    let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
    let result = tools::call_tool(name, &arguments);
    Outcome::Result(json!({
        "content": [ { "type": "text", "text": result.text } ],
        "isError": result.is_error,
    }))
}

fn dispatch(method: &str, params: Value) -> Outcome {
    match method {
        "initialize" => handle_initialize(&params),
        "notifications/initialized" => Outcome::None,
        "ping" => Outcome::Result(json!({})),
        "tools/list" => handle_tools_list(),
        "tools/call" => handle_tools_call(&params),
        other if other.starts_with("notifications/") => Outcome::None,
        other => Outcome::Error {
            code: rpc::METHOD_NOT_FOUND,
            message: format!("Method not found: {other}"),
        },
    }
}

fn main() -> std::io::Result<()> {
    rpc::run_stdio_loop(dispatch)
}
