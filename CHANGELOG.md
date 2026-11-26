# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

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
