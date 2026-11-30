# Session kinds: Codex and plain shell — design

Date: 2026-11-30 · Status: draft, awaiting approval

## Intent

Today every managed session runs Claude Code. The user wants two more kinds of session in the
same list, reachable the same way (SSH/phone → `sessions` TUI → tab → attach):

1. **Codex** — the OpenAI Codex CLI, working as much like a Claude session as Codex allows.
2. **Shell** — a plain login shell (zsh) in a folder on this machine, no AI.

Sessions on *remote* hosts (`ssh user@host` tabs) are explicitly out of scope for now; the
user will explore them later. Nothing here should make that harder (the "kind" field is the
natural place for a future `ssh` kind).

## Goals

- `n` (new session) can create a Claude, Codex or shell session; Claude stays the fast path.
- `sessions new --kind codex|shell` does the same from the CLI.
- Codex sessions show working / waiting / done like Claude ones, survive a reboot (resume the
  same conversation) and support sleep/wake hand-off.
- Shell sessions start in their folder, show whether something is running in them, and come
  back (as a fresh shell in the same folder) after a reboot.
- Existing `sessions.json` files keep working unchanged; existing sessions are Claude sessions.

## Non-goals

- Remote/SSH-to-host sessions (later).
- Token/context count for Codex (its transcript format is documented as not stable) or shells.
- Remote Control for Codex (Codex has no equivalent of `--remote-control`).
- Preserving a shell's screen, history or running programs across a reboot.
- User-defined session types in a config file (approach B, rejected below).

## Anti-goals

- Touching the user's own Codex setup: no edits to `~/.codex/config.toml` or `~/.codex/hooks.json`,
  and no hooks that fire in Codex sessions the user starts outside `sessions`.
- Any change in behaviour for existing Claude sessions.
- A second list or screen for shells: the one list stays the single place to look.

## Approaches considered

- **A. A `kind` on each session (chosen by the user).** `SessionRecord` gains
  `kind: claude | codex | shell`; a launcher module knows, per kind, how to start, resume, and
  get status; features that only some kinds support check the kind.
- **B. User-defined programs in a config file.** More general, but status and resume still need
  per-program code, so it is A plus a config layer nobody needs yet.
- **C. Shells as a separate list.** Simpler for shells but splits the one list the user checks
  from the phone.

## Design

### Data model (`src/store.rs`)

- `SessionRecord.kind: Kind` with `#[serde(default)]` → `Kind::Claude`. Serialized lowercase.
- Rename `claude_session_id` → `agent_session_id` with `#[serde(alias = "claude_session_id")]`
  so old files load. For shells it stays empty. Writing uses the new name (an older `sessions`
  binary then reads a missing id — acceptable, noted in the changelog; my call).
- `started` keeps its meaning: "the agent has a conversation under `agent_session_id`".

### Launching (`src/claude.rs` → split into `src/agent/{mod,claude,codex,shell}.rs`)

A `Kind`-dispatched `launch_args(kind, ctx, rec, launch) -> Vec<String>`; everything still runs
through the login shell (`shell_argv`) in tmux with `SESSIONS_ID` / `SESSIONS_TMUX_SOCKET` set.

| | Claude (unchanged) | Codex | Shell |
|---|---|---|---|
| New | `claude --session-id <uuid> -n … --remote-control … --settings <hooks> [prompt]` | `codex <codex-hook-flags> --add-dir <handoffs> [prompt]` | `<login shell> -l` (via tmux, no `-c`) |
| Resume | `claude --resume <id> …` | `codex resume <id> <codex-hook-flags> --add-dir <handoffs>` | same as New |
| ID | chosen by us | chosen by Codex; recorded by the SessionStart hook (already how `hook.rs` updates the id) | none |

- Codex has no flag to pick the session id, so a Codex session's id is unknown until its
  SessionStart hook runs. Until `started` is true a restart is a New launch (same rule as today).
- Program lookup: generalize `find_claude` to `find_program(name, cache)` and keep a separate
  path cache per program (`claude-path`, `codex-path`), with `SESSIONS_CODEX_BIN` override
  mirroring `SESSIONS_CLAUDE_BIN`. `sessions install` warns if `codex` is not found but does
  not fail (Codex is optional).
- Prompts starting with `-` get the same leading-space guard as Claude.

