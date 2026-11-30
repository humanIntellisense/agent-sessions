# Session Kinds (Codex + shell) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let `sessions` create and manage Codex sessions and plain shell sessions alongside Claude Code sessions, in the same list.

**Architecture:** Every `SessionRecord` gets a `kind` (`claude | codex | shell`, default `claude`). A new `src/agent/` module builds the launch argv per kind. Codex reports status through its own hooks, which are injected with `-c` overrides and call `sessions hook <Event> --agent codex`. Shell status comes from tmux's `#{pane_current_command}`. Features that only some kinds support (sleep, `/rename`, tokens, the interrupted tag) check the kind.

**Tech Stack:** Rust (edition as in `Cargo.toml`), ratatui/crossterm, clap, serde/serde_json, tmux on the dedicated `-L sessions` socket, bash fixtures for the fake agents.

**Spec:** `docs/superpowers/specs/2026-11-30-session-kinds-design.md`

## Global Constraints

- Existing `sessions.json` files must load unchanged: a missing `kind` means `claude`, and `claude_session_id` is accepted as an alias of `agent_session_id`.
- Claude sessions must launch with byte-for-byte the same argv as today (the existing `tests/ops.rs` and `tests/cli.rs` assertions must keep passing unedited, apart from the field rename).
- Never edit `~/.codex/config.toml` or `~/.codex/hooks.json`, and never set `CODEX_HOME`. If Task 1's spike shows `-c` cannot carry hooks, STOP and ask the user before doing anything else.
- Codex hooks must be no-ops outside managed sessions: `hook::handle` already returns early when `SESSIONS_ID` is unset, so keep that.
- Codex is optional: a missing `codex` binary must never break `install`, `restore` or Claude/shell sessions.
- Kind markers: none for Claude, `cx` for Codex, `$` for shell. Serialized kind names are lowercase: `"claude"`, `"codex"`, `"shell"`.
- Shells never count as "needs you"; sleep leaves shells running; renaming a Codex or shell session never types `/rename`.
- Version becomes `0.3.0`.
- Gates for every task: `cargo test --no-fail-fast` and `cargo clippy --all-targets -- -D warnings` (as in CI).

## Review Focus

1. **Upgrading with existing sessions:** a `sessions.json` written by 0.2.4 (no `kind`, has `claude_session_id`, `started` missing) loads, lists, resumes and restores exactly as before. → test in Task 2.
2. **A Codex session whose first start failed, or that was restarted before its first hook:** `agent_session_id` is still empty or unconfirmed, so a restart must launch `codex` new, never `codex resume ""`. → test in Task 3.
3. **A login shell given as a full path (`/usr/bin/zsh`), or shown by tmux as `-zsh`:** it must still read as `idle`, not `running zsh`. → test in Task 5.
4. **Codex not installed:** `sessions new --kind codex` fails with a clear "codex not found" error and leaves no half-made record; the TUI greys the option out; `install` only warns. → tests in Tasks 3 and 7.
5. **Boot restore with mixed kinds while one agent is broken:** a shell or Claude session must still come back when every Codex start fails (`restore_all` never stops at one failure). → test in Task 6.

---

### Task 1: Spike — confirm Codex hook injection and flags (throwaway, no product code)

**Files:**
- Modify: `docs/superpowers/specs/2026-11-30-session-kinds-design.md` (add a "Spike findings" section)

This settles the spec's main risk before anything is built. Use a scratch folder and a throwaway hook script that appends `$1` plus stdin to a log file.

- [ ] **Step 1:** In a scratch git folder, run interactive `codex` with the hooks passed by `-c` plus `--dangerously-bypass-hook-trust`, for example:
  `codex --dangerously-bypass-hook-trust -c 'features.hooks=true' -c 'hooks.SessionStart=[{hooks=[{type="command",command="/path/log.sh SessionStart"}]}]' -c 'hooks.Stop=[{hooks=[{type="command",command="/path/log.sh Stop"}]}]' "say hi"`
  Expected: the log has a SessionStart line whose JSON has `session_id`, then a Stop line. Try the matcher form (`{matcher="*",hooks=[…]}`) for PreToolUse too.
