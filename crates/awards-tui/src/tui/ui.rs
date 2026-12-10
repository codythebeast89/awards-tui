use crate::{
    config::Theme,
    tui::app::{
        category_label, describe_finding, Action, AddStep, App, AssistStep, AuditModal, AuditRow,
        AuditView, AwardTab, FocusArea, HelpModal, Modal, RenameStep, VisibleAward, HELP_LINES,
    },
};
use awards_core::{normalize_username, AwardDef};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    prelude::{Color, Line, Modifier, Span, Style},
    widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Tabs, Wrap},
    Frame,
};
use tui_input::Input;

pub fn render(frame: &mut Frame<'_>, app: &mut App) {
    let theme = app.config.theme.clone();
    let area = frame.area();
    frame.render_widget(Block::default().style(Style::default().bg(theme.bg)), area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(area);

    render_top(frame, app, chunks[0], &theme);
    render_body(frame, app, chunks[1], &theme);
    render_status(frame, app, chunks[2], &theme);
    render_footer(frame, chunks[3], &theme);

    if app.modal.is_some() {
        render_modal(frame, app, area, &theme);
    }
}

fn render_top(frame: &mut Frame<'_>, app: &App, area: Rect, theme: &Theme) {
    let top = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(8),
            Constraint::Min(10),
            Constraint::Length(15),
        ])
        .split(area);

    frame.render_widget(
        Paragraph::new("USER")
            .style(
                Style::default()
                    .fg(theme.text)
                    .bg(theme.purple_dark)
                    .add_modifier(Modifier::BOLD),
            )
            .alignment(Alignment::Center)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(theme.purple_dark),
            ),
        top[0],
    );

    let input_style = if app.focus == FocusArea::Username && app.modal.is_none() {
        Style::default().fg(theme.text).bg(theme.input_bg)
    } else {
        Style::default().fg(theme.text).bg(theme.panel_alt)
    };
    let input_border = if app.focus == FocusArea::Username && app.modal.is_none() {
        theme.purple
    } else {
        theme.border
    };
    render_text_input(
        frame,
        top[1],
        &app.username,
        input_style,
        Block::default()
            .borders(Borders::ALL)
            .border_style(input_border)
            .title(" username "),
        app.focus == FocusArea::Username && app.modal.is_none(),
    );

    frame.render_widget(
        Paragraph::new("Enter=Lookup")
            .style(Style::default().fg(theme.purple).bg(theme.panel_alt))
            .alignment(Alignment::Center)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(theme.border),
            ),
        top[2],
    );
}

fn render_body(frame: &mut Frame<'_>, app: &mut App, area: Rect, theme: &Theme) {
    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(18),
            Constraint::Min(20),
            Constraint::Length(36),
        ])
        .split(area);

    render_actions(frame, app, body[0], theme);
    render_awards(frame, app, body[1], theme);
    render_detail(frame, app, body[2], theme);
}

