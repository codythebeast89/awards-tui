//! Clerk assist: check whether a requested decoration may be granted.
//!
//! Pure logic over an in-memory award list — no Sheets or Discord I/O.
//! Master combat badges (MCAB / MCIB / MCMB): expert badge + combat badge → `- MC`.

use crate::parse::{build_cell_value, clean_cell, normalize_username};
use crate::types::Award;

/// Known clerk request kinds with prerequisite rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssistAward {
    /// Master Combat Action Badge — ESB + CAB.
    MasterCab,
    /// Master Combat Infantryman Badge — EIB + CIB.
    MasterCib,
    /// Master Combat Medical Badge — EFMB + CMB.
    MasterCmb,
}

impl AssistAward {
    pub fn id(self) -> &'static str {
        match self {
            Self::MasterCab => "MCAB",
            Self::MasterCib => "MCIB",
            Self::MasterCmb => "MCMB",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::MasterCab => "Master Combat Action Badge",
            Self::MasterCib => "Master Combat Infantryman Badge",
            Self::MasterCmb => "Master Combat Medical Badge",
        }
    }

    fn short_name(self) -> &'static str {
        match self {
            Self::MasterCab => "Master CAB",
            Self::MasterCib => "Master CIB",
            Self::MasterCmb => "Master CMB",
        }
    }

    fn rule(self) -> MasterCombatRule {
        match self {
            Self::MasterCab => MasterCombatRule {
                award: self,
                combat_base: "Combat Action Badge",
                combat_short: "CAB",
                expert_base: "Expert Soldier Badge",
                expert_short: "ESB",
                expert_cell_tag: "ESB",
            },
            Self::MasterCib => MasterCombatRule {
                award: self,
                combat_base: "Combat Infantryman Badge",
                combat_short: "CIB",
                expert_base: "Expert Infantryman Badge",
                expert_short: "EIB",
                expert_cell_tag: "EIB",
            },
            Self::MasterCmb => MasterCombatRule {
                award: self,
                combat_base: "Combat Medical Badge",
                combat_short: "CMB",
                expert_base: "Expert Field Medical Badge",
                expert_short: "EFMB",
                expert_cell_tag: "EFMB",
            },
        }
    }
}

struct MasterCombatRule {
    award: AssistAward,
    combat_base: &'static str,
    combat_short: &'static str,
    expert_base: &'static str,
    expert_short: &'static str,
    expert_cell_tag: &'static str,
}

/// How to apply an approved grant on the Decorations Database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrantPlan {
    /// Find the user's award whose `base_name` matches, rewrite cell to `new_cell`.
    UpgradeCell { base_name: String, new_cell: String },
}

/// Discord / clerk workflow reminders (manual — no bot).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistReminders {
    pub forward_to_clerks_entries: bool,
    pub forward_to_pending_approvals: bool,
    pub denial_channel: &'static str,
}

impl AssistReminders {
    fn for_award(award: AssistAward) -> Self {
        match award {
            AssistAward::MasterCab | AssistAward::MasterCib | AssistAward::MasterCmb => Self {
                forward_to_clerks_entries: true,
                forward_to_pending_approvals: false,
                denial_channel: "request-denial",
            },
        }
    }

    pub fn lines(&self, approved: bool) -> Vec<String> {
        let mut out = Vec::new();
        if approved {
            if self.forward_to_clerks_entries {
                out.push(
                    "Forward the original request to #logistics-clerks-entries as proof."
                        .to_string(),
                );
            }
            if self.forward_to_pending_approvals {
                out.push("Also forward to #pending-approvals before granting.".to_string());
            }
        } else {
            out.push(format!(
                "Ping the requester in #{} with the denial reason.",
                self.denial_channel
            ));
        }
        out
    }
}

/// One award a user already holds that matched a free-text/abbreviation query — see
/// [`AssistVerdict::HasRecord`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AwardLookupHit {
    pub category: String,
    pub base_name: String,
    pub cell: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssistVerdict {
    Approve {
        award: AssistAward,
        grant: GrantPlan,
        reminders: AssistReminders,
    },
    Deny {
        award: AssistAward,
        reasons: Vec<String>,
        /// Draft Discord denial text (without the @mention).
        denial_message: String,
        reminders: AssistReminders,
    },
    AlreadyHas {
        award: AssistAward,
        cell: String,
    },
    /// Deployment-logging quick check: the user already holds an award matching the typed
    /// abbreviation or name fragment (e.g. `CIB`, `CSIB`, "ranger"). Read-only — no grant plan,
    /// since this isn't a master-badge upgrade request.
    HasRecord {
        query: String,
        matches: Vec<AwardLookupHit>,
    },
    /// Deployment-logging quick check: no award held by the user matched the query — safe to
    /// log/add it for this deployment.
    NoRecord {
        query: String,
    },
    Unknown {
        query: String,
    },
}

