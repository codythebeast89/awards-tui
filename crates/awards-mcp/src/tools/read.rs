//! Read-only tools: never write to the sheet, never require credentials
//! (except `auth_status`, which only reports whether credentials exist).

use awards_core::{
    check_assist as core_check_assist, collect_sheet_audit, extract_paste_fields,
    flatten_audit_findings, format_audit_report, get_awards_for_username, group_awards,
    match_catalog_entries, AuditFinding, CATEGORY_LABELS,
};
use awards_sheets::{
    auth_status as sheets_auth_status, build_awards_data, credentials_path, project_root,
    service_account_path, token_path,
};
use serde_json::{json, Value};

use super::args::{optional_str, optional_u64, required_str};
use super::ToolCallResult;
use crate::timefmt;

pub fn lookup_awards(args: &Value) -> ToolCallResult {
    let username = match required_str(args, "username") {
        Ok(u) => u,
        Err(e) => return ToolCallResult::error(e),
    };
    let data = match build_awards_data(None) {
        Ok(d) => d,
        Err(e) => return ToolCallResult::error(format!("Could not fetch the sheet: {e}")),
    };
    let awards = get_awards_for_username(&data.index, &username);
    if awards.is_empty() {
        return ToolCallResult::ok_json(&json!({
            "username": username,
            "total": 0,
            "categories": {},
        }));
    }
    let grouped = group_awards(&awards);
    let mut categories = serde_json::Map::new();
    for (_, label) in CATEGORY_LABELS {
        categories.insert(
            (*label).to_string(),
            json!(grouped.get(*label).cloned().unwrap_or_default()),
        );
    }
    ToolCallResult::ok_json(&json!({
        "username": username,
        "total": awards.len(),
        "categories": categories,
    }))
}

const CATALOG_CAP: usize = 50;

pub fn search_award_catalog(args: &Value) -> ToolCallResult {
    let query = optional_str(args, "query").unwrap_or_default();
    let data = match build_awards_data(None) {
        Ok(d) => d,
        Err(e) => return ToolCallResult::error(format!("Could not fetch the sheet: {e}")),
    };
    let matches = match_catalog_entries(&data.catalog, &query);
    let total = matches.len();
    let entries: Vec<Value> = matches
        .iter()
        .take(CATALOG_CAP)
        .map(|d| json!({ "category": d.category, "base_name": d.base_name, "sheet": d.sheet, "col": d.col }))
        .collect();
    ToolCallResult::ok_json(&json!({
        "query": query,
        "total_matches": total,
        "shown": entries.len(),
        "truncated": total > CATALOG_CAP,
        "entries": entries,
    }))
}

pub fn check_assist(args: &Value) -> ToolCallResult {
    let username = match required_str(args, "username") {
        Ok(u) => u,
        Err(e) => return ToolCallResult::error(e),
    };
    let query = match required_str(args, "query") {
        Ok(q) => q,
        Err(e) => return ToolCallResult::error(e),
    };
    let data = match build_awards_data(None) {
        Ok(d) => d,
        Err(e) => return ToolCallResult::error(format!("Could not fetch the sheet: {e}")),
    };
    let awards = get_awards_for_username(&data.index, &username);
    let verdict = core_check_assist(&username, &awards, &query);
    ToolCallResult::ok(verdict.format_report(&username))
}

pub fn audit_report(_args: &Value) -> ToolCallResult {
    let data = match build_awards_data(None) {
        Ok(d) => d,
        Err(e) => return ToolCallResult::error(format!("Could not fetch the sheet: {e}")),
    };
    let report = collect_sheet_audit(&data);
    let generated = timefmt::now_display();
    let body = format_audit_report(&report, &generated);

    let stamp = timefmt::now_file_stamp();
    let dest = project_root()
        .join("audits")
        .join(format!("audit-{stamp}.txt"));
    if let Some(parent) = dest.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            return ToolCallResult::error(format!("Could not create {}: {e}", parent.display()));
        }
    }
    if let Err(e) = std::fs::write(&dest, &body) {
        return ToolCallResult::error(format!("Could not write {}: {e}", dest.display()));
    }

    let identical = report
        .duplicate_groups
        .iter()
        .filter(|g| g.kind == "identical")
        .count();
    let conflict = report
        .duplicate_groups
        .iter()
        .filter(|g| g.kind == "conflict")
        .count();

    ToolCallResult::ok(format!(
        "Wrote {}\n{} columns · {} cells · {} identical copies · {} conflicting · {} similar · {} malformed\n\n{body}",
        dest.display(),
        report.columns,
        report.cells,
        identical,
        conflict,
        report.similar_pairs.len(),
        report.malformed.len(),
    ))
}

