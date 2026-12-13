//! Write tools: every one requires `confirm: true` to actually touch the live
//! sheet. Without it, each returns a dry-run preview describing exactly what
//! would happen and changes nothing — mirroring the TUI's typed-confirmation
//! safety net (`type delete to confirm`) for an agent that can't be prompted
//! the same way. Every Sheets API call passes `interactive_auth = false`:
//! this server never opens a browser: if no usable credential is on disk,
//! the write fails immediately with a message telling a human to run
//! `awards-tui --login` first.

use awards_core::{
    check_assist as core_check_assist, find_grant_target, get_awards_for_username,
    parse_bare_username, AssistVerdict, Award, GrantPlan,
};
use awards_sheets::{
    add_award_to_user, build_awards_data, remove_award, rename_username, update_award_cell,
};
use serde_json::Value;

use super::args::{optional_bool, optional_str, required_str};
use super::ToolCallResult;

fn find_user_award<'a>(awards: &'a [Award], award_query: &str) -> Result<&'a Award, String> {
    let q = award_query.to_ascii_lowercase();
    let matches: Vec<_> = awards
        .iter()
        .filter(|a| {
            a.name.to_ascii_lowercase().contains(&q)
                || a.base_name.to_ascii_lowercase().contains(&q)
        })
        .collect();
    if matches.is_empty() {
        return Err(format!("No owned award matched {award_query:?}"));
    }
    if matches.len() > 1 {
        let list: Vec<String> = matches
            .iter()
            .take(20)
            .map(|a| format!("{} · {}{} · {:?}", a.name, a.col, a.row, a.cell))
            .collect();
        return Err(format!(
            "Ambiguous ({} matches). Be more specific:\n{}",
            matches.len(),
            list.join("\n")
        ));
    }
    Ok(matches[0])
}

pub fn add_award(args: &Value) -> ToolCallResult {
    let username = match required_str(args, "username") {
        Ok(u) => u,
        Err(e) => return ToolCallResult::error(e),
    };
    let award_query = match required_str(args, "award") {
        Ok(a) => a,
        Err(e) => return ToolCallResult::error(e),
    };
    let suffix = optional_str(args, "suffix").unwrap_or_default();
    let confirm = optional_bool(args, "confirm", false);

    let data = match build_awards_data(None) {
        Ok(d) => d,
        Err(e) => return ToolCallResult::error(format!("Could not fetch the sheet: {e}")),
    };
    let q = award_query.to_ascii_lowercase();
    let matches: Vec<_> = data
        .catalog
        .iter()
        .filter(|d| d.base_name.to_ascii_lowercase().contains(&q))
        .collect();
    if matches.is_empty() {
        return ToolCallResult::error(format!("No award matched {award_query:?}"));
    }
    if matches.len() > 1 {
        let list: Vec<String> = matches
            .iter()
            .take(20)
            .map(|d| format!("[{}] {}", d.category, d.base_name))
            .collect();
        return ToolCallResult::error(format!(
            "Ambiguous ({} matches). Be more specific:\n{}",
            matches.len(),
            list.join("\n")
        ));
    }
    let award_def = matches[0];

    if !confirm {
        let suffix_part = if suffix.is_empty() {
            String::new()
        } else {
            format!(" {suffix}")
        };
        return ToolCallResult::ok(format!(
            "DRY RUN — would add {} ({}) for @{username}{suffix_part}. Call again with confirm=true to write.",
            award_def.base_name, award_def.category
        ));
    }

    let result = add_award_to_user(&username, award_def, &suffix, false);
    if result.ok {
        ToolCallResult::ok(result.message)
    } else {
        ToolCallResult::error(result.message)
    }
}

pub fn edit_award(args: &Value) -> ToolCallResult {
    let username = match required_str(args, "username") {
        Ok(u) => u,
        Err(e) => return ToolCallResult::error(e),
    };
    let award_query = match required_str(args, "award") {
        Ok(a) => a,
        Err(e) => return ToolCallResult::error(e),
    };
    let new_cell = match required_str(args, "new_cell") {
        Ok(c) => c,
        Err(e) => return ToolCallResult::error(e),
    };
    let confirm = optional_bool(args, "confirm", false);

    let data = match build_awards_data(None) {
        Ok(d) => d,
        Err(e) => return ToolCallResult::error(format!("Could not fetch the sheet: {e}")),
    };
    let awards = get_awards_for_username(&data.index, &username);
    let award = match find_user_award(&awards, &award_query) {
        Ok(a) => a.clone(),
        Err(msg) => return ToolCallResult::error(msg),
    };

    if !confirm {
        return ToolCallResult::ok(format!(
            "DRY RUN — would change {}{} ({}) for @{username} from {:?} to {new_cell:?}. Call again with confirm=true to write.",
            award.col, award.row, award.name, award.cell
        ));
    }

    let result = update_award_cell(&award, &new_cell, false);
    if result.ok {
        ToolCallResult::ok(result.message)
    } else {
        ToolCallResult::error(result.message)
    }
}