- [ ] **Step 2:** Confirm that `PermissionRequest` fires when Codex asks to run a command (use an untrusted folder and ask it to `ls /`), and write down the JSON fields (`tool_name`?).
- [ ] **Step 3:** Confirm that `codex resume <session_id> -c … --dangerously-bypass-hook-trust --add-dir <dir>` resumes the conversation and fires SessionStart again with the same id. Also check that `--add-dir` is accepted both with and without `resume`.
- [ ] **Step 4:** Note what Codex shows on first start in an untrusted folder (exact text), for Task 5's pane-blocker pattern.
- [ ] **Step 5:** Write the findings (exact working `-c` syntax, PermissionRequest fields, blocker text) into the spec under "Spike findings". **If Step 1 fails in every form, stop here and ask the user** (spec: Risks).
- [ ] **Step 6:** Commit: `git commit -m "docs: codex hook spike findings"`.

---

### Task 2: `Kind` and `agent_session_id` in the store

**Files:**
- Modify: `src/store.rs`, `src/tui/newflow.rs:names_store`, every `SessionRecord { … }` literal and every `claude_session_id` use (`src/ops.rs`, `src/hook.rs`, `src/sleep.rs`, tests)
- Test: `tests/store.rs`

**Interfaces:**
- Produces: `pub enum Kind { Claude, Codex, Shell }` in `src/store.rs` (`#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]`, `#[serde(rename_all = "lowercase")]`, `#[default] Claude`), plus `Kind::marker(self) -> &'static str` (`""`, `"cx"`, `"$"`) and `Kind::label(self) -> &'static str` (`"claude"`, `"codex"`, `"shell"`).
- Produces: `SessionRecord.kind: Kind` (`#[serde(default)]`), `SessionRecord.agent_session_id: String` (`#[serde(alias = "claude_session_id")]`), `Store.last_kind: Kind` (`#[serde(default)]`).

- [ ] **Step 1: Write failing tests** in `tests/store.rs`:
  - `loads_024_file_as_claude`: parse a JSON literal shaped like 0.2.4 output (`claude_session_id: "abc"`, no `kind`, no `started`) → `kind == Kind::Claude`, `agent_session_id == "abc"`, `started == true`, `last_kind == Kind::Claude`.
  - `kind_roundtrips_lowercase`: a record with `Kind::Codex` serializes with `"kind":"codex"` and `"agent_session_id"`, and reads back equal.
  - `markers`: `Kind::Claude.marker() == ""`, `Kind::Codex.marker() == "cx"`, `Kind::Shell.marker() == "$"`.
- [ ] **Step 2:** Run `cargo test --test store` → FAIL (no `Kind`).
- [ ] **Step 3:** Add `Kind`, the fields and the rename; fix every construction site (`kind: Kind::Claude` where it was implicit).
- [ ] **Step 4:** Run `cargo test --no-fail-fast` → all pass (existing suites untouched apart from the field rename).
- [ ] **Step 5:** Commit `feat: session kind field with back-compatible store`.

---

### Task 3: Per-kind launching (`src/agent/`), fake Codex, `ops::create` with kind

**Files:**
- Create: `src/agent/mod.rs`, `src/agent/claude.rs` (moved from `src/claude.rs`), `src/agent/codex.rs`, `src/agent/shell.rs`
- Delete: `src/claude.rs` (its contents move to `src/agent/claude.rs`; `login_shell` and `shell_argv` move to `src/agent/mod.rs`; update every `crate::claude::` caller, no compatibility shim)
- Modify: `src/lib.rs`, `src/ops.rs` (`Ctx`, `spawn`, `create`, `plan_launch`), `src/paths.rs`, `src/main.rs:99`, `src/tui/mod.rs:140`, `src/install.rs:214`
- Create: `tests/fixtures/fake-codex.sh`
- Modify: `tests/common/mod.rs` (`fake_codex()`, `ctx()` sets `codex_bin`)
- Test: `tests/agent.rs` (new), `tests/ops.rs`

