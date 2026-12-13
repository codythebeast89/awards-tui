//! Minimal JSON-RPC 2.0 framing for the MCP stdio transport: one JSON object
//! per line on stdin, one JSON object per line on stdout. No async runtime —
//! this mirrors the rest of the workspace, which is synchronous throughout.

use serde_json::{json, Value};
use std::io::{self, BufRead, Write};

/// What a method handler produced.
pub enum Outcome {
    /// A successful JSON-RPC result.
    Result(Value),
    /// A JSON-RPC protocol-level error (bad method, bad params shape — not a
    /// tool's own business-logic failure, which is reported via `tools/call`'s
    /// `isError` instead; see `tools::call_tool`).
    Error { code: i64, message: String },
    /// Nothing to send back (valid for notifications only).
    None,
}

pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const PARSE_ERROR: i64 = -32700;

/// Reads newline-delimited JSON-RPC messages from stdin until EOF, dispatching
/// each to `handle`, and writes any resulting response to stdout. `handle`
/// receives the method name and its `params` (defaulting to `Value::Null`
/// when absent) and returns an [`Outcome`].
pub fn run_stdio_loop(mut handle: impl FnMut(&str, Value) -> Outcome) -> io::Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let parsed: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(err) => {
                // No id is knowable for an unparsable line — JSON-RPC 2.0 calls for
                // a null id on a parse-error response rather than silently dropping it.
                let response = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": PARSE_ERROR, "message": format!("Parse error: {err}") },
                });
                writeln!(stdout, "{response}")?;
                stdout.flush()?;
                continue;
            }
        };

        let id = parsed.get("id").cloned();
        let Some(method) = parsed.get("method").and_then(|m| m.as_str()) else {
            eprintln!("awards-mcp: dropping message with no \"method\": {trimmed}");
            continue;
        };
        let params = parsed.get("params").cloned().unwrap_or(Value::Null);

        let outcome = handle(method, params);

        // A request has an "id"; a notification does not and never gets a reply
        // (even an unrecognized one — that's standard JSON-RPC 2.0 behavior).
        let Some(id) = id else {
            continue;
        };

        let response = match outcome {
            Outcome::Result(result) => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": result,
            }),
            Outcome::Error { code, message } => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": code, "message": message },
            }),
            Outcome::None => continue,
        };

        writeln!(stdout, "{response}")?;
        stdout.flush()?;
    }
    Ok(())
}
