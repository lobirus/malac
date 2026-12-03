//! Command-line parsing and dispatch.

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::Result;
use clap::{Args, Parser, Subcommand};
use malac_core::permission::Mode;

use crate::protocol::{Launch, TabOptions, WorkspaceChoice};
use crate::{commands, daemon, plugins, project, remotes, repl, tui, voice, web};

/// Multi-Agent Loop for Autonomous Coding. `malac <prompt>` starts working
/// on the prompt right away; `malac` alone opens an interactive session.
#[derive(Parser)]
#[command(name = "malac", version, args_conflicts_with_subcommands = true)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    #[command(flatten)]
    run: RunArgs,
}

/// Fallback parser used when the prompt happens to start with a subcommand name.
#[derive(Parser)]
#[command(name = "malac")]
struct PromptOnly {
    #[command(flatten)]
    run: RunArgs,
}

#[derive(Args, Debug, Clone, Default)]
pub struct RunArgs {
    /// What to do. Quote it or not; everything after the options is the prompt.
    #[arg(trailing_var_arg = true)]
    pub prompt: Vec<String>,
    #[command(flatten)]
    pub session: SessionOptions,
    /// Exit after answering the prompt instead of staying interactive.
    #[arg(short, long)]
    pub print: bool,
    /// Stream events as JSON lines instead of rendering them.
    #[arg(long)]
    pub json: bool,
    /// Use the line-based interface instead of the full-screen one.
    #[arg(long)]
    pub plain: bool,
    /// Continue the most recent conversation in this directory.
    #[arg(short = 'c', long = "continue")]
    pub continue_last: bool,
    /// Resume a conversation by id.
    #[arg(short, long)]
    pub resume: Option<String>,
    /// Open a new tab, in the session and workspace last used.
    #[arg(short = 'n', long = "new", conflicts_with = "tab")]
    pub new_tab: bool,
    /// Start a new session, with a workspace for this folder.
    #[arg(short = 'N', long, conflicts_with = "session_name")]
    pub new_session: bool,
    /// Open a session by name or id.
    #[arg(short = 's', long = "session", value_name = "SESSION")]
    pub session_name: Option<String>,
    /// Open a workspace by name, or any folder by path (`-w .`).
    #[arg(short = 'w', long)]
    pub workspace: Option<String>,
    /// Open a tab by name, id or its number in the workspace.
    #[arg(short = 't', long)]
    pub tab: Option<String>,
    /// Name the new tab, or with -N the new session.
    #[arg(long)]
    pub name: Option<String>,
    /// Use the daemon of a saved connection (`malac remote list`) instead
    /// of this machine's; `local` is this machine.
    #[arg(short = 'C', long = "connect", value_name = "NAME")]
    pub connect: Option<String>,
}

/// Options shared by the terminal and `malac web`.
#[derive(Args, Debug, Clone, Default)]
pub struct SessionOptions {
    /// Model as provider/model, e.g. lora/smart.
    #[arg(short, long)]
    pub model: Option<String>,
    /// Apply a [profiles.<name>] section from the config.
    #[arg(long)]
    pub profile: Option<String>,
    /// Permission mode: ask, edits or autopilot.
    #[arg(long)]
    pub mode: Option<Mode>,
    /// Never ask for permission (same as --mode autopilot).
    #[arg(short = 'y', long)]
    pub autopilot: bool,
    /// Working directory.
    #[arg(long)]
    pub cwd: Option<PathBuf>,
    /// Do not connect the computer and browser control service.
    #[arg(long)]
    pub no_control: bool,
    /// Show model reasoning as it streams.
    #[arg(short, long)]
    pub verbose: bool,
}

impl SessionOptions {
    /// The options that apply to a daemon tab.
    pub fn tab_options(&self) -> TabOptions {
        TabOptions {
            model: self.model.clone(),
            mode: if self.autopilot {
                Some(Mode::Autopilot)
            } else {
                self.mode
            },
            profile: self.profile.clone(),
            no_control: self.no_control,
        }
    }
}

impl RunArgs {
    /// What these arguments ask a daemon client to open.
    pub fn launch(&self, cwd: &std::path::Path, prompt: &str) -> Launch {
        let workspace = match (&self.session_name, self.new_session) {
            (Some(selector), _) => WorkspaceChoice::Open(selector.clone()),
            (None, true) => WorkspaceChoice::New,
            (None, false) => WorkspaceChoice::Last,
        };
        Launch {
            workspace,
            folder: self.workspace.clone(),
            tab: self.tab.clone(),
            new_tab: self.new_tab,
            cwd: cwd.to_path_buf(),
            name: self.name.clone(),
            session: self.resume.clone(),
            continue_last: self.continue_last,
            prompt: (!prompt.trim().is_empty()).then(|| prompt.to_owned()),
            attachments: Vec::new(),
            options: self.session.tab_options(),
        }
    }
}