fn finding_to_json(finding: &AuditFinding) -> Value {
    match finding {
        AuditFinding::SimilarUsernames {
            a,
            b,
            sheet,
            col,
            base_name,
        } => json!({
            "kind": "similar_usernames",
            "a": a, "b": b, "sheet": sheet, "col": col, "base_name": base_name,
        }),
        AuditFinding::UnparseableCell {
            sheet,
            col,
            base_name,
            row,
            cell,
        } => json!({
            "kind": "unparseable_cell",
            "sheet": sheet, "col": col, "base_name": base_name, "row": row, "cell": cell,
        }),
        // DuplicateRow / MalformedCell already map onto an `Award` (`Serialize`-derived) via
        // the same helper the TUI's audit browser uses to jump straight into a fix.
        other => match other.to_award() {
            Some(award) => {
                let mut v = serde_json::to_value(&award).unwrap_or(Value::Null);
                if let Value::Object(map) = &mut v {
                    let kind = match other {
                        AuditFinding::DuplicateRow { .. } => "duplicate_row",
                        AuditFinding::MalformedCell { .. } => "malformed_cell",
                        _ => "unknown",
                    };
                    map.insert("kind".to_string(), json!(kind));
                }
                v
            }
            None => json!({ "kind": "unknown" }),
        },
    }
}

pub fn list_audit_findings(args: &Value) -> ToolCallResult {
    let username_filter = optional_str(args, "username").map(|s| s.to_ascii_lowercase());
    let limit = optional_u64(args, "limit", 50) as usize;

    let data = match build_awards_data(None) {
        Ok(d) => d,
        Err(e) => return ToolCallResult::error(format!("Could not fetch the sheet: {e}")),
    };
    let report = collect_sheet_audit(&data);
    let all = flatten_audit_findings(&report);

    let mut out = Vec::new();
    for finding in &all {
        if let Some(filter) = &username_filter {
            let user_matches = awards_core::finding_username(finding)
                .map(|u| u.to_ascii_lowercase() == *filter)
                .unwrap_or(false);
            let also_b_matches = matches!(finding, AuditFinding::SimilarUsernames { b, .. } if b.to_ascii_lowercase() == *filter);
            if !user_matches && !also_b_matches {
                continue;
            }
        }
        out.push(finding_to_json(finding));
        if out.len() >= limit {
            break;
        }
    }

    ToolCallResult::ok_json(&json!({
        "total_findings": all.len(),
        "shown": out.len(),
        "findings": out,
    }))
}

pub fn parse_discord_paste(args: &Value) -> ToolCallResult {
    let text = match required_str(args, "text") {
        Ok(t) => t,
        Err(e) => return ToolCallResult::error(e),
    };
    let extracted = extract_paste_fields(&text);

    let mut catalog_matches: Vec<Value> = Vec::new();
    if let Some(award_text) = &extracted.award_text {
        let data = match build_awards_data(None) {
            Ok(d) => d,
            Err(e) => return ToolCallResult::error(format!("Could not fetch the sheet: {e}")),
        };
        let matches = match_catalog_entries(&data.catalog, award_text);
        catalog_matches = matches
            .iter()
            .take(20)
            .map(|d| json!({ "category": d.category, "base_name": d.base_name }))
            .collect();
    }

    ToolCallResult::ok_json(&json!({
        "username": extracted.username,
        "award_text": extracted.award_text,
        "catalog_matches": catalog_matches,
        "note": "This never fetches or verifies whatever the text names as proof. Pick a specific catalog entry, then call add_award with that exact award name.",
    }))
}

pub fn auth_status(_args: &Value) -> ToolCallResult {
    let status = sheets_auth_status();
    ToolCallResult::ok_json(&json!({
        "status": status,
        "can_write": matches!(status, "service_account" | "oauth_token"),
        "data_root": project_root().display().to_string(),
        "oauth_client": credentials_path().map(|p| p.display().to_string()),
        "service_account": service_account_path().map(|p| p.display().to_string()),
        "token_present": token_path().is_file(),
        "note": "This server never performs an interactive login. If status is \"missing\" or \"oauth_needs_login\", a human must run `awards-tui --login` first.",
    }))
}