impl AssistVerdict {
    pub fn approved(&self) -> bool {
        matches!(self, Self::Approve { .. })
    }

    pub fn format_report(&self, username: &str) -> String {
        match self {
            Self::Approve {
                award,
                grant,
                reminders,
            } => {
                let mut lines = vec![
                    format!("APPROVE @{username} → {}", award.display_name()),
                    String::new(),
                    "Prerequisites: satisfied.".to_string(),
                ];
                match grant {
                    GrantPlan::UpgradeCell {
                        base_name,
                        new_cell,
                    } => {
                        lines.push(format!("Grant plan: edit `{base_name}` → `{new_cell}`"));
                    }
                }
                lines.push(String::new());
                lines.push("Next (manual Discord):".to_string());
                for tip in reminders.lines(true) {
                    lines.push(format!("  • {tip}"));
                }
                lines.join("\n")
            }
            Self::Deny {
                award,
                reasons,
                denial_message,
                reminders,
            } => {
                let mut lines = vec![
                    format!("DENY @{username} → {}", award.display_name()),
                    String::new(),
                    "Missing / failed:".to_string(),
                ];
                for reason in reasons {
                    lines.push(format!("  • {reason}"));
                }
                lines.push(String::new());
                lines.push(format!("Draft denial: {denial_message}"));
                lines.push(String::new());
                lines.push("Next (manual Discord):".to_string());
                for tip in reminders.lines(false) {
                    lines.push(format!("  • {tip}"));
                }
                lines.join("\n")
            }
            Self::AlreadyHas { award, cell } => format!(
                "ALREADY HAS @{username} → {}\nCurrent cell: {cell}\nNo sheet write needed.",
                award.display_name()
            ),
            Self::HasRecord { query, matches } => {
                let mut lines = vec![format!("HAS RECORD @{username} → {query}")];
                for hit in matches {
                    lines.push(format!(
                        "  • {} ({}) — cell: {}",
                        hit.base_name,
                        category_label(&hit.category),
                        hit.cell
                    ));
                }
                lines.push(String::new());
                lines.push("No sheet write needed.".to_string());
                lines.join("\n")
            }
            Self::NoRecord { query } => format!(
                "NO RECORD @{username} → {query}\nNot found among current Badges / Ribbons / Foreign Awards.\nSafe to log/add it for this deployment."
            ),
            Self::Unknown { query } => format!(
                "Unknown award request {query:?}.\nKnown: MCAB, MCIB, MCMB (Master CAB/CIB/CMB) — or type any other award abbreviation/name to check if the user already has it."
            ),
        }
    }
}

/// Resolve common clerk aliases to a known assist award.
pub fn parse_assist_award(query: &str) -> Option<AssistAward> {
    let q = query.trim().to_ascii_lowercase();
    let compact: String = q.chars().filter(|c| !c.is_whitespace()).collect();
    match compact.as_str() {
        "mcab" | "mastercab" | "mastercombatactionbadge" | "mastercombataction" => {
            Some(AssistAward::MasterCab)
        }
        "mcib" | "mastercib" | "mastercombatinfantrymanbadge" | "mastercombatinfantryman" => {
            Some(AssistAward::MasterCib)
        }
        "mcmb" | "mastercmb" | "mastercombatmedicalbadge" | "mastercombatmedical" => {
            Some(AssistAward::MasterCmb)
        }
        _ if q.contains("master") && q.contains("combat") && q.contains("action") => {
            Some(AssistAward::MasterCab)
        }
        _ if q.contains("master") && q.contains("infantryman") => Some(AssistAward::MasterCib),
        _ if q.contains("master") && q.contains("medical") && q.contains("combat") => {
            Some(AssistAward::MasterCmb)
        }
        _ if q == "master cab" || q.starts_with("master cab") => Some(AssistAward::MasterCab),
        _ if q == "master cib" || q.starts_with("master cib") => Some(AssistAward::MasterCib),
        _ if q == "master cmb" || q.starts_with("master cmb") => Some(AssistAward::MasterCmb),
        _ => None,
    }
}