#[derive(Subcommand)]
enum Command {
    /// Make sure the daemon runs and print or open its web UI.
    Web(web::WebArgs),
    /// Run, start, stop or inspect the background daemon.
    Daemon {
        #[command(subcommand)]
        action: Option<daemon::DaemonAction>,
    },
    /// List sessions with their workspaces and tabs; rename or delete them.
    #[command(alias = "workspaces")]
    Sessions {
        #[command(subcommand)]
        action: Option<commands::SessionsAction>,
    },
    /// List, show or delete saved conversations.
    Conversations {
        #[command(subcommand)]
        action: Option<commands::ConversationsAction>,
    },
    /// Add or list model providers.
    Provider {
        #[command(subcommand)]
        action: commands::ProviderAction,
    },
    /// Show configuration paths and the resolved configuration.
    Config {
        #[command(subcommand)]
        action: Option<commands::ConfigAction>,
    },
    /// List, search or reindex long-term memory.
    Memory {
        #[command(subcommand)]
        action: Option<commands::MemoryAction>,
    },
    /// List the models every configured provider offers.
    Models,
    /// Update malac to the latest release.
    Update {
        /// Only check whether an update is available.
        #[arg(long)]
        check: bool,
    },
    /// Show connected MCP servers and their tools.
    Mcp,
    /// Manage plugins and the marketplaces they come from.
    Plugin {
        #[command(subcommand)]
        action: plugins::PluginAction,
    },
    /// Build or update the project index (.malac/index.md).
    Index(project::IndexArgs),
    /// Show the instruction files, docs, index, skills, commands and plugins a session here uses.
    Context(project::ContextArgs),
    /// Pair devices, list and revoke them, and save connections to daemons elsewhere.
    Remote {
        #[command(subcommand)]
        action: Option<remotes::RemoteAction>,
    },
    /// Give the daemon a public address through cloudflared, ngrok or Tailscale.
    Tunnel(remotes::TunnelArgs),
    /// Dictation, speech and talk mode: their status and settings, and
    /// using them from the terminal.
    Voice(voice::VoiceArgs),
    /// Run the computer and browser control service (`malac-control`).
    Control {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
}

/// One of malac's commands, as `/malac` in the terminal UI completes it.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandHelp {
    /// The words after `malac`, such as `provider list`.
    pub path: String,
    /// What it takes, such as `<command>` or `<name>`.
    pub args: String,
    pub about: String,
}

/// malac's commands and their subcommands, hidden ones left out.
pub fn command_help() -> &'static [CommandHelp] {
    use clap::CommandFactory;
    static HELP: std::sync::OnceLock<Vec<CommandHelp>> = std::sync::OnceLock::new();
    HELP.get_or_init(|| {
        let cli = Cli::command();
        let shown = |c: &&clap::Command| !c.is_hide_set() && c.get_name() != "help";
        let mut help = Vec::new();
        for command in cli.get_subcommands().filter(shown) {
            help.push(help_of(command, command.get_name()));
            for sub in command.get_subcommands().filter(shown) {
                let path = format!("{} {}", command.get_name(), sub.get_name());
                help.push(help_of(sub, &path));
            }
        }
        help
    })
}

fn help_of(command: &clap::Command, path: &str) -> CommandHelp {
    let args = if command.has_subcommands() {
        "<command>".to_owned()
    } else {
        let args: Vec<String> = command
            .get_positionals()
            .filter(|a| !a.is_hide_set())
            .map(|a| {
                let name = a
                    .get_value_names()
                    .and_then(|names| names.first())
                    .map_or_else(|| a.get_id().to_string(), ToString::to_string)
                    .to_lowercase();
                if a.is_required_set() {
                    format!("<{name}>")
                } else {
                    format!("[{name}]")
                }
            })
            .collect();
        args.join(" ")
    };
    CommandHelp {
        path: path.to_owned(),
        args,
        about: command
            .get_about()
            .map(ToString::to_string)
            .unwrap_or_default(),
    }
}

