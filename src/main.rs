use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use sessions::ops::{self, Ctx, StartMode};
use sessions::{install, sleep, tmux, view};
use std::path::PathBuf;

#[derive(Subcommand)]
enum ConfigCmd {
    Path,
    Check,
    Reset {
        #[arg(long)]
        yes: bool,
    },
    Edit,
}

#[derive(Parser)]
#[command(name = "sessions", version, about = "Keyboard-first manager for Claude Code, Codex and shell sessions in tmux")]
struct Cli {
    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    New {
        name: String,
        #[arg(long, value_enum, default_value = "claude")]
        kind: sessions::store::Kind,
        #[arg(long)]
        dir: Option<PathBuf>,
        #[arg(long)]
        prompt: Option<String>,
        #[arg(long)]
        attach: bool,
    },
    Ls,
    Attach { name: String },
    Restore {
        #[arg(long)]
        wait_network: bool,
    },
    Sleep { names: Vec<String> },
    Wake { names: Vec<String> },
    Install,
    Update {
        #[arg(long)]
        yes: bool,
    },
    Uninstall {
        #[arg(long)]
        purge: bool,
    },
    Config {
        #[command(subcommand)]
        action: ConfigCmd,
    },
    #[command(hide = true)]
    Hook {
        event: String,
        #[arg(long, default_value = "claude")]
        agent: String,
    },
}

fn main() {
    let cli = Cli::parse();
    if let Some(Cmd::Hook { event, agent }) = &cli.command {
        std::process::exit(sessions::hook::run_from_env(event, agent));
    }
    if let Some(Cmd::Update { yes }) = &cli.command {
        match update_cmd(*yes) {
            Ok(code) => std::process::exit(code),
            Err(e) => {
                eprintln!("error: {e:#}");
                std::process::exit(1);
            }
        }
    }
    if let Some(Cmd::Config { action }) = &cli.command {
        match config_cmd(action) {
            Ok(code) => std::process::exit(code),
            Err(e) => {
                eprintln!("error: {e:#}");
                std::process::exit(1);
            }
        }
    }
    let needs_tmux = !matches!(cli.command, Some(Cmd::Uninstall { .. }));
    if needs_tmux && !tmux::is_installed() {
        eprintln!("tmux is required: {}", install::tmux_install_hint());
        std::process::exit(1);
    }
    match run(cli.command) {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("error: {e:#}");
            std::process::exit(1);
        }
    }
}

fn apply_tmux_quietly() {
    if tmux::is_installed()
        && let Ok(ctx) = Ctx::from_env()
        && let Err(e) = install::apply_tmux_settings(&ctx)
    {
        eprintln!("tmux settings: {e:#}");
    }
}

fn update_cmd(yes: bool) -> Result<i32> {
    use sessions::update::{self, Check};
    use std::io::{BufRead, IsTerminal, Write};
    let source = update::Source::from_env();
    let latest = match update::check(&source, env!("CARGO_PKG_VERSION"))? {
        Check::UpToDate { current } => {
            println!("sessions {current} is the latest version");
            return Ok(0);
        }
        Check::Available { current, latest } => {
            println!("sessions {current} → {latest}  {}", update::release_page(&latest));
            latest
        }
    };
    if !yes {
        if !std::io::stdin().is_terminal() {
            println!("Run 'sessions update --yes' to install it.");
            return Ok(0);
        }
        update_target()?;
        print!("Install? [y/N] ");
        std::io::stdout().flush()?;
        let mut answer = String::new();
        std::io::stdin().lock().read_line(&mut answer)?;
        if !matches!(answer.trim().to_lowercase().as_str(), "y" | "yes") {
            println!("Not installed.");
            return Ok(0);
        }
    }
    let exe = update_target()?;
    let target = update::target_triple().ok_or_else(|| {
        anyhow::anyhow!(
            "no prebuilt binary for {} {}; build from source: cargo install --git https://github.com/humanIntellisense/agent-sessions --force",
            std::env::consts::OS,
            std::env::consts::ARCH
        )
    })?;
    update::install(&source, &latest, target, &exe)?;
    println!("Installed {latest} at {}. Running sessions keep going; reopen the sessions list to use the new version.", exe.display());
    Ok(0)
}

fn update_target() -> Result<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    sessions::update::install_location(&std::env::current_exe()?, &home)
}