fn render_actions(frame: &mut Frame<'_>, app: &mut App, area: Rect, theme: &Theme) {
    let border = focus_border(app, FocusArea::Actions, theme);
    let items: Vec<ListItem<'_>> = app
        .actions()
        .iter()
        .map(|action| {
            // Critique follow-up: Delete and Rename already get a red border and a typed-confirm
            // gate once opened (this TUI's own destructive-action grammar), but sat visually
            // identical to every safe action in this list until then — the safety signal arrived
            // one step too late for a quick scan. A text tag plus color, not color alone, matches
            // the same non-color-anchor fix already applied to duplicate-award rows.
            let destructive = matches!(action, Action::Delete | Action::Rename);
            if destructive {
                ListItem::new(format!("! {}", action.label())).style(Style::default().fg(theme.dup))
            } else {
                ListItem::new(action.label()).style(Style::default().fg(theme.text))
            }
        })
        .collect();
    let list = List::new(items)
        .block(panel_block(" Actions ", border, theme))
        .highlight_style(
            Style::default()
                .fg(theme.text)
                .bg(theme.highlight_bg)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("› ");
    frame.render_stateful_widget(list, area, &mut app.actions_state);
}

fn render_awards(frame: &mut Frame<'_>, app: &mut App, area: Rect, theme: &Theme) {
    let block = panel_block(
        " Awards ",
        focus_border(app, FocusArea::Awards, theme),
        theme,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Min(1)])
        .split(inner);

    let selected = AwardTab::ALL
        .iter()
        .position(|tab| *tab == app.active_tab)
        .unwrap_or(0);
    let tabs = Tabs::new(
        AwardTab::ALL
            .iter()
            .enumerate()
            .map(|(idx, tab)| Line::from(format!("{} {}", idx + 1, tab.label())))
            .collect::<Vec<_>>(),
    )
    .select(selected)
    .style(Style::default().fg(theme.muted).bg(theme.panel))
    .highlight_style(
        Style::default()
            .fg(theme.purple)
            .bg(theme.panel)
            .add_modifier(Modifier::BOLD),
    )
    .divider(Span::styled(" | ", Style::default().fg(theme.border)));
    frame.render_widget(tabs, chunks[0]);

    let items = if app.visible.is_empty() {
        // Critique follow-up: before this, a first-time launch (never looked anyone up) and a
        // genuine zero-result lookup rendered the identical line — a first-timer read "No awards
        // in this view" as broken or "not found," not "you haven't searched yet." `App::new()`
        // leaves `results_username` at `None` until `apply_user_view` runs it once and never
        // resets it back, matching the GUI's own `looked_up: Option<LookedUpUser>` distinction.
        let message = if app.results_username.is_none() {
            "Type a username above and press Enter to look someone up"
        } else {
            "No awards in this view"
        };
        vec![ListItem::new(Line::from(Span::styled(
            message,
            Style::default().fg(theme.muted),
        )))]
    } else {
        app.visible
            .iter()
            .map(|row| award_item(row, theme))
            .collect::<Vec<ListItem<'_>>>()
    };
    let list = List::new(items)
        .style(Style::default().bg(theme.panel))
        .highlight_style(
            Style::default()
                .fg(theme.text)
                .bg(theme.highlight_bg)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("› ");
    frame.render_stateful_widget(list, chunks[1], &mut app.awards_state);
}

fn render_detail(frame: &mut Frame<'_>, app: &App, area: Rect, theme: &Theme) {
    let block = panel_block(
        " Detail ",
        focus_border(app, FocusArea::Detail, theme),
        theme,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let selected = app.selected_award();
    let (name, sheet, loc, cell) = selected.map_or(
        (
            "-".to_string(),
            "-".to_string(),
            "-".to_string(),
            "-".to_string(),
        ),
        |award| {
            let loc = if award.col.is_empty() || award.row == 0 {
                "-".to_string()
            } else {
                format!("{}{}", award.col, award.row)
            };
            (
                award.name.clone(),
                empty_dash(&award.sheet),
                loc,
                empty_dash(&award.cell),
            )
        },
    );

    let lines = vec![
        Line::from(Span::styled("Name", label_style(theme))),
        Line::from(Span::styled(name, value_style(theme))),
        Line::from(""),
        Line::from(Span::styled("Sheet", label_style(theme))),
        Line::from(Span::styled(sheet, value_style(theme))),
        Line::from(""),
        Line::from(Span::styled("Column / Row", label_style(theme))),
        Line::from(Span::styled(loc, value_style(theme))),
        Line::from(""),
        Line::from(Span::styled("Cell", label_style(theme))),
        Line::from(Span::styled(cell, value_style(theme))),
        Line::from(""),
        Line::from(Span::styled("Hints", label_style(theme))),
        Line::from(Span::styled(
            "e edit · d delete",
            Style::default().fg(theme.muted),
        )),
    ];
    frame.render_widget(
        Paragraph::new(lines)
            .style(Style::default().bg(theme.panel).fg(theme.text))
            .wrap(Wrap { trim: true }),
        inner,
    );
}

fn render_status(frame: &mut Frame<'_>, app: &App, area: Rect, theme: &Theme) {
    frame.render_widget(
        Paragraph::new(app.status.as_str())
            .style(Style::default().fg(theme.purple).bg(theme.panel_alt)),
        area,
    );
}

fn render_footer(frame: &mut Frame<'_>, area: Rect, theme: &Theme) {
    // Critique follow-up: `p` (Paste Discord Request — PRODUCT.md's own headline capability,
    // action_paste_add in app.rs) was the one bound global action missing from this line.
    frame.render_widget(
        Paragraph::new(
            "Ctrl+Q quit · Tab focus · Enter/e edit · d delete · a add · p paste · n rename · c assist · Audit: Enter fix · F5 · [ ] tabs",
        )
        .style(Style::default().fg(theme.muted).bg(theme.panel_alt)),
        area,
    );
}

fn render_modal(frame: &mut Frame<'_>, app: &mut App, area: Rect, theme: &Theme) {
    let modal_area = match app.modal.as_ref() {
        Some(Modal::PasteAdd(_)) => centered_rect(74, 20, area),
        Some(Modal::Add(add)) if matches!(add.step, AddStep::Pick) => centered_rect(74, 28, area),
        Some(Modal::Add(_)) => centered_rect(70, 10, area),
        Some(Modal::Edit(_)) => centered_rect(70, 11, area),
        Some(Modal::Delete(_)) => centered_rect(72, 12, area),
        Some(Modal::Rename(rename)) if matches!(rename.step, RenameStep::Confirm) => {
            centered_rect(74, 14, area)
        }
        Some(Modal::Rename(_)) => centered_rect(70, 12, area),
        Some(Modal::Assist(assist)) if matches!(assist.step, AssistStep::Result) => {
            centered_rect(78, 22, area)
        }
        Some(Modal::Assist(_)) => centered_rect(70, 11, area),
        Some(Modal::Audit(audit)) => match audit.view {
            AuditView::Report => centered_rect(100, 30, area),
            AuditView::List => centered_rect(94, 28, area),
            AuditView::ChooseUsername { .. } => centered_rect(60, 9, area),
        },
        Some(Modal::Help(_)) => centered_rect(84, 28, area),
        None => return,
    };
    frame.render_widget(Clear, modal_area);
    match app.modal.as_mut() {
        Some(Modal::PasteAdd(paste)) => render_paste_add_modal(frame, paste, modal_area, theme),
        Some(Modal::Add(add)) => render_add_modal(frame, add, modal_area, theme),
        Some(Modal::Edit(edit)) => render_edit_modal(frame, edit, modal_area, theme),
        Some(Modal::Delete(delete)) => render_delete_modal(frame, delete, modal_area, theme),
        Some(Modal::Rename(rename)) => render_rename_modal(frame, rename, modal_area, theme),
        Some(Modal::Assist(assist)) => render_assist_modal(frame, assist, modal_area, theme),
        Some(Modal::Audit(audit)) => render_audit_modal(frame, audit, modal_area, theme),
        Some(Modal::Help(help)) => render_help_modal(frame, help, modal_area, theme),
        None => {}
    }
}

/// Critique follow-up (P3): every keybinding in the app, in one place — previously each
/// secondary binding (`j`/`k`, `[`/`]`, per-modal shortcuts) was only discoverable inside the one
/// screen that used it. Re-critique follow-up: `HELP_LINES` (~40 lines, `app.rs`) outgrows a
/// fixed box on realistic terminal heights, so this now scrolls — same idiom as
/// `render_audit_modal`'s Report view — instead of silently clipping the bottom of its own
/// content (which, ironically, was exactly the `PageUp`/`Home`/`End` bindings themselves).
fn render_help_modal(frame: &mut Frame<'_>, help: &HelpModal, area: Rect, theme: &Theme) {
    let block = Block::default()
        .title(" Keybindings ")
        .borders(Borders::ALL)
        .style(Style::default().fg(theme.text).bg(theme.panel_alt))
        .border_style(theme.purple);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(3), Constraint::Length(1)])
        .split(inner);

    let lines: Vec<Line<'_>> = HELP_LINES
        .iter()
        .map(|&(key, desc)| {
            if key.is_empty() {
                Line::from("")
            } else if desc.is_empty() {
                Line::from(Span::styled(
                    key,
                    Style::default()
                        .fg(theme.purple)
                        .add_modifier(Modifier::BOLD),
                ))
            } else {
                Line::from(vec![
                    Span::styled(format!("{key:<24}"), Style::default().fg(theme.text)),
                    Span::styled(desc, Style::default().fg(theme.muted)),
                ])
            }
        })
        .collect();
    // Clamp for display only — `help.scroll` itself is unclamped-above (Home/End/PageUp/PageDown
    // in `app.rs` don't know this render's visible height), matching how `AuditModal`'s Report
    // view leaves clamping to its own scroll arithmetic (`saturating_sub`) instead.
    let max_scroll = (lines.len() as u16).saturating_sub(chunks[0].height);
    let scroll = help.scroll.min(max_scroll);

    frame.render_widget(
        Paragraph::new(lines)
            .style(Style::default().bg(theme.panel_alt))
            .wrap(Wrap { trim: false })
            .scroll((scroll, 0)),
        chunks[0],
    );
    frame.render_widget(
        Paragraph::new("↑/↓ j/k scroll · PgUp/PgDn · Home/End · Esc close")
            .style(Style::default().fg(theme.muted).bg(theme.panel_alt)),
        chunks[1],
    );
}