pub fn delete_award(args: &Value) -> ToolCallResult {
    let username = match required_str(args, "username") {
        Ok(u) => u,
        Err(e) => return ToolCallResult::error(e),
    };
    let award_query = match required_str(args, "award") {
        Ok(a) => a,
        Err(e) => return ToolCallResult::error(e),
    };
    let confirm = optional_bool(args, "confirm", false);

    let data = match build_awards_data(None) {
        Ok(d) => d,
        Err(e) => return ToolCallResult::error(format!("Could not fetch the sheet: {e}")),
    };
    let awards = get_awards_for_username(&data.index, &username);
    let award = match find_user_award(&awards, &award_query) {
        Ok(a) => a.clone(),
        Err(msg) => return ToolCallResult::error(msg),
    };

    if !confirm {
        return ToolCallResult::ok(format!(
            "DRY RUN — would delete {} ({}{}, currently {:?}) for @{username}; the column shifts up. Call again with confirm=true to write.",
            award.name, award.col, award.row, award.cell
        ));
    }

    let result = remove_award(&award, false);
    if result.ok {
        ToolCallResult::ok(result.message)
    } else {
        ToolCallResult::error(result.message)
    }
}

pub fn rename_user(args: &Value) -> ToolCallResult {
    let old_username = match required_str(args, "old_username") {
        Ok(u) => u,
        Err(e) => return ToolCallResult::error(e),
    };
    let new_username = match required_str(args, "new_username") {
        Ok(u) => u,
        Err(e) => return ToolCallResult::error(e),
    };
    let confirm = optional_bool(args, "confirm", false);

    if parse_bare_username(&new_username).is_none() {
        return ToolCallResult::error(
            "new_username must be a bare Roblox username (letters, digits, underscore only, no @)"
                .to_string(),
        );
    }

    let data = match build_awards_data(None) {
        Ok(d) => d,
        Err(e) => return ToolCallResult::error(format!("Could not fetch the sheet: {e}")),
    };
    let owned_cells = get_awards_for_username(&data.index, &old_username)
        .into_iter()
        .filter(|a| !a.sheet.is_empty() && !a.col.is_empty() && a.row != 0)
        .count();
    if owned_cells == 0 {
        return ToolCallResult::error(format!("No sheet cells found for @{old_username}"));
    }

    if !confirm {
        return ToolCallResult::ok(format!(
            "DRY RUN — would rewrite {owned_cells} cell(s) from @{old_username} to @{new_username}. Call again with confirm=true to write."
        ));
    }

    let result = rename_username(&old_username, &new_username, Some(&data), false);
    if result.ok {
        return ToolCallResult::ok(result.message);
    }
    let mut msg = result.message;
    if !result.awards.is_empty() {
        let cells: Vec<String> = result
            .awards
            .iter()
            .map(|a| format!("{}!{}{}", a.sheet, a.col, a.row))
            .collect();
        msg.push_str(&format!(
            "\nLanded {} cell(s) before failure: {}. Retry the same rename to finish the rest.",
            result.awards.len(),
            cells.join(", ")
        ));
    }
    ToolCallResult::error(msg)
}

pub fn grant_assist(args: &Value) -> ToolCallResult {
    let username = match required_str(args, "username") {
        Ok(u) => u,
        Err(e) => return ToolCallResult::error(e),
    };
    let award_query = match required_str(args, "award") {
        Ok(a) => a,
        Err(e) => return ToolCallResult::error(e),
    };
    let confirm = optional_bool(args, "confirm", false);

    let data = match build_awards_data(None) {
        Ok(d) => d,
        Err(e) => return ToolCallResult::error(format!("Could not fetch the sheet: {e}")),
    };
    let awards = get_awards_for_username(&data.index, &username);
    let verdict = core_check_assist(&username, &awards, &award_query);
    let report = verdict.format_report(&username);

    match verdict {
        AssistVerdict::Approve { grant, .. } => {
            let GrantPlan::UpgradeCell {
                base_name,
                new_cell,
            } = &grant;
            if !confirm {
                return ToolCallResult::ok(format!(
                    "{report}\n\nDRY RUN — would rewrite the \"{base_name}\" cell to {new_cell:?}. Call again with confirm=true to write."
                ));
            }
            let Some(target) = find_grant_target(&awards, &grant, &username) else {
                return ToolCallResult::error(format!(
                    "{report}\n\nCould not find the sheet row to upgrade."
                ));
            };
            let result = update_award_cell(target, new_cell, false);
            if result.ok {
                ToolCallResult::ok(format!("{report}\n\n{}", result.message))
            } else {
                ToolCallResult::error(format!("{report}\n\n{}", result.message))
            }
        }
        // Nothing to write either way — informative, not a failure of the tool call itself.
        AssistVerdict::AlreadyHas { .. }
        | AssistVerdict::HasRecord { .. }
        | AssistVerdict::Deny { .. }
        | AssistVerdict::NoRecord { .. }
        | AssistVerdict::Unknown { .. } => ToolCallResult::ok(report),
    }
}
