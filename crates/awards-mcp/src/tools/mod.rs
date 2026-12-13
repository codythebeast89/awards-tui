//! Tool registry and dispatch for `tools/list` / `tools/call`.

mod args;
mod read;
mod write;

use serde_json::{json, Value};

pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub input_schema: Value,
}

/// A tool's own result — distinct from a JSON-RPC protocol error. A business
/// failure (ambiguous match, stale cell, not authenticated, …) is still a
/// normal `tools/call` *result* with `is_error: true`, per MCP convention, so
/// the calling agent sees it as tool output it can reason about and retry
/// differently, not a transport-level failure.
pub struct ToolCallResult {
    pub is_error: bool,
    pub text: String,
}

impl ToolCallResult {
    pub fn ok(text: impl Into<String>) -> Self {
        Self {
            is_error: false,
            text: text.into(),
        }
    }

    pub fn ok_json(value: &Value) -> Self {
        Self::ok(serde_json::to_string_pretty(value).unwrap_or_else(|e| e.to_string()))
    }

    pub fn error(text: impl Into<String>) -> Self {
        Self {
            is_error: true,
            text: text.into(),
        }
    }
}

fn string_prop(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn confirm_prop() -> Value {
    json!({
        "type": "boolean",
        "description": "Must be true to actually write to the sheet. Omitted or false returns a dry-run preview of what would happen, with nothing written.",
        "default": false
    })
}

pub fn list() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "lookup_awards",
            description: "Look up every award (badges, ribbons, foreign awards) a Roblox username currently holds on the live Decorations Database. Read-only, no credentials required.",
            input_schema: json!({
                "type": "object",
                "properties": { "username": string_prop("Roblox username, with or without a leading @.") },
                "required": ["username"]
            }),
        },
        ToolSpec {
            name: "search_award_catalog",
            description: "Search the award catalog (every badge/ribbon/foreign-award column on the sheet) by name or category substring. Use this before add_award to find the exact catalog entry. Read-only.",
            input_schema: json!({
                "type": "object",
                "properties": { "query": string_prop("Substring to match against award names or category labels (Badges / Ribbons / Foreign Awards). Empty matches everything (capped at 50 results).") },
                "required": []
            }),
        },
        ToolSpec {
            name: "check_assist",
            description: "Clerk Assist, read-only: for MCAB/MCIB/MCMB, checks eligibility for the master combat badge upgrade (does not grant it — use grant_assist for that). For any other award abbreviation or name fragment (e.g. CIB, CAB, CMB, CSIB, \"ranger\"), reports whether the user already holds a matching award, for logging deployment awards without hunting through their full list.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "username": string_prop("Roblox username, with or without a leading @."),
                    "query": string_prop("MCAB / MCIB / MCMB, or any other award abbreviation or name fragment.")
                },
                "required": ["username", "query"]
            }),
        },
        ToolSpec {
            name: "audit_report",
            description: "Run a read-only, database-wide scan for duplicate/conflicting award rows, similar (likely-typo) usernames, and malformed cells. Writes the same timestamped report to audits/ that `awards-tui --audit` does, and returns the full text plus summary counts.",
            input_schema: json!({ "type": "object", "properties": {}, "required": [] }),
        },
        ToolSpec {
            name: "list_audit_findings",
            description: "Like audit_report, but returns individually addressable findings as structured JSON (sheet/column/row/cell) instead of a text report, so a finding can be fed straight into edit_award or delete_award. Read-only.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "username": string_prop("Only return findings involving this username (optional)."),
                    "limit": { "type": "integer", "description": "Maximum findings to return (default 50).", "default": 50 }
                },
                "required": []
            }),
        },
        ToolSpec {
            name: "parse_discord_paste",
            description: "Extract a username and an award-text guess from a raw forwarded Discord request (e.g. lines like 'ROBLOX Username: ...' / 'Badge Requested: ...'), and list catalog entries that could match the award text. Does not fetch, open, or verify whatever the text names as proof — purely text extraction. Read-only.",
            input_schema: json!({
                "type": "object",
                "properties": { "text": string_prop("The raw pasted Discord message text.") },
                "required": ["text"]
            }),
        },
        ToolSpec {
            name: "auth_status",
            description: "Report whether this server can currently write to the sheet (OAuth token / service account present and valid), and the credential file paths in use. Never returns credential contents.",
            input_schema: json!({ "type": "object", "properties": {}, "required": [] }),
        },
        ToolSpec {
            name: "add_award",
            description: "Add an award cell for a user. Matches `award` against the catalog by substring; fails if that's ambiguous or empty. Requires confirm=true to actually write — otherwise returns a dry-run preview.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "username": string_prop("Roblox username, with or without a leading @."),
                    "award": string_prop("Award name or a distinctive substring of it (e.g. \"Army Service\")."),
                    "suffix": string_prop("Optional cell suffix, e.g. \"x2\" or \"- Senior\". Defaults to none."),
                    "confirm": confirm_prop()
                },
                "required": ["username", "award"]
            }),
        },
        ToolSpec {
            name: "edit_award",
            description: "Rewrite the cell value of an award the user already has (matched by award name/substring). Requires confirm=true to actually write — otherwise returns a dry-run preview.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "username": string_prop("Roblox username, with or without a leading @."),
                    "award": string_prop("Award name or distinctive substring, matched against the user's current awards."),
                    "new_cell": string_prop("The full new cell value, e.g. \"SomeUser x2\" or \"SomeUser - Senior\"."),
                    "confirm": confirm_prop()
                },
                "required": ["username", "award", "new_cell"]
            }),
        },
        ToolSpec {
            name: "delete_award",
            description: "Delete an award cell the user holds (matched by award name/substring); the column shifts up so no blank hole is left. Requires confirm=true to actually write — otherwise returns a dry-run preview.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "username": string_prop("Roblox username, with or without a leading @."),
                    "award": string_prop("Award name or distinctive substring, matched against the user's current awards."),
                    "confirm": confirm_prop()
                },
                "required": ["username", "award"]
            }),
        },
        ToolSpec {
            name: "rename_user",
            description: "Rewrite every sheet cell owned by old_username to new_username, preserving suffixes (x2, - Senior, …). new_username must be a bare Roblox username with no existing overlap on the same columns. Requires confirm=true to actually write — otherwise returns a dry-run preview (cell count only).",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "old_username": string_prop("Current Roblox username, with or without a leading @."),
                    "new_username": string_prop("New bare Roblox username (letters, digits, underscore only, no @)."),
                    "confirm": confirm_prop()
                },
                "required": ["old_username", "new_username"]
            }),
        },
        ToolSpec {
            name: "grant_assist",
            description: "Clerk Assist grant: if the user is eligible for the master combat badge upgrade (MCAB/MCIB/MCMB), write the upgrade. If not eligible, or already granted, nothing is written regardless of confirm. Requires confirm=true to actually write an eligible grant — otherwise returns a dry-run preview of the eligibility verdict.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "username": string_prop("Roblox username, with or without a leading @."),
                    "award": string_prop("MCAB, MCIB, or MCMB."),
                    "confirm": confirm_prop()
                },
                "required": ["username", "award"]
            }),
        },
    ]
}

pub fn call_tool(name: &str, arguments: &Value) -> ToolCallResult {
    match name {
        "lookup_awards" => read::lookup_awards(arguments),
        "search_award_catalog" => read::search_award_catalog(arguments),
        "check_assist" => read::check_assist(arguments),
        "audit_report" => read::audit_report(arguments),
        "list_audit_findings" => read::list_audit_findings(arguments),
        "parse_discord_paste" => read::parse_discord_paste(arguments),
        "auth_status" => read::auth_status(arguments),
        "add_award" => write::add_award(arguments),
        "edit_award" => write::edit_award(arguments),
        "delete_award" => write::delete_award(arguments),
        "rename_user" => write::rename_user(arguments),
        "grant_assist" => write::grant_assist(arguments),
        other => ToolCallResult::error(format!("Unknown tool \"{other}\"")),
    }
}