/// Discord-paste entry point (003-discord-paste-quick-add): a free-form multi-line buffer (not
/// the single-line `tui-input` widget other modals use — the pasted content itself may be
/// bracketed-paste-delivered multi-line text) plus an inline error slot for a failed submit.
fn render_paste_add_modal(
    frame: &mut Frame<'_>,
    paste: &crate::tui::app::PasteAddModal,
    area: Rect,
    theme: &Theme,
) {
    let block = Block::default()
        .title(" Paste Discord Request ")
        .borders(Borders::ALL)
        .style(Style::default().fg(theme.text).bg(theme.panel_alt))
        .border_style(theme.purple);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(3),
            Constraint::Length(2),
            Constraint::Length(1),
        ])
        .split(inner);

    let (body_text, body_style) = if paste.buffer.is_empty() {
        (
            "Paste the Discord message, then press Enter.".to_string(),
            Style::default().fg(theme.muted).bg(theme.input_bg),
        )
    } else {
        (
            paste.buffer.clone(),
            Style::default().fg(theme.text).bg(theme.input_bg),
        )
    };
    frame.render_widget(
        Paragraph::new(body_text)
            .style(body_style)
            .wrap(Wrap { trim: false })
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(theme.purple),
            ),
        chunks[0],
    );

    if let Some(error) = &paste.error {
        frame.render_widget(
            Paragraph::new(error.as_str())
                .style(Style::default().fg(theme.dup).bg(theme.panel_alt))
                .wrap(Wrap { trim: true }),
            chunks[1],
        );
    }

    frame.render_widget(
        Paragraph::new("Enter submit · Esc cancel")
            .style(Style::default().fg(theme.muted).bg(theme.panel_alt)),
        chunks[2],
    );
}

