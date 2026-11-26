# TUI tabs and phone preview — design

Date: 2026-11-26. Small change to the list screen of `sessions` (see 2026-11-26-sessions-design.md).

## Why

On a phone (Termius, portrait) the preview pane never appears, and the one-line rows are hard to scan. The user wants each session to read like a tab, with its status at a glance, and the preview below the list.

## Decisions (user)

- Phone layout: list on top, max **5** sessions visible, scroll for more; the preview fills the rest **below** the list.
- Each session is a **2-line tab** (no border; rounded corners were considered and dropped):
  - line 1: session name (**green**), Claude icon, token count, time
  - line 2: path (**purple**), status text
- Status icon and status text share a colour: **✓ finished**, **spinner working**, **orange ● waiting feedback**.
- Standard background; selected tab = slightly **darker** band. Colours from the user's screenshot (Catppuccin Mocha).
- Tokens = **current context size** (option A).

## Design

- Breakpoint: width < 100 → stacked (header, tabs, preview, footer); ≥ 100 → unchanged side-by-side.
- Stacked: tabs visible = min(5, rows, as many as fit while leaving the preview ≥ 8 rows; at least 1).
- Tab line 1: `name` (#a6e3a1, bold) · `✻` (Claude orange #d97757) · tokens (`48k`, `1.2M`, `–` if unknown) · age right-aligned.
- Tab line 2: dir (#cba6f7) · right-aligned `glyph status` + tags (`· interrupted`, `· hand-off`, `· no hand-off`) or the restore error.
  - finished ✓ green #a6e3a1 · working braille spinner blue #89b4fa · waiting ● orange #fab387 · stopped ○ / asleep z grey #6c7086.
  - The waiting message is no longer a row line; it is visible in the preview.
- Background #1e1e2e for the whole screen; selected tab both lines #181825 full width. Text #cdd6f4.
- Tokens: SessionStart hook input carries `transcript_path`; stored in the status file (kept across status updates). On refresh read the last ≤ 256 KB of the transcript, take the last assistant message's `message.usage` and sum `input_tokens + cache_creation_input_tokens + cache_read_input_tokens + output_tokens`.
- Redraw every 250 ms (spinner frame = time-based); data + preview refresh every 1 s.
- Unchanged: keys, attach/Ctrl+Q, new/rename flows, `sessions ls`.

## Approaches considered

- Bordered (rounded/square) boxes per tab — 4 rows per tab; dropped by the user.
- Powerline pill caps — needs a Nerd Font; dropped.
- Plain 2-line tabs with a darker selection band — chosen.
