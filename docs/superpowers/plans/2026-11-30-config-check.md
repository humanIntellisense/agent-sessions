# Config file and settings screen — smoke check (0.4.0)

Release build, isolated `XDG_CONFIG_HOME`/`XDG_STATE_HOME`, inner tmux socket `smoke-inner`,
driven inside a 45×30 tmux window. 2026-11-30.

| Check | Result |
|---|---|
| First run creates `sessions.conf` with every setting and its comment | ✓ (57 comment lines) |
| Ctrl+S opens settings; sections, help pane, default and "applies" line | ✓ |
| `ui.phone_tabs` 5 → 3 in the one-line editor; `•` marker; "saved · applies now" | ✓ |
| `theme.waiting` → `#112233`, swatch shown | ✓ |
| `tmux.detach_key` captured by pressing the key; tmux.conf regenerated (`bind -n C-… detach-client`, status bar text) | ✓ |
| `keys.new` = `d` refused ("d is used twice — pick another key"); `a` accepted; footer, empty-list hint and help show `a` | ✓ |
| `sleep.handoff_prompt` edited in `$VISUAL`; saved as a `'''` block, comments kept | ✓ |
| Esc from the editor back to the list | ✓ |
| Hand edit with a typo (`wide_columns = "wide"`) while the list is open → warning line within a second | ✓ |
| Fixing it by hand → "settings reloaded", new value used | ✓ |
| Shell session created, attached; new detach key (Ctrl+T) returns to the list | ✓ |
| Detach key Ctrl+B | ✗ found: tmux's prefix key wins over `bind -n C-b`, so it never detaches → now rejected with an explanation (test `ctrl_b_detach_key_is_rejected`, capture test) |
| `sessions config path/check/reset/edit` | covered by CLI tests |