fn render_add_modal(
    frame: &mut Frame<'_>,
    add: &mut crate::tui::app::AddModal,
    area: Rect,
    theme: &Theme,
) {
    let title = match add.step {
        AddStep::Pick => " Add Award ",
        AddStep::Suffix => " Award Suffix ",
    };
    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .style(Style::default().fg(theme.text).bg(theme.panel_alt))
        .border_style(theme.purple);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    match add.step {
        AddStep::Pick => {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(3),
                    Constraint::Min(3),
                    Constraint::Length(1),
                ])
                .split(inner);
            render_text_input(
                frame,
                chunks[0],
                &add.filter,
                Style::default().fg(theme.text).bg(theme.input_bg),
                Block::default()
                    .title(" filter ")
                    .borders(Borders::ALL)
                    .border_style(theme.purple),
                true,
            );

            let items = if add.filtered.is_empty() {
                vec![ListItem::new(Span::styled(
                    "No matching awards",
                    Style::default().fg(theme.muted),
                ))]
            } else {
                add.filtered
                    .iter()
                    .map(|def| candidate_item(def, theme))
                    .collect::<Vec<ListItem<'_>>>()
            };
            let list = List::new(items)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(theme.border),
                )
                .highlight_style(
                    Style::default()
                        .fg(theme.text)
                        .bg(theme.highlight_bg)
                        .add_modifier(Modifier::BOLD),
                )
                .highlight_symbol("› ");
            frame.render_stateful_widget(list, chunks[1], &mut add.state);
            frame.render_widget(
                Paragraph::new("Enter select · Esc cancel")
                    .style(Style::default().fg(theme.muted).bg(theme.panel_alt)),
                chunks[2],
            );
        }
        AddStep::Suffix => {
            let chosen = add
                .chosen
                .as_ref()
                .map(|def| def.base_name.as_str())
                .unwrap_or("award");
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(2),
                    Constraint::Length(3),
                    Constraint::Length(1),
                ])
                .split(inner);
            frame.render_widget(
                Paragraph::new(format!("Suffix for {chosen} (optional)"))
                    .style(Style::default().fg(theme.purple).bg(theme.panel_alt)),
                chunks[0],
            );
            render_text_input(
                frame,
                chunks[1],
                &add.suffix,
                Style::default().fg(theme.text).bg(theme.input_bg),
                Block::default()
                    .title(" suffix ")
                    .borders(Borders::ALL)
                    .border_style(theme.purple),
                true,
            );
            frame.render_widget(
                Paragraph::new("Enter add · Esc cancel")
                    .style(Style::default().fg(theme.muted).bg(theme.panel_alt)),
                chunks[2],
            );
        }
    }
}

