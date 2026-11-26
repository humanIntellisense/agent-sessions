# sessions

A keyboard-only terminal app for running several Claude Code sessions on one machine and reaching them over SSH from a phone or a laptop.

Each session is Claude Code running in its own folder inside a dedicated tmux server, with Remote Control on, so it also shows up in the Claude mobile app. Sessions come back after a reboot, resuming the same conversation. `sleep` pauses every session, has each one write hand-off notes, and closes them; next time they start with a clean context from those notes.

Works on any Linux distribution and on macOS. Needs only **tmux** (3.0 or later) and **Claude Code**.

## Install

```sh
# build (or download a release binary)
cargo build --release
cp target/release/sessions ~/.local/bin/

sessions install
```

`install` writes its config and sets up restore at boot:

| System | Restore runs | How |
|---|---|---|
| Linux with systemd | at boot, before anyone logs in | user service `sessions-restore.service` + `loginctl enable-linger` |
| Linux without systemd | at boot | `@reboot` line in your crontab |
| macOS | when you log in | LaunchAgent `dev.sessions.restore` |

On macOS Claude Code keeps its sign-in in the login Keychain, which stays locked until you log in. Turn on automatic login if you want sessions back right after a reboot.

If linger can't be enabled without root, `install` prints the `sudo loginctl enable-linger <you>` command to run.

## Use

Run `sessions` to open the list:

```
 sessions                         2 need you
 server-admin  ✻ 48k                     2m     ← selected (darker band)
 ~/infra                 ● waiting feedback
 backup-scripts  ✻ 12k                  14m
 ~/scripts                       ✓ finished
 api-refactor  ✻ 103k                   now
 ~/dev/api                        ⠹ working
 ── server-admin ──────────────────────────
 ❯ Allow bash: systemctl restart nginx?
 ↵ attach  n new  r rename  d delete  ? help
```

Each session is a two-line tab: name, Claude, current context size in tokens, and time since the last change; then the folder and the status.
● waiting feedback (a permission or a question) · ✓ finished, ready for the next task · ⠹ working (animated) · ○ stopped · z asleep.
"Need you" counts ● and ✓. On a phone the list shows up to 5 tabs (scroll for more) with a live preview of the selected session below it; terminals 100 columns or wider show the preview on the right.

| Key | Action |
|---|---|
| j/k, ↑/↓ | move |
| Enter | attach (starts it first if stopped) |
| 1–9 | attach to row N |
| **Ctrl+Q** | inside a session: back to the list |
| n | new session: folder → name → optional first task |
| r | rename |
| d | delete (confirm with y) |
| s / S | start a stopped session: resume / fresh conversation; `s` on an asleep one wakes it |
| z / Z | sleep the selected session / all sessions (confirm with y) |
| / | filter by name |
| ? | help |
| q | quit the list (sessions keep running) |

In the new-session screen, ↑/↓ or 1–9 pick a recent folder; typing goes into the path field, and Tab completes folder names.

The first time Claude Code runs in a folder it asks whether you trust it. That session shows as ● "Claude asks whether you trust this folder"; attach and answer.

### Commands

```
sessions new <name> [--dir D] [--prompt P] [--attach]
sessions ls
sessions attach <name>
sessions restore [--wait-network]
sessions sleep [name…]
sessions wake [name…]
sessions install
sessions uninstall [--purge]
```

### Sleep and wake

`sessions sleep` (or `Z` in the list) interrupts sessions that are working, asks each to write hand-off notes (goal, done, in progress, next steps, open questions, relevant files), and closes them. Notes are kept in `~/.local/state/sessions/handoffs/<session>/` (last 5 per session).

On the next start (at boot, `s`, or `sessions wake`) each session begins a fresh conversation that reads its notes. Sessions that were mid-task continue the work; the others read the notes and wait for you. A session that failed to write notes in 5 minutes resumes its old conversation instead.

## Files

- `~/.config/sessions/sessions.json`: saved sessions
- `~/.config/sessions/tmux.conf`: config for the dedicated `tmux -L sessions` server (your own tmux is untouched)
- `~/.config/sessions/claude-hooks.json`: hooks passed to Claude with `--settings`, only for these sessions (your `~/.claude/settings.json` is untouched)
- `~/.local/state/sessions/`: status files, hand-offs, `hook.log`

`XDG_CONFIG_HOME` and `XDG_STATE_HOME` are honoured.

## Uninstall

```sh
sessions uninstall           # remove restore at boot and generated files, keep saved sessions
sessions uninstall --purge   # also delete saved sessions and hand-off notes
```