fn base_eq(award: &Award, want: &str) -> bool {
    award.base_name.eq_ignore_ascii_case(want)
}

fn name_eq(award: &Award, want: &str) -> bool {
    award.name.eq_ignore_ascii_case(want)
}

/// Tokens in the detail segment after ` - ` (e.g. `User - MC x2` → `["MC", "X2"]`).
fn cell_detail_tokens(cell: &str) -> Vec<String> {
    let text = clean_cell(Some(cell));
    let Some(dash) = text.find(" - ") else {
        return Vec::new();
    };
    text[dash + 3..]
        .split(|c: char| c.is_whitespace() || c == ',' || c == '/')
        .filter(|t| !t.is_empty())
        .map(|t| {
            t.trim_matches(|c: char| c == '(' || c == ')')
                .to_ascii_uppercase()
        })
        .filter(|t| !t.is_empty())
        .collect()
}

fn cell_has_exact_tag(cell: &str, tag: &str) -> bool {
    let want = tag.trim().to_ascii_uppercase();
    if want.is_empty() {
        return false;
    }
    cell_detail_tokens(cell).iter().any(|t| t == &want)
}

fn has_expert_badge(awards: &[Award], rule: &MasterCombatRule) -> bool {
    awards.iter().any(|a| {
        base_eq(a, rule.expert_base)
            || name_eq(a, rule.expert_base)
            || cell_has_exact_tag(&a.cell, rule.expert_cell_tag)
    })
}

fn combat_rows<'a>(awards: &'a [Award], combat_base: &str) -> Vec<&'a Award> {
    awards.iter().filter(|a| base_eq(a, combat_base)).collect()
}

fn is_master_on_combat(award: &Award, display_name: &str) -> bool {
    name_eq(award, display_name)
        || award
            .name
            .to_ascii_lowercase()
            .starts_with(&display_name.to_ascii_lowercase())
        || cell_has_exact_tag(&award.cell, "MC")
}

/// A combat-column row that can be upgraded to Master (not already Master, not an expert-only tag).
fn is_grantable_combat(award: &Award, rule: &MasterCombatRule) -> bool {
    if !base_eq(award, rule.combat_base) {
        return false;
    }
    if is_master_on_combat(award, rule.award.display_name()) {
        return false;
    }
    // `user - ESB` on the CAB column proves expert, not a grantable combat badge.
    if cell_has_exact_tag(&award.cell, rule.expert_cell_tag) {
        return false;
    }
    true
}

/// Check eligibility for a clerk assist request against the user's awards.
///
/// `MCAB`/`MCIB`/`MCMB` run the master-combat-badge eligibility flow below. Any other query
/// (e.g. `CIB`, `CAB`, `CMB`, `CSIB`, or a partial award name) instead runs a deployment-logging
/// quick check: does this user already hold an award matching that abbreviation/name?
pub fn check_assist(username: &str, awards: &[Award], query: &str) -> AssistVerdict {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return AssistVerdict::Unknown {
            query: trimmed.to_string(),
        };
    }
    if let Some(award) = parse_assist_award(trimmed) {
        let reminders = AssistReminders::for_award(award);
        let display_user = username.trim().trim_start_matches('@');
        return check_master_combat(display_user, awards, award.rule(), reminders);
    }
    check_has_award(awards, trimmed)
}

/// Map an award's `category` key (`"badges"` / `"ribbons"` / `"foreign"`) to its display label,
/// matching the lookup `match_catalog_entries` already does in `parse.rs`.
fn category_label(category: &str) -> String {
    crate::meta::CATEGORY_LABELS
        .iter()
        .find(|(key, _)| *key == category)
        .map(|(_, label)| label.to_string())
        .unwrap_or_else(|| category.to_string())
}