### Codex status via hooks

Codex (0.172, `hooks` feature stable) runs command hooks with JSON on stdin containing
`session_id` and `transcript_path`. Events of interest: `SessionStart`, `UserPromptSubmit`,
`PreToolUse`, `PostToolUse`, `PermissionRequest`, `Stop`, `SessionEnd`. There is no
`Notification` event.

**Injecting hooks only into our sessions.** Preferred: pass the hooks table with `-c`
overrides on the command line plus `--dangerously-bypass-hook-trust` (needed because user
hooks otherwise require trusting via `/hooks`; ours call only our own binary). Whether `-c`
accepts the hooks table is **unverified** and is the plan's first task (a spike). Fallback, in
order: (1) a private `CODEX_HOME` is *not* acceptable (it would hide the user's auth, config and
history); (2) write `~/.codex/hooks.json` entries during `sessions install` that call
`sessions hook-codex <Event>` — harmless outside managed sessions because the hook exits at
once when `SESSIONS_ID` is unset — and remove them on `sessions uninstall`. The fallback
touches the user's Codex folder, so the builder must stop and ask before using it.

**Event mapping** in `hook.rs` (new arg `--agent codex`, or a separate `hook-codex` subcommand —
builder's call):

| Codex event | State |
|---|---|
| SessionStart | record `session_id`, `started = true`, clear sleep (as Claude) |
| UserPromptSubmit, PreToolUse, PostToolUse | working |
| PermissionRequest | waiting, message "needs permission: <tool_name>" |
| Stop | done (plus pending-rename handling is skipped for Codex, see Rename) |
| SessionEnd | ignored (as Claude) |

`transcript_path` is **not** stored for Codex, so no token count is shown.

Until the first hook runs, `load_rows` uses `pane_blocker` on the pane text to spot screens
that need the user; Codex start-up screens (login, "trust this folder?") need their own
patterns — add them from a real run during implementation.

### Shell status

No hooks. Status is derived each refresh from tmux:
`#{pane_current_command}` of the session's pane.

- Equal to the shell's basename (zsh, bash, fish…) → **idle** (shown with the "done" ✓ styling,
  label `idle`).
- Anything else → **running `<command>`** (shown with the working spinner, the command name as
  the message, e.g. `⠿ npm`).
- Not in tmux → stopped.

No status file is written for shells. Shells never count as "needs you" (my call: a shell
waiting at its prompt is not a request for attention). Implementation: extend
`Tmux` with `pane_current_command(name)` (one `list-panes -a -F` call for all sessions, to keep
refresh cheap), and give `effective_state` the kind.

### Feature matrix

| Feature | Claude | Codex | Shell |
|---|---|---|---|
| Status icons | hooks | hooks | tmux foreground command |
| Restore at boot | resume | `codex resume <id>` | fresh shell in folder |
| "interrupted" tag on restore | yes | yes | no |
| Sleep / wake hand-off | yes | yes (same prompts; `--add-dir` lets Codex write the notes) | skipped: sleep leaves shells running (my call) |
| Fresh restart (new conversation) | yes | yes | n/a (restart = new shell) |
| Rename | tmux + `/rename` | tmux + store only | tmux + store only |
| Token count | yes | no | no |
| Remote Control | yes | no | no |

Codex sleep/wake reuses `sleep.rs` unchanged apart from kind checks: it types the hand-off
prompt into the pane, waits for done + stable pane, closes; wake starts a *new* Codex
conversation with `wake_prompt` as its first prompt. If Codex's sandbox still refuses to write
the notes, the session sleeps "without hand-off" (existing path) — acceptable.

### TUI

**New-session flow** (`src/tui/newflow.rs`) gains a first step; steps become
type → folder → name → first task. Shells skip "first task" (3 steps).

```
 new session · type (1/4)
 › c  Claude Code
   x  Codex
   s  shell
 ↑/↓ or c/x/s · Enter next · Esc cancel
```

- Default highlight = last kind used (stored as `Store.last_kind`, `#[serde(default)]`), so a
  Claude user still does `n`, Enter, ….
- If `codex` was not found, the Codex line is greyed out with "(codex not found)".
- `FlowResult::Create` carries `kind`.

