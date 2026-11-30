# Configuration file and settings screen — design

Date: 2026-11-30 · Status: draft, awaiting approval

## Intent

`sessions` is going public. Other people need to adapt it to their machine, terminal, agents and
habits without changing code. Every behaviour that is fixed in the code today becomes a setting,
editable either in a text editor or in a settings screen inside the TUI.

## Goals

- One file, `<config dir>/sessions.conf` (`~/.config/sessions/sessions.conf`, TOML format, honouring
  `XDG_CONFIG_HOME`), created on first run with **every setting at today's value**, each with a
  one-line comment.
- A settings screen in the TUI that lists, edits and validates every setting, usable at 45 columns.
- Saving from the screen keeps the user's comments, order and formatting.
- Hand edits are picked up while the TUI is open.
- A bad value never stops the app: it is reported and that setting uses its default.
- Adding a setting later = one entry in one table (file, screen, docs all follow).
- No path specific to any one machine in the code (audit done 2026-11-30: none in tracked files).

## Non-goals

- Per-session settings (every setting is global).
- Several profiles / config switching.
- Settings for the hook protocol, file formats or tmux server name (internal contracts).
- A plugin or scripting system.

## Anti-goals

- Losing anything a user wrote in the file.
- A settings change silently doing nothing: settings that apply only later must say so.
- Breaking existing installs: with no config file, behaviour is exactly as in 0.3.2.

## Approaches considered

- **A. Commented TOML + settings screen generated from one settings table; saves with
  `toml_edit` (chosen by the user).**
- B. Same, but the screen rewrites the whole file on save — loses hand-written comments.
- C. JSON — no comments; poor for hand editing.

## Design

### The settings table (`src/config/schema.rs`)

One static list of `Setting { key: &str /* "sleep.handoff_timeout_secs" */, section, kind,
default, help: &str, applies: Applies }`, where

- `kind`: `Bool`, `Int { min, max }`, `Text`, `TextList`, `Color` (`"#rrggbb"`), `Key` (see Keys),
  `Choice(&[..])`, `Path` (empty = automatic), `MultilineText`.
- `applies`: `Now` (next refresh), `NewSessions` (sessions started after the change), `Restart`
  (next time the TUI starts), `TmuxReload` (applied by reloading the sessions tmux server config).

A typed `Config` struct (serde, `#[serde(default)]` everywhere) is what the code reads; a unit
test checks the table and the struct agree (same keys, same defaults).

### Settings (defaults = current behaviour)

| Section | Key | Default | Applies |
|---|---|---|---|
| `general` | `default_kind` | `"last"` (choice: last, claude, codex, shell) | Now |
| | `recent_folders` | 20 | Now |
| | `start_timeout_ms` | 5000 | Now |
| `claude` | `program` | `""` (automatic lookup) | NewSessions |
| | `remote_control` | true | NewSessions |
| | `extra_args` | `[]` | NewSessions |
| `codex` | `program` | `""` (automatic lookup) | NewSessions |
| | `extra_args` | `[]` | NewSessions |
| | `writable_handoffs` | true (the writable_roots override) | NewSessions |
| `shell` | `program` | `""` (login shell) | NewSessions |
| | `idle_names` | `["sh","bash","zsh","fish","dash","ksh","mksh","tcsh","csh","nu"]` | Now |
| `program_search` | `dirs` | `["~/.local/bin","~/.claude/local","~/.npm-global/bin","/opt/homebrew/bin","/usr/local/bin","/usr/bin"]` | Now |
| `sleep` | `handoff_timeout_secs` | 300 | Now |
| | `idle_wait_secs` | 60 | Now |
| | `stable_secs` | 3 | Now |
| | `exit_grace_secs` | 10 | Now |
| | `keep_handoffs` | 5 | Now |
| | `handoff_prompt` | today's text, `{path}` placeholder | Now |
| | `wake_prompt_continue` / `wake_prompt_wait` | today's texts, `{path}` placeholder | Now |
| `restore` | `network_wait_secs` | 120 | Now |
| `ui` | `wide_columns` | 100 | Now |
| | `phone_tabs` | 5 | Now |
| | `refresh_ms` | 1000 | Restart |
| | `spinner` | true | Now |
| | `colors` | `"auto"` (choice: auto, truecolor, 256) | Restart |
| `theme` | `background`, `selected`, `text`, `name`, `folder`, `waiting`, `working`, `done`, `muted`, `error`, `claude` | today's Catppuccin values | Now |
| `tmux` | `detach_key` | `"ctrl+q"` | TmuxReload |
| | `history_lines` | 50000 | TmuxReload |
| | `mouse` | false | TmuxReload |
| | `status_bar` | true | TmuxReload |
| `keys` | `new`, `rename`, `delete`, `start`, `start_fresh`, `sleep`, `sleep_all`, `filter`, `help`, `settings`, `quit`, `down`, `up` | `n r d s S z Z / ? ctrl+s q j k` | Now |