/// Initials of each word in an award name — `"Combat Infantryman Badge"` → `"CIB"`,
/// `"Combat Service Identification Badge"` → `"CSIB"`, `"Expert Field Medical Badge"` →
/// `"EFMB"`. The same convention the award names themselves already follow.
fn acronym(name: &str) -> String {
    name.split(|c: char| c.is_whitespace() || c == '-' || c == '/')
        .filter_map(|word| word.chars().find(|c| c.is_ascii_alphabetic()))
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// Deployment-logging quick check: does the user already hold an award matching `query`, by
/// acronym (`CIB`) or by a name fragment (`"ranger"`)? Read-only.
fn check_has_award(awards: &[Award], query: &str) -> AssistVerdict {
    let norm_query: String = query
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let query_lower = query.to_ascii_lowercase();

    let mut seen = std::collections::HashSet::new();
    let mut matches = Vec::new();
    for a in awards {
        let is_match = (!norm_query.is_empty() && acronym(&a.base_name) == norm_query)
            || (query_lower.len() >= 3 && a.base_name.to_ascii_lowercase().contains(&query_lower));
        if !is_match {
            continue;
        }
        let key = (a.category.clone(), a.base_name.clone());
        if !seen.insert(key) {
            continue;
        }
        matches.push(AwardLookupHit {
            category: a.category.clone(),
            base_name: a.base_name.clone(),
            cell: a.cell.clone(),
        });
    }

    if matches.is_empty() {
        AssistVerdict::NoRecord {
            query: query.to_string(),
        }
    } else {
        AssistVerdict::HasRecord {
            query: query.to_string(),
            matches,
        }
    }
}

/// Prefer the casing already on the sheet cell; fall back to the typed username.
fn sheet_username_display(cell: &str, fallback: &str) -> String {
    let text = clean_cell(Some(cell));
    if text.is_empty() {
        return fallback.to_string();
    }
    if let Some(dash) = text.find(" - ") {
        return text[..dash].trim().to_string();
    }
    // Strip trailing " xN" ordinal if present.
    if let Some(idx) = text.to_ascii_lowercase().rfind(" x") {
        let rest = &text[idx + 2..];
        if rest.chars().all(|c| c.is_ascii_digit()) {
            return text[..idx].trim().to_string();
        }
    }
    text
}

fn check_master_combat(
    username: &str,
    awards: &[Award],
    rule: MasterCombatRule,
    reminders: AssistReminders,
) -> AssistVerdict {
    let rows = combat_rows(awards, rule.combat_base);
    let master_name = rule.award.display_name();
    if let Some(existing) = rows.iter().find(|a| is_master_on_combat(a, master_name)) {
        return AssistVerdict::AlreadyHas {
            award: rule.award,
            cell: existing.cell.clone(),
        };
    }

    let grantable: Vec<&Award> = rows
        .iter()
        .copied()
        .filter(|a| is_grantable_combat(a, &rule))
        .collect();

    let mut missing = Vec::new();
    if !has_expert_badge(awards, &rule) {
        missing.push(format!(
            "Missing {} ({})",
            rule.expert_base, rule.expert_short
        ));
    }
    if grantable.is_empty() {
        missing.push(format!(
            "Missing {} ({})",
            rule.combat_base, rule.combat_short
        ));
    }

    if !missing.is_empty() {
        let denial_message = if missing.len() == 2 {
            format!(
                "Request requires both {} and {} before {}.",
                rule.expert_base,
                rule.combat_base,
                rule.award.short_name()
            )
        } else {
            let need = if missing[0].contains("Expert") || missing[0].contains("Field Medical") {
                rule.expert_base
            } else {
                rule.combat_base
            };
            format!(
                "Request {} after obtaining {}.",
                rule.award.short_name(),
                need
            )
        };
        return AssistVerdict::Deny {
            award: rule.award,
            reasons: missing,
            denial_message,
            reminders,
        };
    }

    if grantable.len() > 1 {
        return AssistVerdict::Deny {
            award: rule.award,
            reasons: vec![format!(
                "Multiple {} rows found; resolve duplicates before granting Master",
                rule.combat_base
            )],
            denial_message: format!(
                "Resolve duplicate {} entries before requesting {}.",
                rule.combat_short,
                rule.award.short_name()
            ),
            reminders,
        };
    }

    let target = grantable[0];
    let sheet_user = sheet_username_display(&target.cell, username);
    let new_cell = build_cell_value(&sheet_user, "MC");
    AssistVerdict::Approve {
        award: rule.award,
        grant: GrantPlan::UpgradeCell {
            base_name: rule.combat_base.to_string(),
            new_cell,
        },
        reminders,
    }
}

/// Find the sheet award to upgrade for a [`GrantPlan::UpgradeCell`].
///
/// Only returns a row owned by `username` (normalized), preferring a grantable
/// non-Master combat cell.
pub fn find_grant_target<'a>(
    awards: &'a [Award],
    plan: &GrantPlan,
    username: &str,
) -> Option<&'a Award> {
    let want_user = normalize_username(Some(username))?;
    match plan {
        GrantPlan::UpgradeCell { base_name, .. } => {
            let owned: Vec<&'a Award> = awards
                .iter()
                .filter(|a| {
                    a.base_name.eq_ignore_ascii_case(base_name)
                        && normalize_username(Some(&a.cell)).as_deref() == Some(want_user.as_str())
                })
                .collect();
            owned
                .iter()
                .copied()
                .find(|a| {
                    !cell_has_exact_tag(&a.cell, "MC")
                        && !cell_has_exact_tag(&a.cell, "ESB")
                        && !cell_has_exact_tag(&a.cell, "EIB")
                        && !cell_has_exact_tag(&a.cell, "EFMB")
                })
                .or_else(|| owned.first().copied())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn award(base: &str, name: &str, cell: &str) -> Award {
        Award::new("badges", name).with_cell(cell, base)
    }

    #[test]
    fn parse_master_aliases() {
        assert_eq!(parse_assist_award("MCAB"), Some(AssistAward::MasterCab));
        assert_eq!(parse_assist_award("MCIB"), Some(AssistAward::MasterCib));
        assert_eq!(parse_assist_award("MCMB"), Some(AssistAward::MasterCmb));
        assert_eq!(
            parse_assist_award("Master CIB"),
            Some(AssistAward::MasterCib)
        );
        assert_eq!(
            parse_assist_award("Master Combat Medical Badge"),
            Some(AssistAward::MasterCmb)
        );
        assert_eq!(parse_assist_award("OSB"), None);
    }

    #[test]
    fn mcab_approve_with_esb_and_cab() {
        let awards = vec![
            award(
                "Expert Soldier Badge",
                "Expert Soldier Badge",
                "MaoZhuuDong",
            ),
            award("Combat Action Badge", "Combat Action Badge", "MaoZhuuDong"),
        ];
        let v = check_assist("MaoZhuuDong", &awards, "MCAB");
        match v {
            AssistVerdict::Approve { grant, .. } => match grant {
                GrantPlan::UpgradeCell {
                    base_name,
                    new_cell,
                } => {
                    assert_eq!(base_name, "Combat Action Badge");
                    assert_eq!(new_cell, "MaoZhuuDong - MC");
                }
            },
            other => panic!("expected Approve, got {other:?}"),
        }
    }

    #[test]
    fn mcab_deny_missing_esb() {
        let awards = vec![award("Combat Action Badge", "Combat Action Badge", "alice")];
        let v = check_assist("alice", &awards, "Master CAB");
        match v {
            AssistVerdict::Deny { reasons, .. } => {
                assert!(reasons.iter().any(|r| r.contains("Expert Soldier")));
            }
            other => panic!("expected Deny, got {other:?}"),
        }
    }

    #[test]
    fn mcab_already_has() {
        let awards = vec![award(
            "Combat Action Badge",
            "Master Combat Action Badge",
            "bob - MC",
        )];
        let v = check_assist("bob", &awards, "MCAB");
        assert!(matches!(v, AssistVerdict::AlreadyHas { .. }));
    }

    #[test]
    fn mcib_approve_with_eib_and_cib() {
        let awards = vec![
            award(
                "Expert Infantryman Badge",
                "Expert Infantryman Badge",
                "user",
            ),
            award(
                "Combat Infantryman Badge",
                "Combat Infantryman Badge",
                "user",
            ),
        ];
        let v = check_assist("user", &awards, "MCIB");
        match v {
            AssistVerdict::Approve { grant, award, .. } => {
                assert_eq!(award, AssistAward::MasterCib);
                match grant {
                    GrantPlan::UpgradeCell {
                        base_name,
                        new_cell,
                    } => {
                        assert_eq!(base_name, "Combat Infantryman Badge");
                        assert_eq!(new_cell, "user - MC");
                    }
                }
            }
            other => panic!("expected Approve, got {other:?}"),
        }
    }

    #[test]
    fn mcmb_deny_missing_cmb() {
        let awards = vec![award(
            "Expert Field Medical Badge",
            "Expert Field Medical Badge",
            "doc",
        )];
        let v = check_assist("doc", &awards, "MCMB");
        match v {
            AssistVerdict::Deny { reasons, .. } => {
                assert!(reasons.iter().any(|r| r.contains("Combat Medical")));
            }
            other => panic!("expected Deny, got {other:?}"),
        }
    }

    #[test]
    fn mcmb_approve_with_efmb_and_cmb() {
        let awards = vec![
            award(
                "Expert Field Medical Badge",
                "Expert Field Medical Badge",
                "MedicOne",
            ),
            award("Combat Medical Badge", "Combat Medical Badge", "MedicOne"),
        ];
        assert!(check_assist("MedicOne", &awards, "Master CMB").approved());
    }

    #[test]
    fn esb_only_on_cab_column_is_not_grantable_combat() {
        let awards = vec![award(
            "Combat Action Badge",
            "Expert Soldier Badge",
            "alice - ESB",
        )];
        let v = check_assist("alice", &awards, "MCAB");
        match v {
            AssistVerdict::Deny { reasons, .. } => {
                assert!(reasons.iter().any(|r| r.contains("Combat Action")));
            }
            other => panic!("expected Deny missing CAB, got {other:?}"),
        }
    }

    #[test]
    fn mcab_substring_does_not_count_as_master() {
        let awards = vec![
            award("Expert Soldier Badge", "Expert Soldier Badge", "bob"),
            award("Combat Action Badge", "Combat Action Badge", "bob - MCAB"),
        ];
        // "MCAB" must not be treated as exact tag "MC"
        assert!(
            check_assist("bob", &awards, "MCAB").approved(),
            "bob - MCAB should still be grantable, not AlreadyHas"
        );
    }

    #[test]
    fn grant_target_ignores_similar_username_neighbor() {
        let alice_awards = vec![
            award("Expert Soldier Badge", "Expert Soldier Badge", "alice"),
            award("Combat Action Badge", "Combat Action Badge", "alice"),
        ];
        let v = check_assist("alice", &alice_awards, "MCAB");
        let AssistVerdict::Approve { grant, .. } = v else {
            panic!("expected Approve for alice-only awards");
        };
        let mixed = vec![
            award("Combat Action Badge", "Combat Action Badge", "alice"),
            award("Combat Action Badge", "Combat Action Badge", "alicee"),
        ];
        let target = find_grant_target(&mixed, &grant, "alice").expect("alice CAB");
        assert_eq!(target.cell, "alice");
        assert!(find_grant_target(
            &[award(
                "Combat Action Badge",
                "Combat Action Badge",
                "alicee"
            )],
            &grant,
            "alice"
        )
        .is_none());
    }

    #[test]
    fn has_record_matches_by_acronym() {
        let awards = vec![award(
            "Combat Infantryman Badge",
            "Combat Infantryman Badge",
            "alice",
        )];
        let v = check_assist("alice", &awards, "CIB");
        match v {
            AssistVerdict::HasRecord { matches, .. } => {
                assert_eq!(matches.len(), 1);
                assert_eq!(matches[0].base_name, "Combat Infantryman Badge");
                assert_eq!(matches[0].cell, "alice");
            }
            other => panic!("expected HasRecord, got {other:?}"),
        }
    }

    #[test]
    fn has_record_matches_csib_regardless_of_unit_suffix() {
        let awards = vec![award(
            "Combat Service Identification Badge",
            "Combat Service Identification Badge",
            "alice - 75th CSIB",
        )];
        assert!(matches!(
            check_assist("alice", &awards, "csib"),
            AssistVerdict::HasRecord { .. }
        ));
    }

    #[test]
    fn no_record_when_award_is_missing() {
        let awards = vec![award(
            "Combat Action Badge",
            "Combat Action Badge",
            "alice",
        )];
        let v = check_assist("alice", &awards, "CIB");
        assert!(
            matches!(v, AssistVerdict::NoRecord { .. }),
            "expected NoRecord, got {v:?}"
        );
    }

    #[test]
    fn has_record_falls_back_to_name_substring() {
        let awards = vec![award("Ranger Tab", "Ranger Tab", "alice")];
        assert!(matches!(
            check_assist("alice", &awards, "ranger"),
            AssistVerdict::HasRecord { .. }
        ));
    }

    #[test]
    fn empty_query_is_unknown_not_no_record() {
        assert!(matches!(
            check_assist("alice", &[], "   "),
            AssistVerdict::Unknown { .. }
        ));
    }

    #[test]
    fn multiple_grantable_combat_rows_denied() {
        let awards = vec![
            award("Expert Soldier Badge", "Expert Soldier Badge", "dup"),
            award("Combat Action Badge", "Combat Action Badge", "dup"),
            award("Combat Action Badge", "Combat Action Badge", "dup x2"),
        ];
        // second row: "dup x2" normalizes to dup — two grantable CAB rows
        let v = check_assist("dup", &awards, "MCAB");
        assert!(
            matches!(v, AssistVerdict::Deny { .. }),
            "expected Deny for duplicate CAB rows, got {v:?}"
        );
    }
}
