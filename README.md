# Awards TUI

Terminal UI to look up and edit awards in the [Decorations Database](https://docs.google.com/spreadsheets/d/1e_AqHIGrGdfNSgoHt6kLV89E6LADJmlZzhfRAUXo0wY/edit?gid=1248532695#gid=1248532695) Google Sheet.

Tabs used: **Badges Database**, **Ribbons Database**, **Foreign Awards Database**.

**Primary entrypoint (v2):** Rust binary (`awards-tui`) — Ratatui purple layout with Actions / Awards tabs / Detail.

## Install

### From source

Requires a recent [Rust toolchain](https://rustup.rs/).

```bash
git clone https://github.com/codythebeast89/awards-tui.git
cd awards-tui
cargo install --path crates/awards-tui
```

Or run without installing: `cargo run -p awards-tui --release`

### cargo-binstall

After a `v*` GitHub release (Linux/macOS assets):

```bash
cargo binstall --git https://github.com/codythebeast89/awards-tui awards-tui
```

Release tarballs are named `awards-tui-<rust-target>.tar.gz` (see `[package.metadata.binstall]`).

### Homebrew (tap)

This repo includes `Formula/awards-tui.rb` so the GitHub repo can be used as a tap:

```bash
brew tap codythebeast89/awards-tui https://github.com/codythebeast89/awards-tui
brew install codythebeast89/awards-tui/awards-tui
# or: brew install --HEAD codythebeast89/awards-tui/awards-tui
```

## Setup (write access)

Credentials are resolved from:

1. `AWARDS_ROOT` (if set)
2. The current directory (when it contains `award_columns.json`, `credentials.json`, `token.json`, etc.)
3. `~/.config/awards-tui/` (created for installed binaries via binstall/Homebrew)

A Google **API key alone cannot edit** the sheet. Use OAuth as your Logistics Clerk Google account (or a service account shared on the sheet).

1. In [Google Cloud Console](https://console.cloud.google.com/): create/select a project → enable **Google Sheets API**.
2. **APIs & Services → Credentials → Create credentials → OAuth client ID → Desktop app**.
3. Download the JSON and save it as `credentials.json` in this folder (see `credentials.example.json`).
4. Log in (browser opens):

```bash
awards-tui --login
# or: cargo run -p awards-tui --release -- --login
```

That writes `token.json` (gitignored). Check status with `awards-tui --auth-status`.

**Service account alternative:** place `service_account.json` in the project folder and share the Decorations spreadsheet with that service account email as Editor.

## Run

```bash
awards-tui
```

Purple dark layout: username bar, fixed **Actions** pane, tabbed **Awards** list, **Detail** pane.

### TUI keys

| Key | Action |
|-----|--------|
| Enter (in username) | Look up username |
| a | Add award for current user |
| p / Paste | Paste a forwarded Discord request (badge/ribbon) and pre-fill Add from it |
| e | Edit selected award cell |
| d | Delete selected award (type `delete` to confirm) |
| n | Rename current user across all sheet cells (type `rename` to confirm) |
| c / Assist | Clerk assist: check award request (MCAB/MCIB/MCMB); Enter to grant if eligible |
| ? | Show the full keybinding reference screen |
| F5 / Ctrl+R | Refresh sheet data |
| Tab | Cycle focus |
| Ctrl+Q | Quit |
| Esc | Cancel modal / close audit browser |

Actions → **Paste** opens a buffer for a Logistics Clerk to paste the raw text of a badge/ribbon
request manually forwarded from Discord (e.g. `ROBLOX Username: ...` / `Badge Requested: ...`).
Press Enter to submit: a recognized username and a confidently-matched award land you straight in
the existing Add flow's award-detail step, pre-filled (including a trailing repeat/count indicator
like `x1`); an unmatched or ambiguous award instead opens the normal searchable award picker
pre-filled with that text; a missing or unrecognized username keeps the paste buffer open with an
inline message so you can correct and resubmit. This never fetches, opens, or otherwise processes
whatever the pasted text names as proof — you still check that yourself, exactly as before — and
every write still goes through the same OAuth-gated path the manual Add flow already uses.

Actions → **Audit** opens a selectable findings list (also writes the plain-text report to
`audits/audit-*.txt`, unchanged, for record-keeping). Findings are grouped by the username
involved. In the findings list: ↑/↓ or j/k, PgUp/PgDn to move, **Enter** to jump straight into
the matching fix (Delete for a duplicate row, Edit for a malformed cell, or a 1/2 username choice
then Rename for similar usernames — an unparseable cell has no direct fix and stays listed for
manual review), **Tab** to switch to the plain-text report view, Esc to close. In the report view:
↑/↓ or j/k, PgUp/PgDn, Home/End, Tab back to the findings list, Esc to close. Fixing a finding
writes through the same OAuth-gated live-sheet path as the regular Edit/Delete/Rename actions and
re-checks the audit locally afterward, so a resolved finding drops off the list without a manual
re-run; Esc while fixing a finding returns to the findings list instead of closing everything.

Award tabs: All / Badges / Ribbons / Foreign / Duplicates/Typos. Duplicates and typos appear in **red** on **All**.

### Theme / config

Optional TOML (see `awards-tui.example.toml`). First match wins:

1. `AWARDS_TUI_CONFIG`
2. `./awards-tui.toml`
3. `~/.config/awards-tui/config.toml`

```toml
[theme]
bg = "#0c0c0f"
purple = "#a78bfa"
dup = "#f87171"
```

### CLI

```bash
awards-tui SomeUsername
awards-tui --audit
awards-tui --audit-out ~/Desktop/decorations-audit.txt
awards-tui SomeUsername --add "Army Service" --suffix "x2"
awards-tui SomeUsername --edit "Army Service" --cell "SomeUsername x2"
awards-tui SomeUsername --delete "Army Service"
awards-tui OldUsername --rename NewUsername
awards-tui MaoZhuuDong --check MCAB
awards-tui MaoZhuuDong --grant MCAB
awards-tui SomeUser --check MCIB
awards-tui SomeUser --grant MCMB
awards-tui --login
awards-tui --auth-status
```

## Notes

- Lookups use the public CSV export (no credentials required).
- Add/edit/delete/rename use the Sheets API and require OAuth or a service account.
- **Clerk Assist** (`--check` / `--grant`, or Actions → Assist / `c`): eligibility for master combat badges (**MCAB**←ESB+CAB, **MCIB**←EIB+CIB, **MCMB**←EFMB+CMB). Prints Discord reminders; `--grant` / Enter writes the sheet. You still forward/deny in Discord yourself. Typing any other abbreviation or name fragment (e.g. **CIB**, **CAB**, **CMB**, **CSIB**, "ranger") instead runs a read-only lookup: it reports whether the user already holds a matching award, so you can log deployments (CIB/CAB/CMB, any earned CSIB, etc.) without hunting through someone's full award list by eye.
- **Rename** rewrites every cell for a user (`OldName --rename NewName` or Actions → Rename / `n`), keeping suffixes like `x2` and `- detail`. The new name must be a bare Roblox username. Overlapping columns on the live sheet are refused.
- Delete clears the award cell and **shifts that column up** so no blank hole is left.
- Award cells are written like `Username`, `Username x2`, or `Username - detail`.
- Sheet row numbers include CSV→live offsets: Badges **+6**, Ribbons **+8**, Foreign Awards **+7**. When logged in, lookup reconciles mid-sheet lag against the live sheet.
- Shared config: `award_columns.json`, `credentials.json`, `token.json` (repo cwd, `AWARDS_ROOT`, or `~/.config/awards-tui/`).
- **Do not commit** `credentials.json`, `token.json`, or `service_account.json`.

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md) for test/clippy expectations and GPG-signed commit setup.

```bash
cargo test --workspace
cargo clippy --workspace -- -D warnings
```

## License

MIT — see [LICENSE](LICENSE).
