# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.6.0] - 2026-12-04

### Added
- Ctrl+T inside a session opens a terminal in the session's folder, in a purple rounded window over it: 60% of the screen, all of it on a small screen. Ctrl+T again (or Ctrl+Q, or `exit`) closes it; the session keeps running underneath. The key is `tmux.terminal_key`. Needs tmux 3.3 or later.

## [0.5.8] - 2026-12-04

### Changed
- The Session List puts sessions in progress on top, then the other running sessions, then stopped and asleep ones. Within each group the most recently used comes first, counting the last time you typed in a session, not only when its state changed.

## [0.5.7] - 2026-12-04

### Changed
- On a wide screen the keys box sits under the Session List, as wide as it, and the preview takes the full height on the right.
- No empty line above the keys box: messages, y/n questions and the filter and rename input show inside it in place of the keys while they last.

## [0.5.6] - 2026-12-04

### Changed
- New session (`n`) opens in a window over the list, like the settings and help, titled "new session". The steps are the same; `Esc` goes back a step and closes the window from the first one.

## [0.5.5] - 2026-12-04

### Changed
- The key hints at the bottom of the list sit in their own purple rounded box. On a narrow screen the spacing tightens before anything is cut off.
- Help (`?`) opens in a window over the list, like the settings, sized to fit every key. Any key closes it.
- A settings or help window that would leave only a sliver of the list beside it takes the full width or height instead.

## [0.5.4] - 2026-12-04

### Changed
- The "need you" count sits in the top-right of the Session List box instead of a header line above it, so the list gets one more row.

## [0.5.3] - 2026-12-04

### Changed
- The session list sits in a purple rounded box titled "Session List", with a scrollbar on its right edge when there are more sessions than fit.
- The preview sits in a matching purple rounded box, closed on every side (its right and bottom edges were missing).

## [0.5.2] - 2026-12-04

### Changed
- Settings (`Ctrl+S`) open in a window over the session list, 60% of the screen's width and height; on a small screen such as a phone it grows to stay readable. `Esc`, `q` or `Ctrl+S` again closes it.

## [0.5.1] - 2026-12-04

### Changed
- Update errors in the list are one short line that fits a phone screen; `sessions update` still prints the full reason and the command to run.
- The list and `sessions update` check that this copy can be updated (a supported system, not installed by cargo, not a source build, a folder you can write to) before asking y/n.
- Pressing `u` while an update downloads says `still installing X…` instead of `already checking for updates…`.
- `keys.update` gives way to a key you already set: if you bound `u` to another action, update moves to `U`, or has no key when `U` is taken too.

### Fixed
- A download without a `sessions` binary says so, instead of a confusing "writing sessions.new" error.
- Upper-case checksums in a `.sha256` file are accepted.
- A copy installed by cargo under a custom `CARGO_HOME` is recognised and not overwritten.

## [0.5.0] - 2026-12-01

### Added
- `u` in the list and `sessions update` check for a new release and, if you confirm, download it, verify its checksum and replace the binary. Nothing restarts: running sessions keep going, and the list uses the new version the next time you open it. `keys.update` changes the key; `sessions update --yes` installs without asking.

## [0.4.7] - 2026-12-01

### Changed
- The key hints at the bottom of the list show `zz sleep all` after `z sleep` when the screen is wide enough.

## [0.4.6] - 2026-12-01

### Changed
- The selected tab's background is a little lighter: `theme.selected` defaults to `#2d2e3e` (was `#2a2b3c`). Settings files written by earlier versions keep the old value; change `theme.selected` in Ctrl+S or `sessions.conf` to use the new one.

