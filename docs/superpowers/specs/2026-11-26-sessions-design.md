# sessions — design

Date: 2026-11-26

## Intent

The user runs several Claude Code sessions on one Linux machine. Today each
lives in a named GNU `screen` started in its project folder; inside, Claude Code
is renamed and has Remote Control enabled, a task is given, and the screen is
detached. Most of the time the user follows and answers these sessions from the
Claude Android app. For harder interaction they VPN + SSH in from Termius on a
phone (or from a laptop) and attach to the screen.

`sessions` replaces the manual screen routine with a **keyboard-only TUI that is
comfortable over SSH on a phone**, and makes the set of sessions **survive a
machine restart**. herdr (github.com/herdrdev/herdr) covers similar ground but
was too mouse-oriented to be usable from Termius.

The three jobs the main screen must make fast, in the user's words: *see which
sessions need my input, attach to one, and create a new session easily.*

## Goals

- List all managed sessions with live status, sessions needing input first.
- Attach to a session with one key; return to the list with **Ctrl+Q**.
- Create a session in a few keystrokes: folder, name, optional first task.
  It starts with Remote Control on and the chosen name, so it shows up in the
  Android app immediately.
- Rename and delete sessions.
- After a reboot, every saved session is recreated automatically: same name,
  same folder, Remote Control on, **resuming the same conversation** (decided:
  resume, not fresh; no automatic "continue" prompt — the session waits for
  the user).
- Usable on a ~45-column phone terminal and on a full laptop terminal.
- **Sleep / wake** (requested by the user): one command pauses all running
  Claude sessions, has each write hand-off notes, and closes them. On the next
  start each comes back with a **clear context** and continues from its
  hand-off (see "Sleep and wake").

## Non-goals

- Managing multiple machines from one client (the app runs on the host; the
  user SSHes in and runs `sessions`).
- Mouse support.
- Agents other than Claude Code.
- Native Windows (tmux does not run there; WSL users run the Linux build).
- Managing or importing existing `screen` sessions.
- Automatically continuing interrupted work after a reboot.

## Anti-goals (failure even if it "works")

- Core actions that need Ctrl/Alt chords other than Ctrl+Q (awkward in Termius).
- A session silently disappearing after a reboot. If restore fails, the session
  must still be listed, marked as stopped with the reason.
- Modifying the user's global `~/.claude/settings.json` or their own tmux
  setup/config.

## Constraints

- **Platforms: any Linux distribution and macOS** (decided by the user).
  Developed on Fedora. User-level install, no root required for normal use.
