//! The settings table: every setting, its type, default, help text and when it applies.
//! The default file, validation and the settings screen are all generated from this list.

/// When a changed setting takes effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applies {
    Now,
    NewSessions,
    Restart,
    TmuxReload,
}

impl Applies {
    pub fn text(self) -> &'static str {
        match self {
            Applies::Now => "applies now",
            Applies::NewSessions => "applies to sessions started after the change",
            Applies::Restart => "applies the next time the list opens",
            Applies::TmuxReload => "applies to tmux right away",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKind {
    Bool,
    Int { min: i64, max: i64 },
    Text,
    TextList,
    /// "#rrggbb"
    Color,
    /// a key name such as "n", "ctrl+s", "enter"
    Key,
    Choice(&'static [&'static str]),
    /// empty = automatic
    Path,
    MultilineText,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultValue {
    Bool(bool),
    Int(i64),
    Text(&'static str),
    List(&'static [&'static str]),
}

#[derive(Debug, Clone, Copy)]
pub struct Setting {
    /// "section.name"
    pub key: &'static str,
    pub kind: SettingKind,
    pub default: DefaultValue,
    pub help: &'static str,
    pub applies: Applies,
}

impl Setting {
    pub fn section(&self) -> &'static str {
        self.key.split_once('.').map_or(self.key, |(s, _)| s)
    }
    pub fn name(&self) -> &'static str {
        self.key.split_once('.').map_or(self.key, |(_, n)| n)
    }
}

pub const HANDOFF_PROMPT: &str = "We are pausing this session now. It will be closed and restarted later with an empty context, and the next session will rely only on your notes.
Stop any work in progress. Do not start anything new.
Write hand-off notes in Markdown covering:
1. Goal: what this session is trying to achieve.
2. Done: what has been completed so far.
3. In progress: what was underway when we paused, and its exact state.
4. Next steps: what to do next, in order.
5. Open questions and decisions: anything waiting on the user or undecided.
6. Relevant files and commands: paths, branches, commands to run or check.
Write the notes to: {path}
Reply only with \"hand-off written\" when the file is saved.";
pub const WAKE_CONTINUE: &str = "Read your hand-off notes at {path} and continue the task from where it was left.";
pub const WAKE_WAIT: &str = "Read your hand-off notes at {path} for context. Do not start any work; wait for instructions.";

pub const SHELL_NAMES: &[&str] = &["sh", "bash", "zsh", "fish", "dash", "ksh", "mksh", "tcsh", "csh", "nu"];
pub const SEARCH_DIRS: &[&str] =
    &["~/.local/bin", "~/.claude/local", "~/.npm-global/bin", "/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"];

use Applies::*;
use DefaultValue as D;
use SettingKind as K;

const fn s(key: &'static str, kind: SettingKind, default: DefaultValue, help: &'static str, applies: Applies) -> Setting {
    Setting { key, kind, default, help, applies }
}

const fn color(key: &'static str, default: &'static str, help: &'static str) -> Setting {
    s(key, K::Color, D::Text(default), help, Now)
}

const fn key(key: &'static str, default: &'static str, help: &'static str) -> Setting {
    s(key, K::Key, D::Text(default), help, Now)
}

