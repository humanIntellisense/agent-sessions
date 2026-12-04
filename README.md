<div align="center">

# Sessions

**Run a fleet of Claude Code, Codex and shell sessions on one machine. Check on them from your phone over SSH.**
Keyboard only. Survives reboots. Puts sessions to sleep with hand-off notes and wakes them with a clean context.

[![CI](https://github.com/humanIntellisense/agent-sessions/actions/workflows/ci.yml/badge.svg)](https://github.com/humanIntellisense/agent-sessions/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/humanIntellisense/agent-sessions?sort=semver)](https://github.com/humanIntellisense/agent-sessions/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Linux | macOS](https://img.shields.io/badge/platform-Linux%20%7C%20macOS-lightgrey)
![Rust](https://img.shields.io/badge/built%20with-Rust-orange)

<img src="docs/images/demo.gif" alt="The session list on a phone-sized terminal: moving between sessions updates the live preview below" width="360">

</div>

---

You start Claude Code on a server in `screen` or `tmux`, give it a task, detach, and later SSH in from your phone to see whether it needs you. With three or four sessions that gets old fast: which one is asking for permission, which one finished, which folder was that, and why are they all gone after the reboot?

`sessions` is a small terminal app that does that bookkeeping for you:

- **One list, every session.** Name, folder, live status, context size and time since the last change, with the ones that need you at the top.
- **Made for a phone over SSH.** Keyboard only, readable at 45 columns, two-line tabs with a live preview underneath. Works in Termius, JuiceSSH and any normal terminal.
- **Status you can trust.** Status comes from Claude Code's own hooks, not from scraping the screen: `● waiting feedback`, `⠹ working`, `✓ finished`.
- **Attach in one key, detach with Ctrl+Q.** Each session is Claude Code in its own tmux session. Your own tmux setup is untouched.
- **A terminal at hand.** Ctrl+N inside a session opens a shell in its folder, in a window over it, for a quick `ls` or `ranger`; Ctrl+N again closes it.
- **Remote Control on.** Every Claude session also shows up by name in the Claude mobile and web apps (one setting turns it off).
- **Back after a reboot.** Sessions restart at boot and resume the same conversation, before anyone logs in.
- **Claude Code, Codex or a plain shell.** Each session runs one of the three. Codex sessions get the same live status, resume and sleep/wake; shell sessions show `✓ idle` or the program running in them.
- **Sleep and wake.** `sessions sleep` (or `zz` in the list) pauses every session, has each write hand-off notes, and closes it. On wake, each starts a fresh conversation from its notes. The ones that were mid-task carry on; the others wait for you.
- **Everything is a setting.** Keys, colours, layout, timings, prompts, agent options and tmux options live in one commented file. Change them in the app (Ctrl+S) or in any text editor.

<table>
<tr>
<td width="34%"><img src="docs/images/phone.png" alt="Phone layout: two-line tabs with the preview below"></td>
<td><img src="docs/images/wide.png" alt="Laptop layout: tabs on the left, live preview on the right"><br><br><img src="docs/images/new-session.png" alt="New session: pick a recent folder or type a path"><br><br><img src="docs/images/settings.png" alt="Settings: sections, values and help for the selected setting"></td>
</tr>
</table>

## Install

**What you need on the machine that runs the sessions:**

- **tmux 3.0 or later** (install steps below).
- For agent sessions: **[Claude Code](https://docs.claude.com/en/docs/claude-code/overview)** and/or the **[Codex CLI](https://github.com/openai/codex)**, installed and signed in. Shell sessions need neither. Codex is optional: without it, that option is greyed out.
- Nothing on your phone or laptop except an SSH app or terminal.

### Linux

Any distribution, on x86_64 or 64-bit ARM (arm64, including 64-bit Raspberry Pi OS). The binary is static, so there are no library requirements.

1. Install tmux:

   | Distribution | Command |
   |---|---|
   | Debian, Ubuntu, Mint, Raspberry Pi OS | `sudo apt install tmux` |
   | Fedora, RHEL, Rocky, Alma | `sudo dnf install tmux` |
   | Arch, Manjaro | `sudo pacman -S tmux` |
   | openSUSE | `sudo zypper install tmux` |
   | Alpine | `sudo apk add tmux` |

2. Install `sessions` into `~/.local/bin` (the script checks the download's checksum):

   ```sh
   curl -fsSL https://raw.githubusercontent.com/humanIntellisense/agent-sessions/main/install.sh | sh
   ```

   If it says `~/.local/bin` is not in your `PATH`, run the line it prints and open a new terminal.

3. Set it up once:

   ```sh
   sessions install
   ```

   This turns on restore at boot: a systemd user service plus "linger", so sessions come back before anyone logs in. If it can't enable linger without root, it prints the `sudo loginctl enable-linger …` command to run. Without systemd it uses an `@reboot` crontab entry (needs cron).

### macOS

Apple Silicon or Intel, macOS 11 or later.

1. Install tmux with [Homebrew](https://brew.sh): `brew install tmux`
2. Install `sessions`:

   ```sh
   curl -fsSL https://raw.githubusercontent.com/humanIntellisense/agent-sessions/main/install.sh | sh
   ```

   If `~/.local/bin` is not in your `PATH` yet, add it: `echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc`, then open a new terminal.

3. Set it up once: `sessions install`. This adds a LaunchAgent. Claude Code keeps its sign-in in the login Keychain, so sessions come back **when you log in** rather than at boot; turn on automatic login if you want them back right after a restart.

To reach the Mac from your phone, turn on **System Settings → General → Sharing → Remote Login**.

### Windows

`sessions` needs tmux, so it runs inside **WSL** (Windows Subsystem for Linux):

1. In PowerShell as administrator: `wsl --install -d Ubuntu`, restart if asked, and open **Ubuntu** from the Start menu.
2. Inside Ubuntu, follow the [Linux](#linux) steps.
3. For restore to work, turn on systemd in WSL: add these lines to `/etc/wsl.conf`, run `wsl --shutdown` in PowerShell, and reopen Ubuntu before running `sessions install`:

   ```ini
   [boot]
   systemd=true
   ```

WSL starts when you open it, not when Windows boots, so sessions come back the first time you open Ubuntu after a restart. To reach them from your phone, SSH into Windows (OpenSSH Server) and run `wsl`, or run an SSH server inside Ubuntu.

### Other systems, or from source

Other Unix-like systems (FreeBSD, 32-bit ARM, …) can build from source. This needs [Rust](https://rustup.rs) 1.88 or later and tmux. These systems aren't tested; reports are welcome.

```sh
cargo install --git https://github.com/humanIntellisense/agent-sessions
sessions install
```

Or from a clone: `git clone https://github.com/humanIntellisense/agent-sessions && cd agent-sessions && cargo build --release`, then copy `target/release/sessions` into your `PATH`.

### Updating and removing

- **Update:** press `u` in the list or run `sessions update`. It checks for a new release and, if you confirm, downloads it, verifies its checksum and replaces the binary; running sessions keep going and the list uses the new version the next time you open it. Or run the install command again: it fetches the latest release; `SESSIONS_VERSION=v0.4.2` before `sh` pins a version, and `SESSIONS_INSTALL_DIR=…` picks another folder. Running sessions are not interrupted.
- **Check:** `sessions --version`.
- **Remove:** `sessions uninstall` (add `--purge` to also delete saved sessions and notes), then delete the `sessions` binary. See the [manual](docs/MANUAL.md#uninstall).

## Quick start

```sh
sessions                 # open the list
```

Press `n`, pick what to run (`c` Claude Code, `x` Codex, `s` shell; your last pick is preselected), pick a folder (Tab completes, ignoring case), give the session a name and (optionally) a first task. It starts in that folder. Press `Enter` to attach, talk to the agent, and press **Ctrl+Q** to come back to the list. Press `q` to close the list; the sessions keep running.

From a script or another shell:

```sh
sessions new api --dir ~/dev/api --prompt "Run the tests and fix what fails"
sessions new review --kind codex --dir ~/dev/api --prompt "Review the last commit"
sessions new logs --kind shell --dir /var/log
sessions ls
sessions attach api
```

## Keys

| Key | In the list |
|---|---|
| `j` `k` / `↑` `↓` | move |
| `Enter` | attach (starts it first if stopped) |
| `1`–`9` | attach to row N |
| `n` | new session |
| `r` | rename |
| `d` | delete (`y` to confirm) |
| `s` / `S` | start a stopped session: resume / fresh conversation (`s` wakes an asleep one) |
| `z` | sleep the selected session (`y` to confirm) |
| `zz` | sleep all running sessions (the second press is the confirmation) |
| `u` | check for a new version and install it |
| `/` | filter by name |
| `?` | help |
| `Ctrl+S` | settings (`Esc`, `q` or `Ctrl+S` closes) |
| `q` | close the list (sessions keep running) |
| **`Ctrl+Q`** | inside a session: back to the list |
| **`Ctrl+N`** | inside a session: a terminal in its folder, in a window over it (`Ctrl+N` again closes it) |

Every key can be changed in the settings.

## Settings

Programs, agent options (Remote Control, extra arguments), sleep timings and prompts, colours, layout, keys and the tmux options are all settings in `~/.config/sessions/sessions.conf`, created on first run with the defaults and a comment on each line. Nothing about your machine is built in: paths are found on `PATH` or set here. Change them in the list with **Ctrl+S**, or edit the file: the open list picks up the change. `sessions config check` reports anything it can't use; that setting keeps its default. Every setting is listed in the [manual](docs/MANUAL.md#settings).

## Sleep and wake

```sh
sessions sleep            # all running sessions; or: sessions sleep api blog
sessions wake             # all asleep sessions;  or: sessions wake api
```

Sleep interrupts work in progress, asks each session to write hand-off notes (goal, what is done, what was in progress, next steps, open questions, relevant files), waits for the file, and closes Claude. Wake starts each session with an empty context and a first message pointing at its notes. Handy before a reboot, a long weekend, or when contexts have grown large. The token count on each tab tells you which ones are getting there.

## Session kinds

| | Claude Code | Codex | shell |
|---|---|---|---|
| Marker in the list | — | `cx` | `$` |
| Live status | Claude hooks | Codex hooks | the program running in it |
| After a reboot | resumes the conversation | resumes the conversation | a fresh shell in the folder |
| Sleep and wake | yes | yes | skipped (stays running) |
| Context size, Remote Control | yes | no | no |

Codex sessions need the [Codex CLI](https://github.com/openai/codex) installed and signed in; without it the option is greyed out. Its hooks are passed on the command line for the sessions `sessions` starts, so `~/.codex` is never edited. Note that this uses `--dangerously-bypass-hook-trust`, which also runs any other Codex hooks you have configured without asking you to trust them.

## How it works

```
 you ──ssh──▶ sessions (TUI) ──▶ tmux -L sessions ──▶ claude --remote-control … (one per session)
                   ▲                                        │
                   └──── status files ◀── sessions hook ◀───┘  (Claude Code hooks)
```

- Sessions live on a **dedicated tmux server** (`tmux -L sessions`) with its own config, so your tmux, keys and themes are left alone.
- Claude is started with `--settings` pointing at a generated hooks file. The hooks call `sessions hook …`, which writes one small status file per session. Your `~/.claude/settings.json` is never touched.
- Codex is started with its hooks given as `-c` overrides; they call the same `sessions hook …`. Shell sessions have no hooks: their status is the foreground program tmux reports.
- Saved sessions are a JSON file. At boot, `sessions restore` starts every saved session with `claude --resume <id>` or `codex resume <id>`, so the conversation continues. (From 0.3.0 the file records each session's kind; older versions of `sessions` cannot read it.)

The [manual](docs/MANUAL.md) covers every command, the files on disk, autostart on each platform, environment variables and troubleshooting.

## FAQ

**Does it work with my phone's SSH app?** Yes. It was built on Termius and JuiceSSH. The layout switches to stacked tabs below 100 columns, and colours fall back to the 256-colour palette when the terminal doesn't announce 24-bit colour.

**Do I need Remote Control?** No. It's turned on so the sessions are also reachable from the Claude apps, but everything works over SSH alone.

**Does it cost extra tokens?** No. `sessions` only reads Claude's own status hooks and the size of each conversation. The only prompts it sends are the hand-off request on sleep and the "read your notes" message on wake.

**Can I still use `claude` or `codex` directly?** Of course. Only the sessions you create with `sessions` are managed; everything else is untouched.

**Windows?** Not natively (it needs tmux). Inside WSL it behaves like Linux; see [Windows](#windows).

## Contributing

Bug reports, ideas and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md). The test suite runs against a fake `claude`, so you don't need an account to hack on it.

## License

[MIT](LICENSE) © 2026 Emmanuel Orfanakis

*Not affiliated with or endorsed by Anthropic or OpenAI. Claude and Claude Code are trademarks of Anthropic; Codex is a trademark of OpenAI.*