### Fixed
- Screenshots show the highlight on both lines of the selected tab (the demo's HTML converter dropped it on the second line).

## [0.4.5] - 2026-12-01

### Removed
- `Z` (sleep all, with a y/n question) and its `keys.sleep_all` setting. Use `zz` to sleep all running sessions: the second press is the confirmation. A `keys.sleep_all` line left in `sessions.conf` is ignored without a warning.

### Changed
- Help, README, manual and screenshots show `z` for the selected session and `zz` for all.

## [0.4.4] - 2026-12-01

### Fixed
- Starting a second sleep while one is still running no longer sends a session two hand-off prompts and two `/exit` commands; a session already going to sleep is skipped. The "still sleeping" quit warning stays on until every sleep has finished.
- Ctrl+C during a sleep asks for a second press, like `q`, instead of quitting at once and leaving sessions half put to sleep.
- Renaming a session while it goes to sleep no longer leaves it running but marked asleep; deleting it then leaves no notes or status behind.
- Deleting a session removes its hand-off notes.
- The "starting…" screen uses 256 colours when the terminal has no truecolor, like every other screen.

### Changed
- Starting or creating a session no longer freezes the screen for the start check (5 seconds by default); the check runs in the background, and Enter on a stopped session attaches at once.
- Keys that change nothing no longer reload sessions and call tmux, and the preview is only captured again when the selected session changes, so typing and scrolling are faster.
- Claude and Codex tool calls no longer rewrite the status file when the session is already working.
- When Codex is not installed, the list looks for it every 30 seconds instead of every refresh.
- A Python cache file was removed from the repository and is now ignored.

## [0.4.3] - 2026-12-01

### Fixed
- Going back (Esc) from the name step to the folder step: digits and arrows pick a recent folder again, starting from the one picked before. A typed path is kept, and an arrow key returns to the recent list.
- The installer's "not in your PATH" hint names the right file for your shell (`~/.zshrc`, `~/.bashrc`, `fish_add_path`, or `~/.profile`); it used to always say `~/.profile`, which zsh doesn't read.

### Changed
- README install steps for each system: Linux (tmux per distribution, restore at boot), macOS (Homebrew, PATH, Remote Login), Windows via WSL (with systemd for restore), other systems from source; plus updating, pinning a version and removing.
- Building from source declares its minimum Rust version, 1.88.
- Internal design and planning notes removed from the repository.

## [0.4.2] - 2026-12-01

### Added
- `zz` in the list sleeps every running session at once (the second press is the confirmation). `z` alone still asks about the selected session; `Z` still asks about all.
- Settings screenshot; the README and manual cover Codex, shell sessions and settings throughout.

### Changed
- Screenshots and demo regenerated with Codex and shell sessions.
- Changelog filled in for 0.2.2 to 0.4.1; contributing guide, security notes and bug template cover Codex and settings.
- Comments removed from the code; the contributing guide asks for none.

## [0.4.1] - 2026-11-30

### Fixed
- Saving a setting into a `ui = { … }` style section no longer writes a comment inside the braces; a save that would break the file is refused.
- tmux settings that fail to apply are tried again on the next reload.
- `sessions sleep` shows the configured hand-off time limit.
- `Ctrl+M`, `Ctrl+I` and `Ctrl+[` are refused as list keys (terminals send them as Enter, Tab and Esc); the arrow keys can only be bound in their own direction.

## [0.4.0] - 2026-11-30

### Added
- Settings file `~/.config/sessions/sessions.conf` (TOML, every line commented), created with the defaults on first run. Programs, agent options, sleep timings and prompts, colours, layout, keys and tmux options are all settings.
- Settings screen: `Ctrl+S` in the list. Saving keeps your comments; hand edits are picked up by an open list.
- `sessions config path | check | reset | edit`.

### Changed
- Folder completion in the new-session flow ignores case, and Tab right after a `/` lists every folder in it.

### Fixed
- A changed detach key reaches sessions that are already running.
- An unreadable settings file means defaults and a warning, never a failed command (restore at boot keeps working).

## [0.3.2] - 2026-11-30

### Changed
- The selected tab is a little lighter than the background.

## [0.3.1] - 2026-11-30

### Fixed
- Codex's sign-in screen shows as needing you; the list notices a newly installed `codex` while open.
- fish as login shell: command lines are quoted the fish way.
- A Codex session started with a task shows working, not ready.

## [0.3.0] - 2026-11-30

### Added
- Session kinds: Claude Code, Codex and shell. Codex sessions get live status through Codex hooks, resume after a reboot, and sleep/wake with hand-off notes. Shell sessions show `✓ idle` or the program running.
- `sessions new --kind claude|codex|shell`; the new-session flow asks for the kind first and remembers your last pick.

### Changed
- `sessions.json` records each session's kind; versions before 0.3.0 cannot read it.

## [0.2.4] - 2026-11-26

### Changed
- A purple bar at the left edge marks the selected tab.

## [0.2.3] - 2026-11-26

### Changed
- Darker blue-grey highlight for the selected row.

## [0.2.2] - 2026-11-26

### Added
- One-line installer (`install.sh`) with checksum verification; release archives ship with `.sha256` files.
- Manual (`docs/MANUAL.md`), screenshots, contributing guide, CI on Linux and macOS.

### Fixed
- Session names can no longer contain dots. tmux before 3.5 (Ubuntu 24.04, Debian 12 and others) silently renamed `a.b` to `a_b`, so such a session failed to start. New-session suggests `example-com` for a folder named `example.com`.

## [0.2.1] - 2026-11-26

### Fixed
- The selected tab stays visible with the 256-colour palette.

## [0.2.0] - 2026-11-26

### Added
- Two-line tabs: name, Claude, context size in tokens and time; folder and status with matching colours.
- Animated spinner for working sessions; orange ● for sessions waiting for feedback.
- Phone layout: up to 5 tabs with the live preview below the list.
- Catppuccin Mocha colours, with a darker band for the selected tab.

### Fixed
- Terminals without 24-bit colour (e.g. JuiceSSH) use the 256-colour palette instead of showing a teal screen.
- The folder's own name stays visible when tags are long.
- The preview stays on screen while a session starts.
- Token counts survive sleep and restore; transcripts are read only when they change.

## [0.1.0] - 2026-11-26

### Added
- Keyboard-only list of Claude Code sessions in a dedicated tmux server; attach with Enter, back with Ctrl+Q.
- Status from Claude Code hooks: waiting, working, finished, stopped, asleep.
- Remote Control on for every session.
- Restore at boot (systemd user service + linger, `@reboot` cron, macOS LaunchAgent), resuming each conversation.
- `sleep` / `wake` with hand-off notes.
- Commands: `new`, `ls`, `attach`, `restore`, `sleep`, `wake`, `install`, `uninstall`.

[Unreleased]: https://github.com/humanIntellisense/agent-sessions/compare/v0.2.1...HEAD
[0.2.1]: https://github.com/humanIntellisense/agent-sessions/releases/tag/v0.2.1
[0.2.0]: https://github.com/humanIntellisense/agent-sessions/releases/tag/v0.2.0
[0.1.0]: https://github.com/humanIntellisense/agent-sessions/releases/tag/v0.1.0
