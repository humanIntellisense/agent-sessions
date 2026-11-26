# Contributing

Thanks for helping. Bug reports, ideas and pull requests are all welcome.

## Reporting a bug

Open an issue with:

- what you did, what you expected, and what happened;
- your OS, `tmux -V`, `claude --version` and `sessions --version`;
- for display problems: the SSH app or terminal, its size, and `echo $TERM $COLORTERM`;
- anything relevant from `~/.local/state/sessions/hook.log` and, for boot problems, `journalctl --user -u sessions-restore`.

## Development

```sh
git clone https://github.com/humanIntellisense/agent-sessions && cd agent-sessions
cargo test
cargo run            # opens the list against your real sessions
```

You need Rust (stable) and tmux 3.0+. The tests don't need a Claude account: they run against a fake `claude` (`tests/fixtures/fake-claude.sh`) on private tmux sockets and temporary folders, and never touch your real sessions.

To try the app without touching your real sessions, point it at a separate tmux socket and config:

```sh
export SESSIONS_TMUX_SOCKET=sessions-dev XDG_CONFIG_HOME=/tmp/sx/config XDG_STATE_HOME=/tmp/sx/state
cargo run
```

### Layout

| Path | What |
|---|---|
| `src/main.rs` | command-line interface |
| `src/ops.rs` | create, start, restore, delete, rename |
| `src/sleep.rs` | sleep and wake |
| `src/hook.rs` | Claude Code hook handler (writes status files) |
| `src/view.rs` | rows, sorting, token counts |
| `src/tui/` | the list (ratatui) |
| `src/install.rs` | generated config files and restore at boot |
| `scripts/demo/` | regenerates the screenshots in `docs/images/` |

### Pull requests

- Write a test that fails before your change and passes after it. UI changes can be tested with ratatui's `TestBackend` (see `tests/tui_list.rs`).
- `cargo test` and `cargo clippy --all-targets -- -D warnings` must pass.
- Keep the app usable at 45 columns and keyboard-only.
- If you change how the list looks, regenerate the screenshots: `scripts/demo/screenshots.sh` (needs Chrome or Chromium and ImageMagick).
- Add a line to `CHANGELOG.md` under "Unreleased".

## Releasing

Update the version in `Cargo.toml` and `CHANGELOG.md`, then push a tag `vX.Y.Z`. The release workflow tests on Linux and macOS, builds static Linux (x86_64, arm64) and macOS (Intel, Apple Silicon) binaries, and attaches them with checksums to the GitHub release.