**Interfaces:**
- Consumes: `Kind`, `SessionRecord.agent_session_id` (Task 2).
- Produces:
  - `pub fn find_program(name: &str, path_var: Option<&OsStr>, home: &Path, cache: &Path) -> Option<PathBuf>` in `src/agent/mod.rs`. Same search order as today's `find_claude`, with the fallback dirs reused for any name. `find_claude` is removed.
  - `Paths::program_path_cache(&self, name: &str) -> PathBuf` → `state_dir/<name>-path`. Keep the existing `claude_path_cache()` file name so 0.2.4's cache is still read.
  - `Ctx.codex_bin: Option<String>`: `SESSIONS_CODEX_BIN` if set, else `find_program("codex", …)`; `None` means not installed.
  - `pub fn launch_argv(ctx: &Ctx, rec: &SessionRecord, launch: &Launch) -> Result<Vec<String>>` in `src/agent/mod.rs`, dispatching on `rec.kind`. It returns the full argv handed to `tmux.new_session`, already wrapped by `shell_argv` for Claude and Codex. For Codex with `ctx.codex_bin == None` it returns `Err("codex not found — install it or set SESSIONS_CODEX_BIN")`.
  - `codex::codex_args(bin: &str, hook_flags: &[String], handoffs: &Path, launch: &Launch) -> Vec<String>`. New: `[bin, ..hook_flags, "--add-dir", handoffs, prompt?]`. Resume: `[bin, "resume", id, ..hook_flags, "--add-dir", handoffs]`. Apply the same leading-space guard for prompts starting with `-`. `hook_flags` comes from Task 4; until then pass `&[]`.
  - `shell::shell_args(shell: &str) -> Vec<String>` → `[shell, "-l"]` (not through `-lc`).
  - `ops::create(ctx, kind: Kind, name, dir, prompt) -> Result<SessionRecord>`: kind is the new 2nd parameter. `prompt` with `Kind::Shell` → `Err("shell sessions take no first task")`. Sets `store.last_kind = kind`.
  - `plan_launch`: for `Kind::Shell` always `Launch::New` with an empty id; for Codex, `!started` → `Launch::New` (never resume an unknown id). Codex `create` stores `agent_session_id = ""`.
  - `tests/fixtures/fake-codex.sh`: like `fake-claude.sh`, but it parses `resume <id>`, skips `-c <v>`, `--add-dir <v>` and `--dangerously-bypass-hook-trust`, invents an id (`codex-$$`) when new, and calls hooks as `"$SESSIONS_BIN" hook <Event> --agent codex`. Before Task 4 the `--agent` flag does not exist yet, so the fixture's hook calls fail silently (stderr goes to /dev/null) until then.

- [ ] **Step 1: Write failing tests** in `tests/agent.rs`:
  - `claude_argv_unchanged`: `launch_argv` for a Claude record equals `shell_argv(shell, claude_args(…))` from today's formula (copy the expected vector from `tests/ops.rs`).
  - `codex_new_args`: `codex_args("codex", &[], h, &New{prompt:Some("fix it")})` == `["codex","--add-dir",h,"fix it"]`; with prompt `"-x"` the last element is `" -x"`.
  - `codex_resume_args`: == `["codex","resume","ID","--add-dir",h]`.
  - `shell_args_login`: `shell_args("/usr/bin/zsh") == ["/usr/bin/zsh","-l"]`.
  - `find_program_uses_path_then_cache` (port the existing `find_claude` test to name `"codex"`).
- [ ] **Step 2: Write failing tests** in `tests/ops.rs`:
  - `create_codex_runs_fake_codex`: `create(ctx, Kind::Codex, "cx1", dir, Some("hello"))` → the fake's log shows argv containing `--add-dir` and `hello`, and `pwd=<dir>`.
  - `create_shell_runs_shell_in_dir`: after create, `tmux display -p -t shell1 '#{pane_current_path}'` == dir and the session is running.
  - `shell_rejects_prompt`: `create(ctx, Kind::Shell, "s", dir, Some("x"))` is an Err, and the store has no `s`.
  - `codex_missing_is_clean_error` (Review Focus 4): `ctx.codex_bin = None` → Err containing `"codex not found"`, and the store has no record.
  - `codex_restart_before_first_hook_starts_new` (Review Focus 2): record with `kind: Codex, started: false, agent_session_id: ""` → `start(ctx, name, Resume)` launches without the `resume` argument.
  - `create_sets_last_kind`.
- [ ] **Step 3:** Run `cargo test --test agent --test ops` → FAIL.
- [ ] **Step 4:** Implement the interfaces above. In `create`, validate the Codex binary and the shell prompt *before* `Store::update` pushes the record, so failures leave nothing behind.
- [ ] **Step 5:** Run `cargo test --no-fail-fast` and clippy → pass.
- [ ] **Step 6:** Commit `feat: launch codex and shell sessions`.

