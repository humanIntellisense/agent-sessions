# TUI tabs — real terminal check, 2026-11-26

Real Claude Code 2.1.332, isolated tmux socket, TUI in a 45×30 tmux pane (phone size) and 120×16.

- Tabs: line 1 name (green, bold) · ✻ (Claude orange) · tokens · age; line 2 path (purple) · status. ✅
- Token count from the transcript: `45k` after one reply; `–` for a session with no reply yet. ✅
- Selected tab on #181825, others on #1e1e2e (checked via escape codes). ✅
- Spinner animates while working (⠧ → ⠹ between captures); ✓ finished; status colour = glyph colour. ✅
- Phone: preview of the selected session under the list, follows `j`. ✅
- Wide: list left, preview right, unchanged. ✅