/// Checks `words`, what follows `malac`, for `/malac` in the terminal UI:
/// they must be one of its commands, never a prompt, and one that runs
/// without a terminal and without stopping the daemon that runs it.
pub fn check_subcommand(words: &[String]) -> std::result::Result<(), String> {
    use clap::error::ErrorKind;
    let Some(first) = words.first() else {
        return Err("type a command: /malac models, /malac provider list, /malac help".into());
    };
    let args = std::iter::once("malac").chain(words.iter().map(String::as_str));
    match Cli::try_parse_from(args) {
        Ok(cli) if cli.command.is_some() => {}
        Ok(_) => {
            return Err(format!(
                "{first} is not a malac command; /malac help lists them"
            ));
        }
        Err(err)
            if matches!(
                err.kind(),
                ErrorKind::DisplayHelp
                    | ErrorKind::DisplayVersion
                    | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
            ) => {}
        Err(err) => {
            let text = err.to_string();
            let line = text.lines().next().unwrap_or_default();
            return Err(line.trim_start_matches("error: ").to_owned());
        }
    }
    let second = words.get(1).map_or("", String::as_str);
    match (first.as_str(), second) {
        ("daemon", "run" | "stop" | "restart") => {
            Err("use the Connection menu to restart or stop the daemon".into())
        }
        ("voice", "talk") => Err("talk mode needs this terminal: use /talk".into()),
        ("voice", "dictate") => Err("dictation needs this terminal: press Ctrl-X".into()),
        ("control", _) => Err("the control service runs in its own terminal".into()),
        _ => Ok(()),
    }
}

fn parse_args() -> Cli {
    let args: Vec<OsString> = std::env::args_os().collect();
    match Cli::try_parse_from(&args) {
        Ok(cli) => cli,
        Err(err) if prompt_starts_with_subcommand(&args, &err) => Cli {
            command: None,
            run: PromptOnly::parse_from(&args).run,
        },
        Err(err) => err.exit(),
    }
}

/// `malac web scraper for the docs` is a prompt, not a malformed `web` command.
fn prompt_starts_with_subcommand(args: &[OsString], err: &clap::Error) -> bool {
    use clap::error::ErrorKind;
    if matches!(
        err.kind(),
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
    ) {
        return false;
    }
    let first_positional = args
        .iter()
        .skip(1)
        .find(|a| !a.to_string_lossy().starts_with('-'));
    let names = [
        "web",
        "daemon",
        "workspaces",
        "sessions",
        "conversations",
        "provider",
        "config",
        "memory",
        "models",
        "update",
        "mcp",
        "plugin",
        "index",
        "context",
        "control",
        "remote",
        "tunnel",
        "voice",
    ];
    first_positional.is_some_and(|a| names.contains(&a.to_string_lossy().as_ref()))
}