---

### Task 4: Codex hooks — injection flags and event mapping

**Files:**
- Modify: `src/install.rs` (add `codex_hook_flags`), `src/hook.rs`, `src/main.rs` (`Hook` subcommand), `src/agent/codex.rs` (use the flags)
- Test: `tests/hook.rs`, `tests/install.rs`, `tests/ops.rs`

**Interfaces:**
- Consumes: `codex_args` (Task 3); the exact `-c` syntax recorded in the spec's "Spike findings" (Task 1).
- Produces:
  - `pub const CODEX_HOOK_EVENTS: [&str; 7] = ["SessionStart","UserPromptSubmit","PreToolUse","PostToolUse","PermissionRequest","Stop","SessionEnd"]`.
  - `pub fn codex_hook_flags(bin: &Path) -> Vec<String>` in `src/install.rs`: `["--dangerously-bypass-hook-trust", "-c", "features.hooks=true", "-c", "hooks.<Ev>=[…command=\"<quoted bin> hook <Ev> --agent codex\"…]", …]`, in the shape the spike proved. Tool events get `matcher="*"`.
  - `pub enum Agent { Claude, Codex }` in `src/hook.rs`. `handle(paths, tmux, event, agent: Agent, sessions_id, stdin, now)`: `agent` is the new 4th parameter. `HookEvent` gains `PermissionRequest`.
  - CLI: `sessions hook <event> [--agent claude|codex]`, default `claude`.
- Mapping (from the spec) for `Agent::Codex`: SessionStart records `session_id` into `agent_session_id`, sets `started = true`, clears sleep, and does **not** store `transcript_path`. UserPromptSubmit, PreToolUse and PostToolUse → Working. PermissionRequest → Waiting with message `needs permission: <tool_name>`, or `needs permission` when there is no tool_name. Stop → Done, skipping the pending-rename branch. SessionEnd is ignored.

- [ ] **Step 1: Failing tests** in `tests/hook.rs`:
  - `codex_session_start_records_id_without_transcript`: status `transcript_path == None`, store `agent_session_id == "019d…"`, `started == true`.
  - `codex_permission_request_waits`: stdin `{"tool_name":"shell"}` → state Waiting, message `"needs permission: shell"`.
  - `codex_stop_done_and_no_rename_typed`: a record with `pending_rename` set → state Done, `pending_rename` unchanged.
  - `hook_without_sessions_id_is_noop_for_codex`.
- [ ] **Step 2: Failing tests** in `tests/install.rs`: `codex_hook_flags_cover_all_events`. The flags start with `--dangerously-bypass-hook-trust`, contain one `-c hooks.<Ev>=` for each of the 7 events, and every command contains `hook <Ev> --agent codex`.
- [ ] **Step 3: Failing test** in `tests/ops.rs`: `codex_status_and_resume_roundtrip`. Create a Codex session; wait until `read_status` is Done (the fake ran the prompt); `agent_session_id` starts with `codex-`; kill the tmux session; `start(…, Resume)` → the second launch's argv starts `[…, "resume", <that id>]`.
- [ ] **Step 4:** Run them → FAIL.
- [ ] **Step 5:** Implement. `codex_args` now receives `codex_hook_flags(&ctx.sessions_bin)`. Update the Task 3 argv tests to expect the flags.
- [ ] **Step 6:** Full test suite and clippy → pass. Commit `feat: codex status via hooks`.

---

### Task 5: Status for shells, and the kind in list rows

**Files:**
- Modify: `src/tmux.rs`, `src/view.rs` (`Row`, `effective_state`, `build_rows`, `pane_blocker`), `src/ops.rs:load_rows`, `src/main.rs` (`ls` output)
- Test: `tests/view.rs`, `tests/tmux.rs`, `tests/cli.rs`

