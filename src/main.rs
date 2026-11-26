use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "sessions", about = "Keyboard-first manager for Claude Code sessions in tmux")]
struct Cli {
    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Internal: called by Claude Code hooks
    #[command(hide = true)]
    Hook { event: String },
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Some(Cmd::Hook { event }) => std::process::exit(sessions::hook::run_from_env(&event)),
        None => eprintln!("TUI not built yet"),
    }
}