fn render_edit_modal(
    frame: &mut Frame<'_>,
    edit: &crate::tui::app::EditModal,
    area: Rect,
    theme: &Theme,
) {
    let block = Block::default()
        .title(" Edit Award ")
        .borders(Borders::ALL)
        .style(Style::default().fg(theme.text).bg(theme.panel_alt))
        .border_style(theme.purple);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let loc = if edit.award.col.is_empty() || edit.award.row == 0 {
        "-".to_string()
    } else {
        format!("{}{}", edit.award.col, edit.award.row)
    };
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(3),
            Constraint::Length(2),
        ])
        .split(inner);
    frame.render_widget(
        Paragraph::new(edit.award.name.as_str())
            .style(Style::default().fg(theme.purple).bg(theme.panel_alt)),
        chunks[0],
    );
    frame.render_widget(
        Paragraph::new(format!("{} · {loc}", empty_dash(&edit.award.sheet)))
            .style(Style::default().fg(theme.muted).bg(theme.panel_alt)),
        chunks[1],
    );
    render_text_input(
        frame,
        chunks[2],
        &edit.input,
        Style::default().fg(theme.text).bg(theme.input_bg),
        Block::default()
            .title(" cell ")
            .borders(Borders::ALL)
            .border_style(theme.purple),
        true,
    );
    frame.render_widget(
        Paragraph::new(
            "Format: Username, Username x2, or Username - detail · Enter save · Esc cancel",
        )
        .style(Style::default().fg(theme.muted).bg(theme.panel_alt))
        .wrap(Wrap { trim: true }),
        chunks[3],
    );
}

fn render_delete_modal(
    frame: &mut Frame<'_>,
    delete: &crate::tui::app::DeleteModal,
    area: Rect,
    theme: &Theme,
) {
    let block = Block::default()
        .title(" Delete Award ")
        .borders(Borders::ALL)
        .style(Style::default().fg(theme.text).bg(theme.panel_alt))
        .border_style(theme.dup);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let cell_user = normalize_username(Some(&delete.award.cell)).unwrap_or_else(|| "?".to_string());
    let viewed = normalize_username(Some(&delete.viewed_username))
        .unwrap_or_else(|| delete.viewed_username.clone());
    let loc = if delete.award.col.is_empty() || delete.award.row == 0 {
        format!("row {}", delete.award.row)
    } else {
        format!("{}{}", delete.award.col, delete.award.row)
    };
    let warning = if cell_user != viewed {
        format!("Typo / similar name: this cell is @{cell_user}, not lookup @{viewed}.")
    } else {
        format!("Remove {} ({loc}) from @{cell_user}?", delete.award.name)
    };

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(1),
            Constraint::Length(3),
            Constraint::Length(1),
        ])
        .split(inner);
    frame.render_widget(
        Paragraph::new(warning)
            .style(Style::default().fg(theme.dup).bg(theme.panel_alt))
            .wrap(Wrap { trim: true }),
        chunks[0],
    );
    frame.render_widget(
        Paragraph::new("Type \"delete\" to confirm")
            .style(Style::default().fg(theme.text).bg(theme.panel_alt)),
        chunks[1],
    );
    render_text_input(
        frame,
        chunks[2],
        &delete.input,
        Style::default().fg(theme.text).bg(theme.input_bg),
        Block::default()
            .title(" confirm ")
            .borders(Borders::ALL)
            .border_style(theme.dup),
        true,
    );
    frame.render_widget(
        Paragraph::new("Enter delete · Esc cancel")
            .style(Style::default().fg(theme.muted).bg(theme.panel_alt)),
        chunks[3],
    );
}