/// Runs the command line and returns the process exit code.
pub async fn main() -> i32 {
    let cli = parse_args();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("MALAC_LOG")
                .unwrap_or_else(|_| "warn".into()),
        )
        .with_writer(tui::log_writer)
        .init();

    let result: Result<i32> = match cli.command {
        None => repl::run(cli.run).await,
        Some(Command::Web(args)) => web::run(args).await.map(|_| 0),
        Some(Command::Daemon { action }) => daemon::command(action).await,
        Some(Command::Sessions { action }) => commands::sessions(action).await.map(|_| 0),
        Some(Command::Conversations { action }) => commands::conversations(action).map(|_| 0),
        Some(Command::Provider { action }) => commands::provider(action).await.map(|_| 0),
        Some(Command::Config { action }) => commands::config(action).map(|_| 0),
        Some(Command::Memory { action }) => commands::memory(action).await.map(|_| 0),
        Some(Command::Models) => commands::models().await.map(|_| 0),
        Some(Command::Update { check }) => commands::update(check).await.map(|_| 0),
        Some(Command::Mcp) => commands::mcp().await.map(|_| 0),
        Some(Command::Plugin { action }) => plugins::run(action).await.map(|_| 0),
        Some(Command::Index(args)) => project::index(args).map(|_| 0),
        Some(Command::Context(args)) => project::context(args).map(|_| 0),
        Some(Command::Remote { action }) => remotes::remote(action).await,
        Some(Command::Tunnel(args)) => remotes::tunnel(args).await,
        Some(Command::Voice(args)) => voice::run(args).await,
        Some(Command::Control { args }) => commands::control(&args),
    };
    match result {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err:#}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Cli {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        match Cli::try_parse_from(&args) {
            Ok(cli) => cli,
            Err(err) if prompt_starts_with_subcommand(&args, &err) => Cli {
                command: None,
                run: PromptOnly::parse_from(&args).run,
            },
            Err(err) => panic!("{err}"),
        }
    }

    fn check(line: &str) -> std::result::Result<(), String> {
        let words: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        check_subcommand(&words)
    }

    #[test]
    fn slash_malac_takes_commands_only() {
        assert_eq!(check("models"), Ok(()));
        assert_eq!(check("provider list"), Ok(()));
        assert_eq!(check("help"), Ok(()));
        assert_eq!(check("provider"), Ok(()), "shows the provider help");
        // What `malac` would take as a prompt is refused here.
        let refused = check("fix the tests").unwrap_err();
        assert!(refused.contains("not a malac command"), "{refused}");
        let refused = check("web scraper for the docs").unwrap_err();
        assert!(refused.contains("unexpected argument"), "{refused}");
        assert!(check("").is_err());
        // Commands that need a terminal or would stop the daemon running them.
        assert!(
            check("daemon restart")
                .unwrap_err()
                .contains("Connection menu")
        );
        assert!(check("voice talk").unwrap_err().contains("/talk"));
        assert_eq!(check("daemon status"), Ok(()));
    }

    #[test]
    fn command_help_lists_subcommands() {
        let help = command_help();
        let find = |path: &str| help.iter().find(|c| c.path == path).cloned();
        let provider = find("provider").expect("provider");
        assert_eq!(provider.args, "<command>");
        assert!(!provider.about.is_empty());
        assert!(find("provider list").is_some());
        assert!(find("models").is_some_and(|m| m.args.is_empty()));
        assert!(find("help").is_none());
    }

    #[test]
    fn bare_words_are_a_prompt() {
        let cli = parse(&["malac", "-y", "fix", "the", "tests"]);
        assert!(cli.command.is_none());
        assert!(cli.run.session.autopilot);
        assert_eq!(cli.run.prompt.join(" "), "fix the tests");
    }

    #[test]
    fn subcommand_names_inside_prompts() {
        assert!(matches!(
            parse(&["malac", "web"]).command,
            Some(Command::Web(_))
        ));
        let cli = parse(&["malac", "web", "scraper", "for", "docs"]);
        assert!(cli.command.is_none());
        assert_eq!(cli.run.prompt.join(" "), "web scraper for docs");
        let cli = parse(&["malac", "memory leak in the parser"]);
        assert_eq!(cli.run.prompt, vec!["memory leak in the parser"]);
        let cli = parse(&["malac", "update", "the", "changelog"]);
        assert!(cli.command.is_none());
        assert_eq!(cli.run.prompt.join(" "), "update the changelog");
        assert!(matches!(
            parse(&["malac", "daemon", "status"]).command,
            Some(Command::Daemon {
                action: Some(daemon::DaemonAction::Status { json: false })
            })
        ));
        let cli = parse(&["malac", "daemon", "the", "build"]);
        assert_eq!(cli.run.prompt.join(" "), "daemon the build");
        assert!(matches!(
            parse(&["malac", "sessions"]).command,
            Some(Command::Sessions { action: None })
        ));
    }

    #[test]
    fn connections_and_remote_commands() {
        let cli = parse(&["malac", "-C", "bstation", "--plain"]);
        assert_eq!(cli.run.connect.as_deref(), Some("bstation"));
        assert!(cli.run.plain);
        let cli = parse(&["malac", "--connect=bstation", "fix", "it"]);
        assert_eq!(cli.run.connect.as_deref(), Some("bstation"));
        assert_eq!(cli.run.prompt.join(" "), "fix it");
        assert!(matches!(
            parse(&["malac", "remote", "pair"]).command,
            Some(Command::Remote {
                action: Some(remotes::RemoteAction::Pair { json: false })
            })
        ));
        assert!(matches!(
            parse(&["malac", "tunnel", "cloudflare"]).command,
            Some(Command::Tunnel(_))
        ));
        let cli = parse(&["malac", "remote", "control", "of", "the", "build"]);
        assert_eq!(cli.run.prompt.join(" "), "remote control of the build");
    }

    #[test]
    fn flags_that_say_where() {
        let cwd = std::path::Path::new("/src/app");
        let cli = parse(&["malac", "-N", "--name", "release", "ship", "it"]);
        let launch = cli.run.launch(cwd, &cli.run.prompt.join(" "));
        assert_eq!(launch.workspace, WorkspaceChoice::New);
        assert_eq!(launch.name.as_deref(), Some("release"));
        assert_eq!(launch.prompt.as_deref(), Some("ship it"));

        let launch = parse(&["malac", "-s", "work", "-w", "api", "-t", "2"])
            .run
            .launch(cwd, "");
        assert_eq!(launch.workspace, WorkspaceChoice::Open("work".into()));
        assert_eq!(launch.folder.as_deref(), Some("api"));
        assert_eq!(launch.tab.as_deref(), Some("2"));
        assert!(!launch.new_tab && launch.prompt.is_none());

        let cli = parse(&["malac", "-n", "-y", "fix", "tests"]);
        let launch = cli.run.launch(cwd, &cli.run.prompt.join(" "));
        assert!(launch.new_tab);
        assert_eq!(launch.workspace, WorkspaceChoice::Last);
        assert_eq!(launch.options.mode, Some(Mode::Autopilot));
        assert_eq!(launch.cwd, cwd);

        let launch = parse(&["malac", "-r", "abc"]).run.launch(cwd, "");
        assert_eq!(launch.session.as_deref(), Some("abc"));

        for clash in [["-N", "-s", "work"], ["-n", "-t", "2"]] {
            let args = std::iter::once("malac").chain(clash);
            assert!(Cli::try_parse_from(args).is_err(), "{clash:?}");
        }
    }
}
