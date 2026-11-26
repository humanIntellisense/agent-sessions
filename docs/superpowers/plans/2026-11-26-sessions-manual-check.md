# Manual check — 2026-11-26

Run on the dev machine (Fedora, tmux 3.8, Claude Code 2.1.332) with real Claude Code, an isolated tmux socket (`sessions-smoke`) and throwaway config dirs.

| Step | Result |
|---|---|
| Static build `x86_64-unknown-linux-musl` | ✅ `static-pie linked`, 2.6 MB |
| `sessions new smoke --prompt …` in a new folder | ⚠ Claude first shows its "trust this folder" screen; hooks don't run until answered. **Fixed:** such sessions now show as ⚠ waiting with "Claude asks whether you trust this folder — attach to answer". |
| After trusting: Remote Control on, status via hooks ● → ✓ | ✅ `/remote-control is active`; status file `done`; Claude session id recorded |
| `sessions sleep` | ✅ 12 s; good hand-off notes written to the hand-off folder; session closed; `z asleep` |
| `sessions wake` | ✅ fresh conversation (new id), read the notes, waited (was not mid-task); `sleep` cleared by SessionStart |
| Simulated reboot (`kill-server`) + `sessions restore` | ✅ resumed with history. **Bug found and fixed:** the dying Claude's SessionEnd hook overwrote the status (row showed "working", and the interrupted marker would be lost at a real reboot). SessionEnd no longer changes status. |
| TUI at 45×16 in a real terminal: list, help, Enter attach, Ctrl+Q back | ✅ |
| TUI new-session screen; wide (120 cols) preview | ✅ |
| Claude's hint about tmux focus events | added `set -g focus-events on` to tmux.conf |

## Not done here (needs the user)

- `sessions install` on the real machine (enables a systemd user service and linger).
- A real reboot without logging in.
- Termius on the phone over VPN, and seeing sessions appear in the Claude Android app by name.
- macOS: not tested (no Mac available). The Keychain-at-login assumption is unverified.
- Remote Control reconnect at boot: not verified (needs a real reboot). Its check stays deferred.