fn render_rename_modal(
    frame: &mut Frame<'_>,
    rename: &crate::tui::app::RenameModal,
    area: Rect,
    theme: &Theme,
) {
    let block = Block::default()
        .title(" Rename Username ")
        .borders(Borders::ALL)
        .style(Style::default().fg(theme.text).bg(theme.panel_alt))
        .border_style(theme.purple);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    match rename.step {
        RenameStep::Name => {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(2),
                    Constraint::Length(3),
                    Constraint::Length(1),
                ])
                .split(inner);
            frame.render_widget(
                Paragraph::new(format!(
                    "Rewrite all {} sheet cell(s) for @{} to the new Roblox username.",
                    rename.cell_count, rename.from
                ))
                .style(Style::default().fg(theme.purple).bg(theme.panel_alt))
                .wrap(Wrap { trim: true }),
                chunks[0],
            );
            render_text_input(
                frame,
                chunks[1],
                &rename.input,
                Style::default().fg(theme.text).bg(theme.input_bg),
                Block::default()
                    .title(" new username ")
                    .borders(Borders::ALL)
                    .border_style(theme.purple),
                true,
            );
            frame.render_widget(
                Paragraph::new("Enter continue · Esc cancel")
                    .style(Style::default().fg(theme.muted).bg(theme.panel_alt)),
                chunks[2],
            );
        }
        RenameStep::Confirm => {
            let new_name = rename.input.value().trim();
            let warning = if rename.existing_new > 0 {
                format!(
                    "@{new_name} already has {} award(s). Overlapping columns will be refused.",
                    rename.existing_new
                )
            } else {
                format!(
                    "Update {} cell(s): @{} → {new_name}. Suffixes (x2, - detail) are kept.",
                    rename.cell_count, rename.from
                )
            };
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(3),
                    Constraint::Length(1),
                    Constraint::Length(3),
                    Constraint::Length(1),
                ])
                .split(inner);
            frame.render_widget(
                Paragraph::new(warning)
                    .style(Style::default().fg(theme.dup).bg(theme.panel_alt))
                    .wrap(Wrap { trim: true }),
                chunks[0],
            );
            frame.render_widget(
                Paragraph::new("Type \"rename\" to confirm")
                    .style(Style::default().fg(theme.text).bg(theme.panel_alt)),
                chunks[1],
            );
            render_text_input(
                frame,
                chunks[2],
                &rename.confirm,
                Style::default().fg(theme.text).bg(theme.input_bg),
                Block::default()
                    .title(" confirm ")
                    .borders(Borders::ALL)
                    .border_style(theme.dup),
                true,
            );
            frame.render_widget(
                Paragraph::new("Enter rename · Esc cancel")
                    .style(Style::default().fg(theme.muted).bg(theme.panel_alt)),
                chunks[3],
            );
        }
    }
}

fn render_assist_modal(
    frame: &mut Frame<'_>,
    assist: &crate::tui::app::AssistModal,
    area: Rect,
    theme: &Theme,
) {
    let title = match assist.step {
        AssistStep::Query => " Clerk Assist ",
        AssistStep::Result => " Clerk Assist Result ",
    };
    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .style(Style::default().fg(theme.text).bg(theme.panel_alt))
        .border_style(theme.purple);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    match assist.step {
        AssistStep::Query => {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(2),
                    Constraint::Length(3),
                    Constraint::Length(1),
                ])
                .split(inner);
            frame.render_widget(
                Paragraph::new(format!(
                    "User @{}
MCAB/MCIB/MCMB grant · others (CIB, CSIB...) just check",
                    assist.username
                ))
                .style(Style::default().fg(theme.muted).bg(theme.panel_alt)),
                chunks[0],
            );
            render_text_input(
                frame,
                chunks[1],
                &assist.input,
                Style::default().fg(theme.text).bg(theme.input_bg),
                Block::default()
                    .title(" award ")
                    .borders(Borders::ALL)
                    .border_style(theme.purple),
                true,
            );
            frame.render_widget(
                Paragraph::new("Enter check · Esc cancel")
                    .style(Style::default().fg(theme.muted).bg(theme.panel_alt)),
                chunks[2],
            );
        }
        AssistStep::Result => {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Min(3), Constraint::Length(1)])
                .split(inner);
            let hint = if assist.can_grant {
                "Enter grant on sheet · Esc cancel · j/k scroll"
            } else {
                "Esc close · j/k scroll"
            };
            frame.render_widget(
                Paragraph::new(assist.report.as_str())
                    .style(Style::default().fg(theme.text).bg(theme.panel_alt))
                    .scroll((assist.scroll, 0))
                    .wrap(Wrap { trim: false }),
                chunks[0],
            );
            frame.render_widget(
                Paragraph::new(hint).style(Style::default().fg(theme.muted).bg(theme.panel_alt)),
                chunks[1],
            );
        }
    }
}