fn config_cmd(action: &ConfigCmd) -> Result<i32> {
    use sessions::config;
    let paths = sessions::paths::Paths::from_env()?;
    let file = paths.config_file();
    let check = |file: &std::path::Path| -> Result<i32> {
        let loaded = config::load(file)?;
        if loaded.warnings.is_empty() {
            println!("{}: no problems", file.display());
            return Ok(0);
        }
        for w in &loaded.warnings {
            println!("{w}");
        }
        Ok(1)
    };
    match action {
        ConfigCmd::Path => {
            println!("{}", file.display());
            Ok(0)
        }
        ConfigCmd::Check => {
            config::ensure_file(&file)?;
            check(&file)
        }
        ConfigCmd::Reset { yes } => {
            if !yes {
                eprint!("Put every setting in {} back to its default? [y/N] ", file.display());
                let mut answer = String::new();
                std::io::stdin().read_line(&mut answer)?;
                if !matches!(answer.trim(), "y" | "Y" | "yes") {
                    eprintln!("nothing changed");
                    return Ok(1);
                }
            }
            if file.exists() {
                let bak = file.with_extension("conf.bak");
                std::fs::copy(&file, &bak).with_context(|| format!("keeping a copy at {}", bak.display()))?;
                println!("old settings kept in {}", bak.display());
            }
            std::fs::create_dir_all(&paths.config_dir)?;
            sessions::fsutil::write_atomic(&file, config::default_file().as_bytes())?;
            println!("{}: every setting is back to its default", file.display());
            apply_tmux_quietly();
            Ok(0)
        }
        ConfigCmd::Edit => {
            config::ensure_file(&file)?;
            config::open_in_editor(&file)?;
            apply_tmux_quietly();
            check(&file)
        }
    }
}

fn names_opt(names: &[String]) -> Option<&[String]> {
    (!names.is_empty()).then_some(names)
}

fn attach(ctx: &Ctx, name: &str) -> Result<i32> {
    if !ops::running(ctx).contains(name) {
        ops::start(ctx, name, StartMode::Auto)?;
    }
    let status = ctx.tmux.attach_command(name).status().context("running tmux attach")?;
    Ok(status.code().unwrap_or(0))
}

fn run(cmd: Option<Cmd>) -> Result<i32> {
    let ctx = Ctx::from_env()?;
    if cmd.is_some() {
        for w in &ctx.config_warnings {
            eprintln!("settings: {w}");
        }
    }
    match cmd {
        None => {
            sessions::tui::run(ctx)?;
            Ok(0)
        }
        Some(Cmd::New { name, kind, dir, prompt, attach: then_attach }) => {
            let dir = match dir {
                Some(d) => d,
                None => std::env::current_dir()?,
            };
            ops::create(&ctx, kind, &name, &dir, prompt.as_deref())?;
            println!("started {name}");
            if then_attach { attach(&ctx, &name) } else { Ok(0) }
        }
        Some(Cmd::Ls) => {
            let (rows, _) = ops::load_rows(&ctx)?;
            for r in &rows {
                let mut line =
                    format!("{} {:<20} {:<6} {:<8} {}", view::glyph(r.state), r.name, r.kind.label(), r.label(), r.dir_short);
                for tag in &r.tags {
                    line.push_str(&format!(" · {tag}"));
                }
                if let Some(m) = r.message.as_ref().or(r.restore_error.as_ref()) {
                    line.push_str(&format!("  {m}"));
                }
                println!("{line}");
            }
            println!("{} need you", view::needs_you(&rows));
            Ok(0)
        }
        Some(Cmd::Attach { name }) => attach(&ctx, &name),
        Some(Cmd::Restore { wait_network }) => {
            if wait_network && !install::wait_network(std::time::Duration::from_secs(ctx.config.restore.network_wait_secs)) {
                eprintln!("network not reachable after {}s; restoring anyway", ctx.config.restore.network_wait_secs);
            }
            let report = ops::restore_all(&ctx);
            for n in &report.started {
                println!("started {n}");
            }
            for (n, e) in &report.failed {
                println!("failed  {n}: {e}");
            }
            Ok(if report.failed.is_empty() { 0 } else { 1 })
        }
        Some(Cmd::Sleep { names }) => {
            let limit = sleep::duration_text(ctx.config.sleep.handoff_timeout_secs);
            println!("sleeping… (each session writes its hand-off notes, up to {limit})");
            let outcomes = sleep::sleep_sessions(&ctx, names_opt(&names), &sleep::SleepTimings::from_config(&ctx.config))?;
            for o in &outcomes {
                match &o.reason {
                    None => println!("z {}  hand-off written", o.name),
                    Some(r) => println!("z {}  {r}", o.name),
                }
            }
            println!("{}", sleep::summary(&outcomes));
            Ok(0)
        }
        Some(Cmd::Wake { names }) => {
            let mut code = 0;
            for (n, r) in sleep::wake(&ctx, names_opt(&names)) {
                match r {
                    Ok(()) => println!("woke {n}"),
                    Err(e) => {
                        println!("failed {n}: {e:#}");
                        code = 1;
                    }
                }
            }
            Ok(code)
        }
        Some(Cmd::Install) => {
            install::install(&ctx.paths, &ctx.sessions_bin, &ctx.config)?;
            Ok(0)
        }
        Some(Cmd::Uninstall { purge }) => {
            install::uninstall(&ctx.paths, purge)?;
            Ok(0)
        }
        Some(Cmd::Hook { .. } | Cmd::Config { .. } | Cmd::Update { .. }) => unreachable!("handled in main"),
    }
}