pub static SETTINGS: &[Setting] = &[
    // general
    s("general.default_kind", K::Choice(&["last", "claude", "codex", "shell"]), D::Text("last"),
      "Kind preselected when you create a session: the one used last, or always claude, codex or shell.", Now),
    s("general.recent_folders", K::Int { min: 1, max: 100 }, D::Int(20),
      "How many recently used folders the new-session flow remembers.", Now),
    s("general.start_timeout_ms", K::Int { min: 100, max: 120_000 }, D::Int(5000),
      "How long a start waits to confirm the session came up, in milliseconds.", Now),
    // claude
    s("claude.program", K::Path, D::Text(""),
      "Path of the claude program. Empty: found on PATH and in program_search.dirs.", NewSessions),
    s("claude.remote_control", K::Bool, D::Bool(true),
      "Start Claude with Remote Control, so sessions also show up in the Claude apps.", NewSessions),
    s("claude.extra_args", K::TextList, D::List(&[]),
      "Extra command-line arguments for claude, e.g. [\"--model\", \"opus\"].", NewSessions),
    // codex
    s("codex.program", K::Path, D::Text(""),
      "Path of the codex program. Empty: found on PATH and in program_search.dirs.", NewSessions),
    s("codex.extra_args", K::TextList, D::List(&[]),
      "Extra command-line arguments for codex, e.g. [\"--model\", \"gpt-5\"].", NewSessions),
    s("codex.writable_handoffs", K::Bool, D::Bool(true),
      "Let Codex's sandbox write the hand-off notes folder (needed for sleep).", NewSessions),
    // shell
    s("shell.program", K::Path, D::Text(""),
      "Shell for shell sessions and for starting agents. Empty: your login shell.", NewSessions),
    s("shell.idle_names", K::TextList, D::List(SHELL_NAMES),
      "Program names that mean a shell session is idle at its prompt.", Now),
    // program_search
    s("program_search.dirs", K::TextList, D::List(SEARCH_DIRS),
      "Folders searched for claude and codex when they are not on PATH (~ is your home).", Now),
    // sleep
    s("sleep.handoff_timeout_secs", K::Int { min: 10, max: 3600 }, D::Int(300),
      "How long a session may take to write its hand-off notes before it is closed anyway.", Now),
    s("sleep.idle_wait_secs", K::Int { min: 1, max: 600 }, D::Int(60),
      "How long to wait for a paused session to settle before asking for notes.", Now),
    s("sleep.stable_secs", K::Int { min: 1, max: 60 }, D::Int(3),
      "Seconds the screen must stay unchanged to count as settled.", Now),
    s("sleep.exit_grace_secs", K::Int { min: 1, max: 120 }, D::Int(10),
      "How long to wait for the agent to exit before its tmux session is closed.", Now),
    s("sleep.keep_handoffs", K::Int { min: 1, max: 100 }, D::Int(5),
      "How many hand-off notes to keep per session.", Now),
    s("sleep.handoff_prompt", K::MultilineText, D::Text(HANDOFF_PROMPT),
      "Message asking a session to write its hand-off notes. {path} is the notes file.", Now),
    s("sleep.wake_prompt_continue", K::MultilineText, D::Text(WAKE_CONTINUE),
      "First message on wake for a session that was working. {path} is the notes file.", Now),
    s("sleep.wake_prompt_wait", K::MultilineText, D::Text(WAKE_WAIT),
      "First message on wake for a session that was idle. {path} is the notes file.", Now),
    // restore
    s("restore.network_wait_secs", K::Int { min: 0, max: 3600 }, D::Int(120),
      "At boot, how long to wait for the network before restoring sessions.", Now),
    // ui
    s("ui.wide_columns", K::Int { min: 20, max: 1000 }, D::Int(100),
      "From this many columns the list shows the preview beside the tabs instead of below.", Now),
    s("ui.phone_tabs", K::Int { min: 1, max: 50 }, D::Int(5),
      "Most tabs shown at once in the narrow (phone) layout.", Now),
    s("ui.refresh_ms", K::Int { min: 200, max: 60_000 }, D::Int(1000),
      "How often the list reloads statuses and the preview, in milliseconds.", Restart),
    s("ui.spinner", K::Bool, D::Bool(true),
      "Animate the working indicator.", Now),
    s("ui.colors", K::Choice(&["auto", "truecolor", "256"]), D::Text("auto"),
      "Colour mode: auto (24-bit when the terminal says so), truecolor or 256.", Restart),
    // theme
    color("theme.background", "#1e1e2e", "Background."),
    color("theme.selected", "#2a2b3c", "Background of the selected tab."),
    color("theme.text", "#cdd6f4", "Normal text."),
    color("theme.name", "#a6e3a1", "Session names."),
    color("theme.folder", "#cba6f7", "Folders, and the bar marking the selected tab."),
    color("theme.waiting", "#fab387", "Sessions waiting for you."),
    color("theme.working", "#89b4fa", "Sessions working."),
    color("theme.done", "#a6e3a1", "Finished sessions and idle shells."),
    color("theme.muted", "#6c7086", "Ages, hints and stopped sessions."),
    color("theme.error", "#f38ba8", "Errors."),
    color("theme.claude", "#d97757", "The context-size mark on Claude tabs."),
    // tmux
    s("tmux.detach_key", K::Key, D::Text("ctrl+q"),
      "Key that leaves a session and returns to the list (ctrl+<letter>).", TmuxReload),
    s("tmux.history_lines", K::Int { min: 100, max: 1_000_000 }, D::Int(50_000),
      "Scrollback lines kept per session.", TmuxReload),
    s("tmux.mouse", K::Bool, D::Bool(false),
      "Mouse support inside sessions.", TmuxReload),
    s("tmux.status_bar", K::Bool, D::Bool(true),
      "Show the bar with the session name inside sessions.", TmuxReload),
    // keys
    key("keys.new", "n", "New session."),
    key("keys.rename", "r", "Rename the selected session."),
    key("keys.delete", "d", "Delete the selected session."),
    key("keys.start", "s", "Start a stopped session / wake an asleep one."),
    key("keys.start_fresh", "S", "Start the selected session with a new conversation."),
    key("keys.sleep", "z", "Sleep the selected session (pressed twice: all sessions)."),
    key("keys.sleep_all", "Z", "Sleep all sessions."),
    key("keys.filter", "/", "Filter by name."),
    key("keys.help", "?", "Show the keys."),
    key("keys.settings", "ctrl+s", "Open the settings."),
    key("keys.quit", "q", "Close the list (sessions keep running)."),
    key("keys.down", "j", "Move down (the arrow keys always work too)."),
    key("keys.up", "k", "Move up (the arrow keys always work too)."),
];

pub fn find(key: &str) -> Option<&'static Setting> {
    SETTINGS.iter().find(|s| s.key == key)
}