/// Dispatches to whichever face of the Audit modal is currently displayed: the
/// selectable findings list (default), the plain-text report (still available for
/// record-keeping — same export as before, unchanged format), or the transient
/// two-username choice for a `SimilarUsernames` finding.
fn render_audit_modal(frame: &mut Frame<'_>, audit: &mut AuditModal, area: Rect, theme: &Theme) {
    match audit.view.clone() {
        AuditView::List => render_audit_findings_list(frame, audit, area, theme),
        AuditView::Report => render_audit_report_view(frame, audit, area, theme),
        AuditView::ChooseUsername { a, b } => {
            render_audit_choose_username(frame, &a, &b, area, theme)
        }
    }
}

fn render_audit_findings_list(
    frame: &mut Frame<'_>,
    audit: &mut AuditModal,
    area: Rect,
    theme: &Theme,
) {
    let block = Block::default()
        .title(format!(
            " Audit Findings · {} open · {} ",
            audit.list.len(),
            audit.path
        ))
        .borders(Borders::ALL)
        .style(Style::default().fg(theme.text).bg(theme.panel_alt))
        .border_style(theme.purple);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(inner);

    let items: Vec<ListItem<'_>> = if audit.list.is_empty() {
        vec![ListItem::new(Span::styled(
            "No open findings — everything checked out clean.",
            Style::default().fg(theme.muted),
        ))]
    } else {
        audit
            .list
            .rows_for_render()
            .into_iter()
            .map(|row| match row {
                AuditRow::Header(label) => ListItem::new(Span::styled(
                    label,
                    Style::default()
                        .fg(theme.purple)
                        .add_modifier(Modifier::BOLD),
                )),
                AuditRow::Item(finding) => ListItem::new(Span::styled(
                    format!("  {}", describe_finding(finding)),
                    Style::default().fg(theme.text),
                )),
            })
            .collect()
    };

    let list = List::new(items)
        .highlight_style(
            Style::default()
                .fg(theme.text)
                .bg(theme.highlight_bg)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("› ");
    frame.render_stateful_widget(list, chunks[0], &mut audit.list_state);

    frame.render_widget(
        Paragraph::new("↑/↓ j/k move · Enter fix · Tab report view · Esc close")
            .style(Style::default().fg(theme.muted).bg(theme.panel_alt)),
        chunks[1],
    );
}

fn render_audit_report_view(
    frame: &mut Frame<'_>,
    audit: &mut AuditModal,
    area: Rect,
    theme: &Theme,
) {
    let block = Block::default()
        .title(format!(" Audit Report · {} ", audit.path))
        .borders(Borders::ALL)
        .style(Style::default().fg(theme.text).bg(theme.panel_alt))
        .border_style(theme.purple);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(inner);
    let visible_height = chunks[0].height as usize;
    let max_scroll = audit.lines.len().saturating_sub(visible_height) as u16;
    let scroll = audit.scroll.min(max_scroll);
    audit.scroll = scroll;

    let lines = audit
        .lines
        .iter()
        .map(|line| Line::from(Span::styled(line.clone(), Style::default().fg(theme.text))))
        .collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(lines)
            .style(Style::default().fg(theme.text).bg(theme.panel))
            .scroll((scroll, 0))
            .wrap(Wrap { trim: false }),
        chunks[0],
    );
    frame.render_widget(
        Paragraph::new("↑/↓ j/k scroll · PgUp/PgDn · Tab findings list · Esc close")
            .style(Style::default().fg(theme.muted).bg(theme.panel_alt)),
        chunks[1],
    );
}