- Release builds *(Claude's call)*: static musl binaries for
  `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl` (no glibc
  dependency, so one file runs on Fedora, Debian, Ubuntu, Arch, Alpine…), plus
  `x86_64-apple-darwin` and `aarch64-apple-darwin`.
- Runtime requirements: only tmux and Claude Code. If tmux is missing,
  `sessions` says so and suggests the install command for the detected
  distro / Homebrew on macOS.
- No Linux-only APIs in the core: config and state paths are
  `~/.config/sessions/` and `~/.local/state/sessions/` on both platforms
  *(Claude's call: predictable when working over SSH; honour
  `XDG_CONFIG_HOME` / `XDG_STATE_HOME` if set)*.
- Available: tmux 3.8, Claude Code 2.1.332. Rust toolchain to be installed via
  rustup (user-level).
- Claude Code CLI flags confirmed on this version (`claude --help`):
  `--remote-control [name]`, `-n/--name <name>`, `--session-id <uuid>`,
  `-r/--resume <id>`, `--settings <file-or-json>`, and a positional initial
  prompt.
- Terminals over SSH/Termius may lack the Kitty keyboard protocol; rely only on
  plain keys, arrows, Enter, Esc, Tab, Ctrl+Q.

## Approaches considered

1. **Rust + ratatui, driving tmux via its CLI — chosen.** The user asked for
   Rust or C++; Rust gives one static binary with no runtime, mature TUI
   library, easy JSON/CLI/process handling.
2. **Go + Bubble Tea.** Equivalent single-binary benefits; Claude's initial
   pick, set aside for the user's language preference.
3. **C++ + FTXUI.** Possible, but more build friction, fewer ready libraries,
   more crash risk; no requirement needs it.
4. Python + Textual (runtime dependency fragile for a boot-time restore) and
   forking claude-tmux (lacks Remote Control, restore and create flow) were
   dropped. A bash+fzf script was dropped as too awkward for live status and
   forms.

tmux is used instead of screen as the backend because it is scriptable
(list/create/kill sessions, capture pane text for previews, per-session config).

## Design

### Components (one binary, subcommands)

| Command | Purpose |
|---|---|
| `sessions` | the TUI |
| `sessions new <name> [--dir D] [--prompt P]` | create without the TUI |
| `sessions ls` | plain list with status (scriptable) |
| `sessions attach <name>` | attach directly |
| `sessions restore` | start every saved session that is not running (boot); sleeping sessions are woken |
| `sessions sleep [name…]` | pause, write hand-offs, close (all running sessions if no names) |
| `sessions wake [name…]` | start sleeping sessions from their hand-offs (all if no names) |
| `sessions hook <event>` | internal: called by Claude Code hooks, records status |
| `sessions install` | one-time setup: config dir, tmux conf, hooks settings file, autostart (per platform, see Restore) |
| `sessions uninstall` | remove autostart and generated files (keeps sessions.json unless `--purge`) |

### tmux isolation

All sessions run on a dedicated tmux server: `tmux -L sessions -f
~/.config/sessions/tmux.conf` (same on Linux and macOS; tmux ≥ 3.0 assumed). That config (written by `install`) contains at
least:

- `bind -n C-q detach-client` — Ctrl+Q returns to the TUI.
- status line showing `<name>  ^Q back to sessions`.
- mouse off, generous scrollback.

The user's own tmux (if any) is untouched. When attaching, `TMUX` is unset in
the child environment so attaching works even if `sessions` itself runs inside
another tmux.

### Session record

`~/.config/sessions/sessions.json` (written atomically: temp file + rename):

```json
{ "sessions": [
  { "id": "immutable-uuid", "name": "server-admin", "dir": "/home/u/infra",
    "claude_session_id": "uuid", "created_at": "...",
    "last_restore_error": null,
    "sleep": null } ],
  "recent_dirs": ["/home/u/infra", "..."] }
```

`id` is generated once at creation and never changes; it keys status files and
is what hooks use to find their session (names can be renamed). Name rules:
unique, `[A-Za-z0-9._-]+` (safe as tmux session name).

### Creating a session

1. Generate `id` and a Claude session UUID; save the record first (so it can be restored even if
   creation is interrupted).
2. Start:
   `tmux -L sessions new-session -d -s <name> -c <dir> -e SESSIONS_ID=<id>
   -- claude --session-id <uuid> -n <name> --remote-control <name>
   --settings ~/.config/sessions/claude-hooks.json [<first prompt>]`
3. Add `dir` to the front of `recent_dirs` (cap ~20).

The command runs via the user's login shell (`$SHELL -lc`) so `PATH` contains
`claude` even under systemd.

### Tracking the conversation ID and status (Claude Code hooks)

`~/.config/sessions/claude-hooks.json` is passed with `--settings`, so hooks
apply only to managed sessions. Every hook runs `sessions hook <event>`, which
reads the hook JSON from stdin, uses `$SESSIONS_ID` to know which session it
is (exits 0 silently if unset or unknown), and must finish fast and never block Claude.

| Hook event | Effect |
|---|---|
| SessionStart | update `claude_session_id` in sessions.json (covers `/clear` producing a new ID); status → done |
| UserPromptSubmit, PreToolUse, PostToolUse | status → working |
| Notification | permission/question notifications: status → waiting, store the message text. The idle notification (~1 min idle at the prompt) is ignored — the session is already done |
| Stop | status → done |
| SessionEnd | status → stopped |

Status lives in `~/.local/state/sessions/status/<id>.json`
(`{state, message, updated_at}`), written atomically, separate from the durable
config so frequent writes never risk sessions.json.

Additionally, the TUI polls `tmux -L sessions list-sessions` (~1 s); a saved
session with no tmux session is shown as **stopped** regardless of the status
file.

### Restore after reboot

`install` detects the platform and sets up autostart, printing which method
it chose:

- **Linux with systemd** (user manager reachable via `systemctl --user`):
  write `~/.config/systemd/user/sessions-restore.service` (`Type=oneshot`,
  `ExecStart=<binary> restore`, `WantedBy=default.target`, ordered
  `After=network-online.target` / `Wants=network-online.target` so Remote
  Control can connect), enable it, and run `loginctl enable-linger $USER` so it
  runs at boot without a login (print the command if it needs privileges).
- **Linux without systemd** (OpenRC, runit, s6, …): add a `@reboot` line to the
  user's crontab running `<binary> restore --wait-network`. If no cron is
  available, print instructions instead of failing.
- **macOS**: write a LaunchAgent
  `~/Library/LaunchAgents/dev.sessions.restore.plist` (`RunAtLoad`,
  `ProgramArguments=[<binary>, restore, --wait-network]`) and load it with
  `launchctl bootstrap gui/$UID`. *(Claude's call: a LaunchAgent runs at user
  login rather than at boot. Claude Code on macOS keeps its sign-in in the
  login Keychain, which is locked until the user logs in, so a boot-time
  daemon would likely fail to authenticate. The doc and `install` output say
  that on macOS restore happens at login — enabling automatic login gives
  boot-time behaviour.)*
- `--wait-network`: wait (up to ~2 min) until the Anthropic API host
  resolves/connects before starting sessions; used where the init system
  can't order on network.
- `restore`: for each record without a running tmux session, start it as in
  "Creating", but with `--resume <claude_session_id>` instead of
  `--session-id` and no prompt.
- **Interrupted marker** *(Claude's call)*: before restoring, `restore` reads
  each session's last saved status; if it was working or waiting, it sets
  `interrupted: true` in the status file. The SessionStart hook preserves the
  flag; the TUI shows the row as `✓ done · interrupted`; the flag clears on
  the next UserPromptSubmit. So the user can see which sessions were cut off
  mid-task.
- **Remote Control check** *(Claude's call)*: a session whose tmux session is
  alive counts as restored. Verifying the Remote Control connection itself is
  best-effort, left to the builder (e.g. inspecting the pane for Claude's
  Remote Control indicator); if detected as not connected, show a warning on
  the row rather than marking it stopped.
- If resume fails (Claude exits quickly, e.g. conversation missing), record
  `last_restore_error`, leave the session stopped and visible. The user can
  press `s` to retry or `S` to start fresh in the same folder (new UUID).
- The TUI does not auto-restore on launch; it shows stopped sessions and `s`
  starts one (same code path as restore).
- If Claude exits normally, its tmux session ends; the record stays and the
  session shows as stopped until started again.

### Sleep and wake

**Sleep** (`sessions sleep`, or in the TUI `z` for the selected session /
`Z` for all, each with a `y` confirmation). Runs on all target sessions in
parallel:

1. **Pause.** If a session is *working*, interrupt it (send Esc via
   `tmux send-keys`). If it is *waiting* on a permission prompt or question,
   cancel the prompt (Esc). Remember `was_working = true` for both cases;
   sessions that were *done* get `was_working = false`. Wait until the session
   is idle at its prompt (builder decides detection: hook status and/or pane
   inspection; bounded wait).
2. **Hand-off.** Type a fixed hand-off prompt into the session (use a tmux
   paste buffer for multi-line text). It asks Claude to write notes to a path
   the app chooses, covering: goal, what's done, what's in progress, next
   steps, open questions/decisions, relevant files/commands. Path *(Claude's
   call)*: `~/.local/state/sessions/handoffs/<id>/<YYYY-MM-DD-HHMMSS>.md` —
   outside the project so it never lands in git. Keep the last 5 per session.
3. **Wait** for the Stop hook and check the file exists and is non-empty.
   Timeout *(Claude's call)*: 5 minutes per session.
4. **Close.** Send `/exit`; if the tmux session is still alive after ~10 s,
   `kill-session`.
5. **Record** in the session's `sleep` field:
   `{ "slept_at", "handoff_path", "was_working", "handoff_ok" }`. Status →
   **asleep**.
6. Print / show a summary: `5 asleep, 1 without hand-off`.

If the hand-off failed (timeout, empty file), the session is still closed but
`handoff_ok = false`; on wake it falls back to the normal **resume** path
(`--resume <claude_session_id>`) so nothing is lost.

Sessions already stopped when sleep runs are left untouched.

**Wake** (at boot via `restore`, `s` on an asleep row, or `sessions wake`):
for a session with `sleep.handoff_ok = true`, generate a new Claude session
UUID and start **fresh** (`--session-id <new>`, not `--resume`), same folder,
name and Remote Control, with an initial prompt that depends on
`was_working` (decided by the user: continue only the ones that were
mid-task):

- `was_working = true`: "Read your hand-off notes at <path> and continue the
  task from where it was left."
- `was_working = false`: "Read your hand-off notes at <path> for context. Do
  not start any work; wait for instructions."

`claude_session_id` is updated to the new UUID; `sleep` is cleared once the
SessionStart hook confirms the new session. The old conversation stays in
Claude's history. A reboot after `sleep` therefore wakes everything from
hand-offs; a reboot without `sleep` uses the normal resume path.

**Status/UI**: new state **asleep** (glyph `z`), sorted with stopped at the
bottom; row shows `z asleep · hand-off` or `z asleep · no hand-off`. The
interrupted marker does not apply to woken sessions.

### Attaching and returning

Enter (or `1`–`9`) on a session: the TUI leaves the alternate screen / raw
mode, runs `tmux -L sessions attach -t <name>` as a child and waits. Ctrl+Q
detaches → child exits → the TUI restores itself and refreshes. A stopped
session is started first, then attached.

### Main screen

**"Needs you"** (decided by the user) means *any session where the next move
is the user's*: both **waiting** (blocked on a permission request or a
question) and **done** (finished, ready for the next task). The header count
is waiting + done. Sort: waiting → done → working → stopped/asleep, so blockers still
come first within the "needs you" group; within a group, most recently
changed first. Each row: status glyph, name, shortened dir, age of last status
change; waiting rows show the notification message on a second line.

Phone width (< ~80 columns), single column:

```
 sessions                        3 need you
 ⚠ server-admin    ~/infra        2m
   "Allow bash: systemctl restart nginx?"
 ⚠ blog-redesign   ~/www/blog     8m
   "Which color scheme do you prefer?"
 ✓ backup-scripts  ~/scripts     14m
 ● api-refactor    ~/dev/api      now
 ─────────────────────────────────────────
 ↵ attach  n new  r rename  d delete  ? help
```

Wide terminals (≥ ~100 columns): the list on the left, and on the right a
preview of the selected session's last screenful (`tmux capture-pane -p`),
refreshed with the poll.

Glyphs: ⚠ waiting, ✓ done, ● working, ○ stopped, z asleep. Use colour too, but stay
readable without it.

### Keys

| Key | Action |
|---|---|
| j/k, ↑/↓ | move |
| Enter | attach (start first if stopped) |
| 1–9 | attach to the Nth row |
| n | new session |
| r | rename |
| d | delete (confirm with `y`) |
| s / S | start stopped session (resume / fresh); `s` on an asleep session wakes it |
| z / Z | sleep selected session / all sessions (confirm `y`) |
| / | filter by name |
| ? | help |
| q | quit the TUI (sessions keep running) |
| Ctrl+Q | (inside a session) back to the list |

### New-session flow (`n`)

1. **Folder**: list of `recent_dirs` (j/k + Enter), plus a path input with Tab
   completion. Must exist.
2. **Name**: prefilled with the folder's basename (made unique, sanitised);
   editable.
3. **First task**: optional multiline-free single text input; empty = none.
4. Create, then ask: attach now (Enter) or back to list (Esc).

Esc at any step goes back one step / cancels.

### Rename (`r`)

Validate the new name; `tmux rename-session`; update sessions.json. Hooks
keep working because they key on the immutable `id`.

To make the Android app show the new name, `/rename <new>` is typed into the
pane with `tmux send-keys` **only when the session is done (idle at the
prompt)** *(Claude's call)* — never while working or waiting, where the keys
could garble input or answer a prompt. Otherwise the record stores
`pending_rename`, which is applied on the next Stop hook (by the hook
command) or, if the session is stopped, by passing the new name at the next
start.

### Delete (`d`)

Confirm, `tmux kill-session`, remove the record and status file. Claude's own
conversation history is left alone.

## Left to the builder

- Crate choices (ratatui + crossterm, serde, clap, uuid, etc.), code
  structure, test strategy (a fake `claude` script on PATH for tmux
  integration tests is suggested).
- Exact colours, poll interval, column breakpoints, age formatting.
- Verifying the macOS Keychain assumption on a real Mac; if Claude
  authenticates fine from a boot-time LaunchDaemon with `UserName`, prefer
  that.
- Exact wording of the hand-off and wake prompts (must include the fields
  listed above and the exact file path).
- How to detect "idle at the prompt" after an interrupt during sleep.
- How to detect a "failed resume" (e.g. tmux session gone within N seconds).
- Exact hook JSON parsing details — verify field names against the installed
  Claude Code version.
- Whether `--remote-control <name>` alone sets the display name or `-n` is
  also needed; keep whichever works.