**Interfaces:**
- Consumes: `Kind` (Task 2).
- Produces:
  - `Tmux::pane_commands(&self) -> Result<HashMap<String, String>>`: one `list-panes -a -F '#{session_name}\t#{pane_current_command}'` call, keeping the first pane per session.
  - `pub fn shell_state(login_shell: &str, current_cmd: &str) -> (State, Option<String>)` in `src/view.rs`. It compares `basename(login_shell)` with `current_cmd.trim_start_matches('-')`. Equal → `(State::Done, None)`, shown as `idle`. Otherwise → `(State::Working, Some(current_cmd))`.
  - `Row.kind: Kind`. `build_rows` gains a `pane_cmds: &HashMap<String,String>` and a `login_shell: &str` parameter. For shell rows it uses `shell_state` instead of a status file, gives no tokens, and never adds the `interrupted` tag.
  - `rank()`: a shell row never ranks as Waiting (shells are never "needs you").
  - `pane_blocker(pane, kind)`: the existing Claude patterns, plus the Codex trust or login text recorded in Task 1, with the message `"Codex asks whether you trust this folder — attach to answer"`. Shells → None.
  - `sessions ls`: a KIND column (`claude`/`codex`/`shell`), and `idle` as the state label for idle shells.

- [ ] **Step 1: Failing tests** in `tests/view.rs`:
  - `shell_state_cases` (Review Focus 3): `("/usr/bin/zsh","zsh")` → Done/None; `("/usr/bin/zsh","-zsh")` → Done/None; `("/bin/bash","npm")` → Working/Some("npm").
  - `shell_row_has_no_tokens_or_interrupted`: even with a stale status file that says interrupted.
  - `codex_row_has_no_tokens`.
  - `codex_pane_blocker`: the spike's text → Some(message containing "Codex").
- [ ] **Step 2: Failing test** in `tests/tmux.rs`: `pane_commands_reports_foreground`. Start a session running `sleep 30` → the map shows `"sleep"`.
- [ ] **Step 3: Failing test** in `tests/cli.rs`: `ls_shows_kind_column`.
- [ ] **Step 4:** Run → FAIL. Implement. Run the full suite and clippy → pass.
- [ ] **Step 5:** Commit `feat: shell status from tmux and kind in rows`.

---

### Task 6: Kind-aware restore, rename and sleep

**Files:**
- Modify: `src/ops.rs` (`restore_all`, `rename`), `src/sleep.rs` (`sleep_sessions`)
- Test: `tests/ops.rs`, `tests/sleep.rs`

**Interfaces:**
- Consumes: `Kind`, `Ctx.codex_bin`, the fake Codex (Tasks 2–4).
- Behaviour:
  - `restore_all` marks `interrupted` only for agent kinds, and restarts shells with `Launch::New`.
  - `rename` types `/rename` only when `kind == Claude`. For other kinds it never sets `pending_rename`.
  - `sleep_sessions` filters out `Kind::Shell` (they stay running). Codex sleeps by the same `sleep_one` path, since the fake Codex writes notes the same way as the fake Claude.

- [ ] **Step 1: Failing tests:**
  - `restore_mixed_kinds_survives_broken_codex` (Review Focus 5): Claude, shell and Codex records; `ctx.codex_bin` points at a script that runs `exit 1`; `restore_all` → `started` contains the Claude and shell names, and `failed` contains only the Codex one.
  - `restore_shell_no_interrupted_tag`.
  - `rename_codex_sends_no_slash_rename`: the fake Codex log shows no `input=/rename`, and `pending_rename` is None.
  - `sleep_skips_shells` (tests/sleep.rs): after `sleep_sessions(None)`, the shell is still running and has no `sleep` info.
  - `codex_sleep_and_wake`: sleep writes notes (`handoff_ok == true`); `wake` launches a new Codex (no `resume`) whose prompt is `wake_prompt(…)`.
- [ ] **Step 2:** Run → FAIL. Implement. Run the full suite and clippy → pass.
- [ ] **Step 3:** Commit `feat: kind-aware restore, rename and sleep`.

---

### Task 7: TUI type step, kind markers, CLI `--kind`, install warning

**Files:**
- Modify: `src/tui/newflow.rs`, `src/tui/app.rs:168`, `src/tui/mod.rs:140`, `src/tui/ui.rs` (tabs and help), `src/main.rs` (`New --kind`, about text), `src/install.rs` (codex warning)
- Test: `tests/tui_flows.rs`, `tests/tui_list.rs`, `tests/cli.rs`, `tests/install.rs`