fn render_audit_choose_username(
    frame: &mut Frame<'_>,
    a: &str,
    b: &str,
    area: Rect,
    theme: &Theme,
) {
    let block = Block::default()
        // Critique follow-up: this was the one dialog title in sentence case rather than Title
        // Case (DESIGN.md's Panel/Dialog Title Casing Rule) — every other modal/dialog title
        // (" Rename Username ", " Delete Award ", etc.) already followed it.
        .title(" Similar Usernames — Which Is The Typo? ")
        .borders(Borders::ALL)
        .style(Style::default().fg(theme.text).bg(theme.panel_alt))
        .border_style(theme.purple);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let lines = vec![
        Line::from(Span::styled(
            format!("1  @{a}"),
            Style::default().fg(theme.text),
        )),
        Line::from(Span::styled(
            format!("2  @{b}"),
            Style::default().fg(theme.text),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "Press 1 or 2 to pick the account to rename · Esc back to list",
            Style::default().fg(theme.muted),
        )),
    ];
    frame.render_widget(
        Paragraph::new(lines).style(Style::default().fg(theme.text).bg(theme.panel)),
        inner,
    );
}

fn award_item(row: &VisibleAward, theme: &Theme) -> ListItem<'static> {
    let loc = if row.award.row == 0 {
        String::new()
    } else {
        format!("  · row {}", row.award.row)
    };
    let style = if row.warning {
        Style::default().fg(theme.dup).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme.text)
    };
    // Critique follow-up: color + bold alone gave a clerk on an adjusted color scheme (or one
    // just scanning fast) no non-color anchor for exactly the finding that matters most — a plain
    // text tag, not a symbol/emoji, matches this TUI's existing text-first voice (no icons
    // anywhere else in it) and avoids any terminal-width surprise a wide glyph could introduce.
    let name = if row.warning {
        format!("dup · {}{loc}", row.award.name)
    } else {
        format!("{}{loc}", row.award.name)
    };
    ListItem::new(Line::from(Span::styled(name, style)))
}

fn candidate_item(def: &AwardDef, theme: &Theme) -> ListItem<'static> {
    ListItem::new(Line::from(vec![
        Span::styled(
            format!("[{}] ", category_label(&def.category)),
            Style::default().fg(theme.purple),
        ),
        Span::styled(def.base_name.clone(), Style::default().fg(theme.text)),
    ]))
}

fn panel_block(title: &'static str, border: Color, theme: &Theme) -> Block<'static> {
    Block::default()
        .title(title)
        .borders(Borders::ALL)
        .style(Style::default().fg(theme.text).bg(theme.panel))
        .border_style(border)
}

fn focus_border(app: &App, focus: FocusArea, theme: &Theme) -> Color {
    if app.focus == focus && app.modal.is_none() {
        theme.purple
    } else {
        theme.border
    }
}

fn label_style(theme: &Theme) -> Style {
    Style::default().fg(theme.purple)
}

fn value_style(theme: &Theme) -> Style {
    Style::default().fg(theme.text).add_modifier(Modifier::BOLD)
}

fn empty_dash(value: &str) -> String {
    if value.is_empty() {
        "-".to_string()
    } else {
        value.to_string()
    }
}

/// Render a bordered `tui_input::Input` with horizontal scroll and a visible caret.
///
/// Ratatui hides the terminal cursor unless `set_cursor_position` is called after draw.
fn render_text_input(
    frame: &mut Frame<'_>,
    area: Rect,
    input: &Input,
    style: Style,
    block: Block<'_>,
    show_cursor: bool,
) {
    // Keep 2 columns for borders and 1 so the caret can sit past the last char.
    let width = area.width.max(3).saturating_sub(3) as usize;
    let scroll = input.visual_scroll(width);
    frame.render_widget(
        Paragraph::new(input.value())
            .style(style)
            .scroll((0, scroll as u16))
            .block(block),
        area,
    );
    if show_cursor && area.width >= 3 && area.height >= 3 {
        let x = input.visual_cursor().max(scroll) - scroll + 1;
        frame.set_cursor_position((area.x + x as u16, area.y + 1));
    }
}

fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let width = width.min(area.width.saturating_sub(2)).max(1);
    let height = height.min(area.height.saturating_sub(2)).max(1);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    Rect {
        x,
        y,
        width,
        height,
    }
}
