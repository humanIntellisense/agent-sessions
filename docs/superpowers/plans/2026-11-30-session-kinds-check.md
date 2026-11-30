# Session kinds — real Codex smoke check, 2026-11-30

Release build 0.3.0, Codex CLI 0.172.0, isolated config/state folders, tmux socket `sessions-smoke`,
TUI in a 45×30 tmux pane.

- `sessions new cx1 --kind codex --prompt …` in a trusted folder: hooks fire, tab goes ⠿ → ✓, conversation id recorded. ✅
- Codex permission request (network command): tab shows `● waiting` with Codex's own description. ✅
- Shell session running `sleep 20`: `⠿ sleep`, then `✓ idle`; never counted in "need you". ✅
- Kill tmux server + `sessions restore`: all three back; Codex resumed the same conversation (answered what the first prompt was). ✅
- `sessions sleep cx1 sh1`: Codex wrote hand-off notes and closed; the shell was skipped and kept running. `sessions wake cx1`: new Codex conversation read the notes and waited. ✅
- TUI at 45 columns: `cx` / `$` markers, no ✻ token count on non-Claude tabs, `✓ idle` for shells, type step `(1/4)` with last kind preselected, `shell folder (2/3)`, help lists the marks. ✅

Found and fixed during the check:
- Codex fires SessionStart only with the first prompt, so a Codex session created without a task showed `working`
  forever → a running Codex session with no status now shows finished (`codex_without_status_is_ready_not_working`).
- Codex's sandbox (bubblewrap) fails to start when a `writable_roots` folder is missing, so every command needed
  approval → the hand-off folder is created before Codex starts (`codex_start_creates_writable_root`).

Not checked: macOS, a real reboot, Termius/JuiceSSH on a phone (same rendering paths as before).