**Interfaces:**
- Consumes: `ops::create(ctx, kind, …)`, `Store.last_kind`, `Row.kind`, `Kind::marker`, `Ctx.codex_bin`.
- Produces:
  - `NewFlow::Type { highlighted: Kind, codex_available: bool, recent: Vec<PathBuf> }` is the first state. `NewFlow::start(recent, cwd, last_kind: Kind, codex_available: bool)`. Keys: ↑/↓, `c`/`x`/`s`, Enter (→ Folder), Esc (cancel). `x` and Enter on Codex do nothing when `!codex_available`. The kind is carried through `Folder`, `Name` and `Prompt`. For a shell, Enter on Name returns `FlowResult::Create` directly (no Prompt step). Step labels: `(1/4)…(4/4)`, or `(1/3)…(3/3)` for a shell.
  - `FlowResult::Create { kind, dir, name, prompt }`, and `Action::Create` carries the kind.
  - Text, copied from the spec: header ` new session · type (1/4)`, lines `c  Claude Code`, `x  Codex`, `s  shell`, hint ` ↑/↓ or c/x/s · Enter next · Esc cancel`. The unavailable line reads `x  Codex (codex not found)` in the hint colour.
  - Tabs: render `kind.marker()` plus a space before the name when the marker is non-empty, in the dim/hint colour. The help screen lists `cx = Codex, $ = shell`.
  - CLI: `New { …, #[arg(long, value_enum, default_value = "claude")] kind }` (derive `clap::ValueEnum` on `Kind`). Top-level `about`: `"Keyboard-first manager for Claude Code, Codex and shell sessions in tmux"`.
  - `sessions install` prints `Note: codex not found; Codex sessions will be unavailable.` when `find_program("codex", …)` is None, and exits 0.

- [ ] **Step 1: Failing tests** in `tests/tui_flows.rs`:
  - `type_step_defaults_to_last_kind`: `NewFlow::start(…, Kind::Codex, true)` highlights Codex.
  - `claude_fast_path`: `n`, Enter, then the folder, name and prompt steps as in the existing test → `Create{kind: Claude,…}`.
  - `shell_flow_skips_prompt`: `s`, Enter, folder Enter, name Enter → `Create{kind: Shell, prompt: None}`.
  - `codex_disabled_when_missing`: `x` with `codex_available=false` stays on Type, highlighted is not Codex.
- [ ] **Step 2: Failing tests** in `tests/tui_list.rs`: `tabs_show_kind_markers`. A rendered buffer at width 45 shows `cx codexy` and `$ shelly`, and the Claude tab name has no prefix.
- [ ] **Step 3: Failing tests:** `new_kind_shell_cli` in `tests/cli.rs` (`sessions new s1 --kind shell --dir …` → `ls` shows `shell`); `--kind shell --prompt x` exits non-zero. `install_warns_missing_codex` in `tests/install.rs` (empty PATH → stdout contains `codex not found`, exit 0).
- [ ] **Step 4:** Run → FAIL. Implement. Run the full suite and clippy → pass.
- [ ] **Step 5:** Commit `feat: choose session kind in TUI and CLI`.

---

### Task 8: Docs, version, real-Codex smoke test

**Files:**
- Modify: `README.md`, `docs/MANUAL.md`, `Cargo.toml` (`version = "0.3.0"`), `Cargo.lock`
- Create: `docs/superpowers/plans/2026-11-30-session-kinds-check.md` (manual checklist, in the style of the existing `*-check.md` files)

- [ ] **Step 1:** README/MANUAL. Describe the three kinds, the feature matrix from the spec, the markers and `--kind`. Note that Codex has no Remote Control or token count. Note that `--dangerously-bypass-hook-trust` also skips trust prompts for any other Codex hooks you have configured (spec: Risks). Note that a 0.3.0 `sessions.json` is not readable by 0.2.x.
- [ ] **Step 2:** Bump the version to 0.3.0 and run `cargo build --release`.
- [ ] **Step 3:** Real smoke test on the tmux socket `sessions-smoke` (as in the earlier smoke run). Create a real Codex session with a first task: the tab goes spinner → ✓. Make Codex request a permission: the tab shows ● "needs permission". Kill tmux, run `sessions restore`: same conversation (ask "what did I ask you first?"). Run `sessions sleep` then `wake`: notes exist and the new session reads them. Create a shell session, run `sleep 20` in it: the tab shows `⠿ sleep` and then `idle`. Write the results into the check file.
- [ ] **Step 4:** Commit `docs: codex and shell sessions; version 0.3.0`.