Environment variables keep working and **override** the file (`SESSIONS_CLAUDE_BIN`,
`SESSIONS_CODEX_BIN`, `SESSIONS_TMUX_SOCKET`, `SESSIONS_START_GRACE_MS`) — my call: they are
documented and used by tests.

Fixed, not settings: Enter/Esc/arrows/1–9/Ctrl+C in the list, `y` in confirmations, the hook
events, file locations (XDG decides), tmux server name (env var only).

### Keys

Key values are strings: a single character (`"n"`, `"S"`, `","`), or `ctrl+<char>`, `enter`,
`esc`, `tab`, `up`, `down`. Validation rejects unknown names, duplicates across `keys.*`, and
keys reserved for fixed bindings. `tmux.detach_key` accepts `ctrl+<char>` only and is turned
into tmux syntax (`C-q`). The help screen and the bottom bar show the configured keys.

### The file

- First run (file missing, checked by every command except `hook`): write the full file generated from the table — every setting, its
  comment (help + "applies to new sessions" etc.), default value. Sections in table order.
- Load: parse with `toml_edit`; known keys are type-checked; an invalid value → that key falls
  back to its default and a warning is collected; unknown keys → warning (kept in the file).
  Warnings show once as a flash line in the TUI and on stderr for CLI commands.
- Hand edits: the TUI checks the file's mtime on each data refresh and reloads on change.
- Save (from the screen): edit only the changed key's value in the `toml_edit` document, then
  write atomically (existing `write_atomic`). Comments, order, unknown keys untouched. If the
  file changed on disk since it was loaded, reload and re-apply the edit (last write wins per
  key).

### Settings screen

Opened with `keys.settings` (default `ctrl+s`, chosen by the user; `ctrl+,` was ruled out because most terminals, including phone SSH apps, cannot send it); listed in help. Phone layout (45 cols):

```
 settings                     ↵ edit  Esc back
 ▌sleep
   handoff_timeout_secs              300
   idle_wait_secs                     60
   keep_handoffs                       5
   handoff_prompt                 (text…)
 ─────────────────────────────────────────────
 How long a session may take to write its
 hand-off notes before it is closed anyway.
 Default 300 · applies now
```

- `↑/↓` move, `←/→` or `Tab` change section, `/` filters by name, `Enter` edits, `Esc` back.
- Bool: Enter toggles. Choice: Enter cycles (or ←/→ while editing). Int/Text/Color/Key/Path:
  a one-line editor (existing `LineInput`) with validation message under it; Color shows a
  swatch; Key editing accepts "press the key" capture. MultilineText: opens `$VISUAL`/`$EDITOR`
  (fallback `vi`) on a temp file, like `git commit`; my call, multi-line editing on a phone
  terminal is otherwise impractical.
- `d` on a setting resets it to default (asks `y`).
- Changed-from-default settings are marked (`•`). Each save shows "saved · applies to new
  sessions" etc. `TmuxReload` settings regenerate tmux.conf and run `tmux source-file` on the
  sessions server.
- Wide layout: settings on the left, help text on the right (same split as list/preview).

### CLI

- `sessions config path` — print the file path.
- `sessions config check` — load, print warnings, exit 1 if any.
- `sessions config reset [--yes]` — rewrite the file with defaults (asks unless `--yes`;
  keeps a `.bak`).
- `sessions config edit` — open the file in `$VISUAL`/`$EDITOR`.

### Code changes

- New `src/config/{mod.rs (Config, load/save, watch), schema.rs (table), file.rs (toml_edit
  generation and edits)}`; new `src/tui/settings.rs` (screen).
- `Ctx` gains `config: Config`; every constant listed above reads from it instead
  (`sleep::SleepTimings::from(&config)`, `install::tmux_conf_contents(&config)`, theme colours
  move from `ui::theme` consts to a `Theme` built from config, `colors::convert` takes the theme,
  key handling in `app.rs` maps through a `Keymap`).
- `agent::find_program` takes the search dirs from config (`~` expanded at runtime — no machine
  paths baked in).
- Dependency: `toml_edit` (the editing library under Cargo).

### Testing

- Unit: generated default file parses back to `Config::default()`; table ↔ struct agreement;
  each kind's validation; invalid value → default + warning; unknown key → warning; save keeps a
  hand-written comment and an unknown key; key parsing and conflicts; detach key → tmux syntax.
- Integration: first run creates the file; a changed setting reaches behaviour (e.g.
  `sleep.keep_handoffs = 1`, `claude.remote_control = false` → no `--remote-control` in argv,
  `keys.new = "a"`); TUI settings screen edit → file updated, comment kept; hand edit → reload.
- Existing tests keep passing unchanged (no config file = defaults).

## Left to the builder

- Exact help texts (one line, plain language).
- Section order and screen styling within the existing theme.
- Whether `Applies::Restart` settings show a "restart to apply" flash.

## Risks

- Theme/keys touch many render and key-handling sites → do them as separate tasks with tests.
- `toml_edit` formatting of new keys added by the screen (a key missing from a hand-trimmed file)
  — append under the right section with its comment.
