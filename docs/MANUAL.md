# sessions manual

`sessions` manages Claude Code, Codex and shell sessions that run inside a dedicated tmux server. This manual covers everything the [README](../README.md) leaves out.

- [Concepts](#concepts)
- [The list](#the-list)
- [Creating sessions](#creating-sessions)
- [Attaching and detaching](#attaching-and-detaching)
- [Statuses](#statuses)
- [Commands](#commands)
- [Sleep and wake](#sleep-and-wake)
- [Restore at boot](#restore-at-boot)
- [Settings](#settings)
- [Files](#files)
- [Environment variables](#environment-variables)
- [Phones and SSH apps](#phones-and-ssh-apps)
- [Troubleshooting](#troubleshooting)
- [Uninstall](#uninstall)

## Concepts

A **session** is a name, a folder and a conversation (Claude Code or Codex), or a plain shell. While it runs, it is a tmux session of the same name on the `sessions` tmux server, with `claude` running in the session's folder:

```
claude --session-id <id> -n <name> --remote-control <name> --settings ~/.config/sessions/claude-hooks.json [extra args] [first task]
```

`--remote-control` is left out when `claude.remote_control` is off; `[extra args]` come from `claude.extra_args`. Claude is started through your login shell (`$SHELL -lc …`, or `shell.program`), so your `PATH` and profile apply, the same as when you type `claude` yourself.

A session has a **kind**, chosen when it is created:

- **Claude Code** (the default), started as above.
- **Codex**, started as `codex [-c <hook overrides>] -c sandbox_workspace_write.writable_roots=[<hand-off folder>] [first task]`, or `codex resume <id> …` to continue. The hooks are passed with `-c` and `--dangerously-bypass-hook-trust` for that run only: `~/.codex` is never edited, but any other Codex hooks you have configured also run without a trust prompt in these sessions. Codex picks its own conversation id; `sessions` learns it from Codex's first hook, which fires with the first prompt.
- **shell**, your login shell (`$SHELL -l`) in the folder. No agent, no hooks.

In the list, Codex tabs are marked `cx` and shell tabs `$`; Claude tabs have no mark.

Saved sessions outlive the tmux server. When a session isn't running (after a reboot, a crash or a sleep), it stays in the list as stopped or asleep and can be started again with its conversation.

## The list

Run `sessions` with no arguments.

![Phone layout](images/phone.png)

Each session is a two-line tab:

```
 server-admin  ✻ 48k                     2m     name · Claude · context size · last change
 ~/infra                 ● waiting feedback     folder · status · tags
```

- **Context size** is the number of tokens in the conversation's current context, read from the end of Claude's own transcript. It shows `–` until the first reply.
- **Last change** is the time since the status last changed.
- **Tags** add detail: `interrupted` (it was working when the machine went down), `hand-off` / `no hand-off` (asleep, with or without notes), or a restore error.

Sessions in progress (working, or a shell running a command) come first, then the other running sessions (waiting, finished, idle shells), then stopped and asleep ones. Within each group the most recently used session is on top: the last time you typed in it, it changed state, or it was put to sleep. The top-right of the Session List box counts the sessions that need you (waiting + finished).

**Layout.** Below 100 columns the list shows up to 5 tabs, scrolling as you move, with a live preview of the selected session underneath. On a very short screen it shows fewer tabs so the preview keeps some room. From 100 columns the preview sits to the right.

When space runs out, the second line keeps the status first, then the folder's own name (`…/projects/api`), then the tags, and cuts the rest of the path.

### Keys

| Key | Action |
|---|---|
| `j` `k` / `↑` `↓` | move |
| `Enter` | attach; a stopped session is started first (resuming its conversation) |
| `1`–`9` | attach to row N |
| `n` | new session |
| `r` | rename (Enter to save, Esc to cancel) |
| `d` | delete: stops Claude and forgets the session (`y` to confirm). The folder and Claude's own transcript are left alone. |
| `s` | start a stopped session (resume), or wake an asleep one |
| `S` | start fresh: a new conversation in the same folder |
| `z` | sleep the selected session (`y` to confirm) |
| `zz` | sleep every running session at once (the second press is the confirmation) |
| `u` | check for a new version and offer to install it (`y` to confirm); the list uses it the next time you open it |
| `/` | filter by name; Esc clears |
| `?` | help |
| `Ctrl+S` | settings |
| `q` | close the list. Sessions keep running. While a sleep is in progress, `q` asks for a second `q`. |

These are the default keys; each can be changed in the settings (`[keys]`). The help window (`?`, over the list; any key closes it) always shows the keys in use, and the box under the list shows the most used ones. Messages, questions (`y/n`) and what you type for filter and rename show in that box in place of the keys while they last.

![Help](images/help.png)

## Creating sessions

Press `n` in the list. The steps open in a window over the list, like the settings; `Esc` goes back a step, and from the first step it closes the window.

1. **Type.** `c` Claude Code, `x` Codex, `s` shell (or `↑`/`↓`). The kind you used last is preselected, so for the usual kind it is just Enter. Codex is greyed out when the `codex` program can't be found.
2. **Folder.** `↑`/`↓` or `1`–`9` pick one of your recent folders. Or type a path: `~` works, and Tab completes folder names, ignoring case; Tab right after a `/` lists every folder in it. With a path typed, `↑`/`↓` clear it and go back to the recent folders. The folder must exist.
3. **Name.** Suggested from the folder name. Letters, digits, `_` and `-`; it must be unique. (No dots: tmux before 3.5 silently renames `a.b` to `a_b`.)
4. **First task** (optional, not for shells). Sent to the agent as the first message. Leave it empty to start it idle.

![New session](images/new-session.png)

After it starts you can attach right away (Enter) or go back to the list (Esc).

From the command line:

```sh
sessions new <name> [--kind claude|codex|shell] [--dir <folder>] [--prompt "<first task>"] [--attach]
```

`--kind` defaults to `claude`, `--dir` to the current folder. `--prompt` is refused for shells.

**Trusting a folder.** The first time Claude Code opens a folder it asks whether you trust it, and it reports no status until you answer. The list detects that question and shows the session as `● waiting feedback` with "Claude asks whether you trust this folder". Attach and answer it once. Codex asks the same in a folder it doesn't trust yet ("Trust this folder?"), shown as "Codex asks whether you trust this folder".

## Attaching and detaching

`Enter` in the list, or `sessions attach <name>`, attaches your terminal to the session. You are now talking to Claude directly. The bottom bar shows the session name and `^T terminal  ^Q back to sessions`.

Press **Ctrl+Q** (`tmux.detach_key`) to detach and return to the list. Claude keeps running. Closing the terminal or losing the SSH connection has the same effect.

### A terminal in the session's folder

Press **Ctrl+T** (`tmux.terminal_key`) inside a session to open a terminal in a window over it, in the session's folder (for a shell session, the folder it is in now). Run `ls`, `git status`, `ranger` or anything else there; the session keeps running underneath. Press **Ctrl+T** again, or Ctrl+Q, or type `exit`, to close it. The window takes 60% of the screen, or all of it on a small screen (under 80 columns or 24 lines). Each time it opens it starts a fresh shell. It needs tmux 3.3 or later; on older tmux the key does nothing.

Ctrl+T inside a session belongs to sessions, so Claude Code's own Ctrl+T (show the task list) and a shell's Ctrl+T (fzf's file search) no longer reach them. Pick another key in the settings if you use those.

By default the `sessions` tmux server has the mouse off and a 50,000-line scrollback (`[tmux]` settings). Its prefix key is tmux's default (`Ctrl+B`), so `Ctrl+B [` enters copy mode to scroll.

## Statuses

| Shown | Meaning | Comes from |
|---|---|---|
| `● waiting feedback` | Claude asks for a permission or a decision | `Notification` hook (or the folder-trust question) |
| `⠹ working` | Claude is working on a prompt | `UserPromptSubmit`, `PreToolUse`, `PostToolUse` hooks |
| `✓ finished` | Claude finished its turn and waits for the next task | `Stop` hook, or a fresh start |
| `○ stopped` | not running (after a reboot, a crash, or Claude exited) | no tmux session |
| `z asleep` | closed by `sleep`; will start from its hand-off notes | `sleep` |

Codex sessions use the same states: `PermissionRequest` → waiting (with Codex's own description of the request), `UserPromptSubmit`/`PreToolUse`/`PostToolUse` → working, `Stop` or `Interrupt` (Esc) → finished. A new Codex session shows finished until its first prompt. Declining a Codex permission with Esc leaves it waiting until your next prompt.

Shell sessions show `✓ idle` when the shell is at its prompt, or `⠿ <program>` (for example `⠿ npm`) while something runs in the foreground. They never count as needing you.

`sessions ls` prints the same states as plain text, with the kind in its own column.

## Commands

```
sessions                         open the list
sessions new <name> [--kind K] [--dir D] [--prompt P] [--attach]
sessions ls                      list sessions and their status
sessions attach <name>           attach (starts it first if needed)
sessions restore [--wait-network]
                                 start every saved session that isn't running
sessions sleep [name…]           sleep the named sessions, or all running ones
sessions wake [name…]            wake the named sessions, or all asleep ones
sessions install                 one-time setup: config files and restore at boot
sessions update [--yes]          check for a new release and install it (--yes: without asking)
sessions uninstall [--purge]     undo install; --purge also deletes saved sessions and notes
sessions config path             print where the settings file is
sessions config check            report problems in the settings file (exit 1 if any)
sessions config reset [--yes]    every setting back to its default (old file kept as .bak)
sessions config edit             open the settings file in $VISUAL / $EDITOR, then check it
sessions --version
```

Exit codes: `0` on success; `1` on an error, or when `restore` could not start at least one session (the report names it and says why).

## Sleep and wake

Sleep is for when you want every session closed but resumable with a clean slate: before a reboot, before a holiday, or when contexts have grown large.

For each running session, in parallel, `sleep`:

1. interrupts work in progress (Esc), and waits up to 60 s for the screen to settle;
2. sends a hand-off request asking the agent to write notes covering the goal, what is done, what was in progress, next steps, open questions and decisions, and relevant files and commands;
3. waits up to 5 minutes for it to finish with a non-empty notes file;
4. sends `/exit`, closing the tmux session if the agent hasn't exited after 10 s.

The times above are the defaults.

These waits, the hand-off request and the wake messages are all settings (`[sleep]` in [Settings](#settings)).

Notes are written to `~/.local/state/sessions/handoffs/<session-id>/<timestamp>.md`. The last 5 per session are kept. The `permissions` in the generated hooks file let Claude write there without asking; Codex gets the folder as an extra writable root. Codex sessions sleep and wake the same way. Shell sessions are skipped by sleep and keep running.

On **wake** (`s` on the tab, `sessions wake`, or at boot) each session starts a **new conversation** whose first message points at its notes:

- sessions that were working or waiting when they were put to sleep are told to *continue the task*;
- the others are told to *read the notes and wait for instructions*.

If a session could not write notes in time, it is shown as `asleep · no hand-off` and wakes by **resuming its old conversation** instead.

## Restore at boot

`sessions install` sets up `sessions restore --wait-network` to run at startup:

| System | Runs | Mechanism |
|---|---|---|
| Linux with systemd | at boot, before anyone logs in | user unit `~/.config/systemd/user/sessions-restore.service` + `loginctl enable-linger` |
| Linux without systemd | at boot | an `@reboot` line in your crontab, tagged `# sessions-restore` |
| macOS | when you log in | LaunchAgent `~/Library/LaunchAgents/dev.sessions.restore.plist` |

`--wait-network` waits up to 2 minutes (`restore.network_wait_secs`) for a network route, so Claude and Remote Control can connect.

**Restore** starts every saved session that isn't running: asleep sessions wake from their notes, the rest resume their conversation (`claude --resume`). A session that was working when the machine went down is tagged `interrupted`, so you know to check on it. Claude does not continue on its own after a crash.

**Linger.** On systemd, user services normally start only when you log in. Linger lets them start at boot. If `install` can't enable it without root, it prints the command: `sudo loginctl enable-linger <you>`.

**macOS.** Claude Code keeps its sign-in in the login Keychain, which stays locked until you log in, so sessions are restored at login rather than at boot. Turn on automatic login if you want them back right after a reboot.

**Finding `claude` at boot.** Boot-time services run with a minimal `PATH`. `install` records the full path of `claude` (in `~/.config/sessions/claude-path`), and `sessions` also looks in the usual install locations (`program_search.dirs`: `~/.local/bin`, `~/.claude/local`, `/opt/homebrew/bin`, `/usr/local/bin`, …). Codex is found the same way and remembered in `codex-path`. To pin either, set `claude.program` / `codex.program`.

Run `sessions install` again after moving the `sessions` binary.

## Settings

Everything that used to be fixed (programs, sleep timings and prompts, colours, layout, keys, tmux) is a setting in `~/.config/sessions/sessions.conf`. The file is TOML, created on first run with every setting at its default and a comment explaining each one.

Change settings either way:

- **In the list:** press **Ctrl+S**. The settings open in a window over the list (60% of the screen; on a phone it takes most of it). `←`/`→` switch section, `↑`/`↓` pick a setting, `/` searches by name, `Enter` changes it (toggles, cycles a choice, asks for the new key, or opens a one-line editor; long prompts open in `$VISUAL`/`$EDITOR`), `d` puts it back to its default. `Esc`, `q` or `Ctrl+S` again closes the window (while you edit a value, `Esc` cancels the edit first). Changed settings are marked `•`. Saving keeps everything else in the file, comments included.
- **In a text editor:** edit the file (or run `sessions config edit`). An open list picks up the change within a second.

A value that can't be used (a typo, a number out of range, a key used twice) is reported, when the list opens and by `sessions config check`, and that setting keeps its default. Nothing else is affected. Deleting a line also puts that setting back to its default.

Most settings apply at once. Program paths and agent options apply to sessions started after the change; the tmux settings are loaded into the running sessions right away; `ui.refresh_ms` and `ui.colors` apply the next time the list opens. The environment variables below still win over the file.

Keys: a single character (`"n"`, `"S"` for Shift+s, `"/"`), `"ctrl+<character>"`, or `"enter"`, `"esc"`, `"tab"`, `"up"`, `"down"`. `Enter`, `Esc`, `1`–`9`, `y` and `Ctrl+C` keep their fixed meanings and can't be taken, nor can `Ctrl+M`, `Ctrl+I` and `Ctrl+[` (terminals send them as Enter, Tab and Esc). `↑`/`↓` always move; `keys.up`/`keys.down` add a second key. Most terminals can't send `Ctrl+,` or `Ctrl+.`, so pick a letter. `tmux.detach_key` and `tmux.terminal_key` must be `ctrl+<letter>`, and not `ctrl+b` (tmux keeps Ctrl+B as its own prefix key) or `ctrl+h`, `ctrl+i`, `ctrl+m` (terminals send them as Backspace, Tab and Enter).

| Setting | Default | What it does |
|---|---|---|
| `general.default_kind` | `"last"` | Kind preselected when you create a session: the one used last, or always claude, codex or shell. |
| `general.recent_folders` | `20` | How many recently used folders the new-session flow remembers. |
| `general.start_timeout_ms` | `5000` | How long a start waits to confirm the session came up, in milliseconds. |
| `claude.program` | `""` | Path of the claude program. Empty: found on PATH and in program_search.dirs. *(applies to sessions started after the change)* |
| `claude.remote_control` | `true` | Start Claude with Remote Control, so sessions also show up in the Claude apps. *(applies to sessions started after the change)* |
| `claude.extra_args` | `[]` | Extra command-line arguments for claude, e.g. ["--model", "opus"]. *(applies to sessions started after the change)* |
| `codex.program` | `""` | Path of the codex program. Empty: found on PATH and in program_search.dirs. *(applies to sessions started after the change)* |
| `codex.extra_args` | `[]` | Extra command-line arguments for codex, e.g. ["--model", "gpt-5"]. *(applies to sessions started after the change)* |
| `codex.writable_handoffs` | `true` | Let Codex's sandbox write the hand-off notes folder (needed for sleep). *(applies to sessions started after the change)* |
| `shell.program` | `""` | Shell for shell sessions and for starting agents. Empty: your login shell. *(applies to sessions started after the change)* |
| `shell.idle_names` | `["sh", "bash", "zsh", "fish", "dash", "ksh", "mksh", "tcsh", "csh", "nu"]` | Program names that mean a shell session is idle at its prompt. |
| `program_search.dirs` | `["~/.local/bin", "~/.claude/local", "~/.npm-global/bin", "/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"]` | Folders searched for claude and codex when they are not on PATH (~ is your home). |
| `sleep.handoff_timeout_secs` | `300` | How long a session may take to write its hand-off notes before it is closed anyway. |
| `sleep.idle_wait_secs` | `60` | How long to wait for a paused session to settle before asking for notes. |
| `sleep.stable_secs` | `3` | Seconds the screen must stay unchanged to count as settled. |
| `sleep.exit_grace_secs` | `10` | How long to wait for the agent to exit before its tmux session is closed. |
| `sleep.keep_handoffs` | `5` | How many hand-off notes to keep per session. |
| `sleep.handoff_prompt` | (text) | Message asking a session to write its hand-off notes. {path} is the notes file. |
| `sleep.wake_prompt_continue` | (text) | First message on wake for a session that was working. {path} is the notes file. |
| `sleep.wake_prompt_wait` | (text) | First message on wake for a session that was idle. {path} is the notes file. |
| `restore.network_wait_secs` | `120` | At boot, how long to wait for the network before restoring sessions. |
| `ui.wide_columns` | `100` | From this many columns the list shows the preview beside the tabs instead of below. |
| `ui.phone_tabs` | `5` | Most tabs shown at once in the narrow (phone) layout. |
| `ui.refresh_ms` | `1000` | How often the list reloads statuses and the preview, in milliseconds. *(applies the next time the list opens)* |
| `ui.spinner` | `true` | Animate the working indicator. |
| `ui.colors` | `"auto"` | Colour mode: auto (24-bit when the terminal says so), truecolor or 256. *(applies the next time the list opens)* |
| `theme.background` | `"#1e1e2e"` | Background. |
| `theme.selected` | `"#2d2e3e"` | Background of the selected tab. |
| `theme.text` | `"#cdd6f4"` | Normal text. |
| `theme.name` | `"#a6e3a1"` | Session names. |
| `theme.folder` | `"#cba6f7"` | Folders, and the bar marking the selected tab. |
| `theme.waiting` | `"#fab387"` | Sessions waiting for you. |
| `theme.working` | `"#89b4fa"` | Sessions working. |
| `theme.done` | `"#a6e3a1"` | Finished sessions and idle shells. |
| `theme.muted` | `"#6c7086"` | Ages, hints and stopped sessions. |
| `theme.error` | `"#f38ba8"` | Errors. |
| `theme.claude` | `"#d97757"` | The context-size mark on Claude tabs. |
| `tmux.detach_key` | `"ctrl+q"` | Key that leaves a session and returns to the list (ctrl+<letter>). *(applies to tmux right away)* |
| `tmux.terminal_key` | `"ctrl+t"` | Key that opens a terminal in the session's folder, in a window over the session; pressed again, closes it (ctrl+<letter>). *(applies to tmux right away)* |
| `tmux.history_lines` | `50000` | Scrollback lines kept per session. *(applies to tmux right away)* |
| `tmux.mouse` | `false` | Mouse support inside sessions. *(applies to tmux right away)* |
| `tmux.status_bar` | `true` | Show the bar with the session name inside sessions. *(applies to tmux right away)* |
| `keys.new` | `"n"` | New session. |
| `keys.rename` | `"r"` | Rename the selected session. |
| `keys.delete` | `"d"` | Delete the selected session. |
| `keys.start` | `"s"` | Start a stopped session / wake an asleep one. |
| `keys.start_fresh` | `"S"` | Start the selected session with a new conversation. |
| `keys.sleep` | `"z"` | Sleep the selected session (pressed twice: all sessions). |
| `keys.update` | `"u"` | Check for a new version and offer to install it. If you bound `u` to another action, this moves to `U`, or has no key when `U` is taken too (`sessions update` still works). |
| `keys.filter` | `"/"` | Filter by name. |
| `keys.help` | `"?"` | Show the keys. |
| `keys.settings` | `"ctrl+s"` | Open the settings; pressed again, close them. |
| `keys.quit` | `"q"` | Close the list (sessions keep running). |
| `keys.down` | `"j"` | Move down (the arrow keys always work too). |
| `keys.up` | `"k"` | Move up (the arrow keys always work too). |

## Files

| Path | What |
|---|---|
| `~/.config/sessions/sessions.conf` | your settings (see [Settings](#settings)) |
| `~/.config/sessions/sessions.json` | saved sessions: name, kind, folder, conversation id, sleep info (0.3.0's format can't be read by 0.2.x) |
| `~/.config/sessions/tmux.conf` | config for the `tmux -L sessions` server (regenerated) |
| `~/.config/sessions/claude-hooks.json` | hooks and permissions passed to Claude with `--settings` (regenerated) |
| `~/.config/sessions/claude-path`, `codex-path` | remembered paths of `claude` and `codex` |
| `~/.local/state/sessions/status/<id>.json` | live status per session |
| `~/.local/state/sessions/handoffs/<id>/` | hand-off notes |
| `~/.local/state/sessions/hook.log` | errors from the status hooks |

`XDG_CONFIG_HOME` and `XDG_STATE_HOME` are honoured. Writes are atomic, and `sessions.json` is updated under a file lock, so several `sessions` processes can run at once.

Your own `~/.claude/settings.json`, `~/.codex`, your tmux server and your tmux config are never modified.

## Environment variables

| Variable | Effect |
|---|---|
| `SESSIONS_TMUX_SOCKET` | tmux socket name instead of `sessions` (handy for a second, separate set of sessions) |
| `SESSIONS_CLAUDE_BIN` | path of the `claude` binary to run (overrides `claude.program`) |
| `SESSIONS_CODEX_BIN` | path of the `codex` binary to run (overrides `codex.program`) |
| `SESSIONS_START_GRACE_MS` | how long a start waits to confirm Claude came up (overrides `general.start_timeout_ms`) |
| `COLORTERM` | with `ui.colors = "auto"`: `truecolor` or `24bit` enables 24-bit colour; otherwise the 256-colour palette is used |
| `SESSIONS_ID` | set by `sessions` inside each session for its hooks; don't set it yourself |

## Phones and SSH apps

- **Termius, JuiceSSH:** tested. Any SSH app with a normal terminal should work. The list switches to stacked tabs below 100 columns.
- **Colours look wrong** (a teal or garish screen): your app doesn't understand 24-bit colour. `sessions` uses the 256-colour palette unless `COLORTERM` says `truecolor`; make sure your SSH app or server doesn't set it falsely.
- **Ctrl+Q:** on a phone keyboard, use the app's Ctrl key and then `q`. If your app makes that awkward, pick another `tmux.detach_key`.
- **Keeping sessions while you're away:** you don't need to keep the SSH connection open. Sessions run on the server.

## Troubleshooting

**A session stays `○ stopped` after a reboot.** Run `sessions restore` and read its report. Common causes: the folder was moved or deleted (the tab shows "folder no longer exists"), or `claude` wasn't found (run `sessions install` again, which prints the path it found). On systemd, check `systemctl --user status sessions-restore` and `journalctl --user -u sessions-restore`.

**Status never changes from finished.** Look at `~/.local/state/sessions/hook.log`. Hooks run `sessions hook …` with the absolute path of the binary; if you moved the binary, run `sessions install` again.

**A setting is ignored, or the list opens with a warning.** Run `sessions config check`: it names each setting it couldn't use and why. That setting keeps its default until fixed. If the whole file can't be read, every setting uses its default; `sessions config reset` writes a fresh file (the old one is kept as `.bak`).

**Ctrl+Q (or your detach key) does nothing inside a session.** Open the list once (`sessions`): the running tmux server picks up the current settings when it opens. `sessions config check` tells you if the key itself was refused.

**`tmux is required`.** Install tmux 3.0 or later (see the README table).

**The session doesn't show up in the Claude app.** Remote Control needs Claude Code signed in with a claude.ai account, and network access when the session starts. Attach and run `/remote-control` to see its state.

**I want to look at the sessions with plain tmux.** `tmux -L sessions ls`, `tmux -L sessions attach -t <name>`.

## Uninstall

```sh
sessions uninstall           # stop restore at boot, remove generated files; keep saved sessions
sessions uninstall --purge   # also delete saved sessions, status and hand-off notes
rm ~/.local/bin/sessions
```

Uninstall does not stop sessions that are running. Use `d` in the list first, or `tmux -L sessions kill-server`.