**List** (`src/tui/ui.rs`, `src/view.rs`): `Row` gains `kind`. Each tab shows a small kind
marker before the name, in a dim colour: none for Claude (unchanged look), `cx` for Codex, `$`
for shells. Preview pane unchanged (it already captures tmux panes). Help screen lists the
markers.

**`sessions ls`** gets a KIND column.

### CLI

`sessions new <name> [--kind claude|codex|shell] [--dir …] [--prompt …] [--attach]`;
`--prompt` with `--kind shell` is an error. Update the top-level `about` and README/MANUAL to
say "Claude Code, Codex and shell sessions".

### Testing

- Existing tests use a fake `claude` script; add a fake `codex` (records argv; emits hook calls
  by running `$SESSIONS_BIN hook … ` with Codex-shaped JSON) and use the real login shell
  (`/bin/sh` in tests) for shell sessions.
- Unit: serde back-compat (old file without `kind` / with `claude_session_id` loads as Claude);
  args per kind; Codex event mapping; shell state from `pane_current_command`; newflow type
  step; `effective_state` per kind.
- Integration (tmux socket per test, as today): create/stop/restore each kind; Codex resume uses
  the id from SessionStart; sleep skips shells; rename of Codex/shell sends no `/rename`.
- Manual smoke with real Codex: hooks fire, permission prompt shows "waiting", reboot restore
  resumes the conversation, sleep writes notes.

## Left to the builder

- Module layout inside `src/agent/` and whether Codex hooks use a flag or a subcommand.
- Exact Codex pane-blocker patterns (from a real run).
- Kind-marker colours, within the existing Catppuccin palette and 256-colour fallback.
- Version bump (0.3.0) and changelog wording.

## Risks

- **`-c` hooks override may not work** → fallback needs the user's OK (above).
- Codex CLI flags change often (0.x); keep all Codex argv in one function with tests so a break
  is a one-place fix.
- `--dangerously-bypass-hook-trust` also bypasses trust for any *other* enabled hooks the user
  has configured in Codex for that run. The user currently has none (`~/.codex/hooks.json`
  absent). Mention in the MANUAL.

## Spike findings (2026-11-30, Codex CLI 0.172.0)

Verified against real Codex in tmux:

- **Hooks via `-c` work.** `codex --dangerously-bypass-hook-trust -c features.hooks=true -c 'hooks.<Event>=[{hooks=[{type="command",command="<cmd>"}]}]'`
  (tool events: `[{matcher="*",hooks=[…]}]`). No trust prompt, nothing written to `~/.codex`. Codex shows a
  startup warning "Running without the shared background server: command-line configuration overrides … requires
  embedded mode" — harmless.
- Every hook's stdin JSON has `session_id`, `transcript_path`, `cwd`, `hook_event_name`. Events seen:
  SessionStart (`source: "startup"`), UserPromptSubmit, PreToolUse, PostToolUse, PermissionRequest, Stop,
  SessionEnd, **Interrupt** (Esc mid-turn; no Stop follows).
- **PermissionRequest** stdin: `"tool_name":"Bash","tool_input":{"command":"curl …","description":"Do you want to allow this curl command to access example.com?"}`.
  Declining with Esc fires no Stop and no Interrupt → status would stay "waiting" until the next prompt.
- **Resume:** `codex resume <session_id> <same -c flags>` restores the conversation; SessionStart fires again with
  the same `session_id`.
- **`--add-dir` is fatal in untrusted folders** ("Ignoring --add-dir … because the effective permissions do not
  allow additional writable roots" and Codex exits). Use `-c 'sandbox_workspace_write.writable_roots=["<handoffs root>"]'`
  instead: verified Codex wrote a file under `~/.local/state/sessions/` with it.
- **Untrusted folder start screen:** `Trust this folder? Codex can read, edit, and run files here` with
  `1. Trust and continue`. A `-c projects."<dir>".trust_level="trusted"` override is ignored.
- Typing a prompt with `send-keys -l` then `Enter` sometimes needs a second Enter (seen once).

**Changes to the design from these findings** (builder's rulings, see plan ledger):
- Codex launch uses `writable_roots` via `-c`, not `--add-dir`.
- `Interrupt` → done; `PermissionRequest` message = `tool_input.description` when present, else
  `needs permission: <tool_name>`.
