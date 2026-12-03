//! Non-interactive subcommands.

use std::io::Read;

use crate::style::Paint;
use anyhow::{Context, Result, bail};
use clap::Subcommand;
use malac_core::config::{self, Config, ProviderKind};
use malac_core::message::Role;
use malac_core::{Block, Runtime, session};

use crate::client;
use crate::daemon::ServeArgs;
use crate::daemon::store::Store;
use crate::protocol::{Command, Request};
use crate::repl::working_dir;

#[derive(Subcommand)]
pub enum ConversationsAction {
    /// List recent conversations (default).
    List {
        /// Include subagents' conversations.
        #[arg(long)]
        all: bool,
        #[arg(short = 'n', long, default_value_t = 20)]
        limit: usize,
    },
    /// Print a conversation and its subagents'.
    Show { id: String },
    /// Delete a conversation's file.
    Delete { id: String },
}

#[derive(Subcommand)]
pub enum SessionsAction {
    /// List sessions, their workspaces and tabs, the ones last used marked
    /// with * (default).
    List,
    /// Rename a session, given by name or id.
    #[command(name = "rename")]
    Rename { workspace: String, name: String },
    /// Delete a session. Its conversations stay on disk.
    Delete {
        workspace: String,
        /// Even while its agents are working.
        #[arg(long)]
        force: bool,
    },
    /// `conversations show`, as it was called before 1.3. Without it the
    /// words would be taken as a prompt.
    #[command(hide = true)]
    Show { id: String },
}

#[derive(Subcommand)]
pub enum ProviderAction {
    /// Add or replace a provider in ~/.malac/config.toml.
    Add {
        name: String,
        #[arg(long)]
        base_url: String,
        /// openai (chat completions) or anthropic (messages API).
        #[arg(long, default_value = "openai")]
        kind: String,
        /// Model to use with --set-default.
        #[arg(long)]
        model: Option<String>,
        /// Read the API key from this environment variable.
        #[arg(long)]
        api_key_env: Option<String>,
        /// Read the API key from stdin and store it in ~/.malac/credentials.toml.
        #[arg(long)]
        api_key_stdin: bool,
        /// Make provider/model the default model.
        #[arg(long)]
        set_default: bool,
    },
    /// List configured providers.
    List,
    /// List the models a provider serves.
    Models { name: String },
    /// Switch to a provider: its model becomes the default, and the small
    /// and vision models move along where it has models of the same name.
    Use {
        name: String,
        /// The model to use (default: the provider's first listed model).
        #[arg(long)]
        model: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum ConfigAction {
    /// Print the configuration file locations.
    Path,
    /// Print the merged configuration for this directory.
    Show {
        #[arg(long)]
        profile: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum MemoryAction {
    /// List saved memories (default).
    List,
    /// Search memories.
    Search { query: Vec<String> },
    /// Re-embed every memory file into the vector store.
    Reindex,
}

/// Changes go through the daemon, started if needed, so its clients see
/// them; listing reads the files when no daemon runs.
pub async fn sessions(action: Option<SessionsAction>) -> Result<()> {
    let command = match action.unwrap_or(SessionsAction::List) {
        SessionsAction::List => return list_sessions().await,
        SessionsAction::Rename { workspace, name } => Command::WorkspaceRename { workspace, name },
        SessionsAction::Delete { workspace, force } => {
            Command::WorkspaceDelete { workspace, force }
        }
        SessionsAction::Show { id } => return show_session(&id, 0),
    };
    let file = client::ensure_daemon(&ServeArgs::default()).await?;
    let request = Request {
        command,
        client_ref: None,
    };
    let _: serde_json::Value = client::post(&file, "/api/command", &request).await?;
    list_sessions().await
}

pub async fn list_sessions() -> Result<()> {
    let store = Store::new(config::home_dir());
    let sessions = store.load_all();
    if sessions.is_empty() {
        println!("no sessions yet; `malac` creates one");
    }
    let last = store.last();
    let mark = |yes: bool| if yes { "*" } else { " " };
    for session in &sessions {
        println!(
            "{} {}  {}  {}",
            mark(last.as_ref() == Some(&session.id)),
            session.name.as_str().bold(),
            session.id[..8.min(session.id.len())].to_owned().dark_grey(),
            session
                .updated
                .with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
                .dark_grey()
        );
        for folder in session.folder_views() {
            let in_use = session
                .tabs_in(&folder.path)
                .any(|t| Some(&t.id) == session.active_tab.as_ref());
            println!(
                "  {} {}  {}",
                mark(in_use),
                folder.name,
                folder.path.display().to_string().dark_grey()
            );
            for (index, tab) in session.tabs_in(&folder.path).enumerate() {
                println!(
                    "    {} {} {}",
                    mark(folder.active_tab.as_ref() == Some(&tab.id)),
                    (index + 1).to_string().dark_grey(),
                    tab.name
                );
            }
        }
    }
    Ok(())
}

pub fn conversations(action: Option<ConversationsAction>) -> Result<()> {
    match action.unwrap_or(ConversationsAction::List {
        all: false,
        limit: 20,
    }) {
        ConversationsAction::List { all, limit } => {
            for s in session::list(all, limit)? {
                let parent = if s.meta.parent.is_some() {
                    format!(" [{}]", s.meta.label)
                } else {
                    String::new()
                };
                println!(
                    "{}  {}  {}{}  {}",
                    s.meta.id.as_str().dark_grey(),
                    s.updated
                        .with_timezone(&chrono::Local)
                        .format("%Y-%m-%d %H:%M"),
                    s.meta.cwd.display().to_string().dark_grey(),
                    parent,
                    s.title
                );
            }
        }
        ConversationsAction::Show { id } => show_session(&id, 0)?,
        ConversationsAction::Delete { id } => {
            let path = session::sessions_dir().join(format!("{id}.jsonl"));
            std::fs::remove_file(&path).with_context(|| format!("no session {id}"))?;
            println!("deleted {id}");
        }
    }
    Ok(())
}

fn show_session(id: &str, depth: usize) -> Result<()> {
    let transcript = session::load(id)?;
    let indent = "  ".repeat(depth);
    let meta = &transcript.meta;
    println!(
        "{indent}{} {} · {} · {}",
        meta.label.as_str().bold(),
        meta.id.as_str().dark_grey(),
        meta.model,
        meta.created
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M")
    );
    for (_, message) in &transcript.history {
        let message = malac_core::attach::displayed(message);
        for block in &message.content {
            match (message.role, block) {
                (Role::User, Block::Text { text }) => {
                    println!("{indent}{} {}", "›".cyan(), text.trim())
                }
                (Role::Assistant, Block::Text { text }) => println!("{indent}{}", text.trim()),
                (_, Block::ToolUse { name, input, .. }) => println!(
                    "{indent}{} {} {}",
                    "●".cyan(),
                    name.as_str().bold(),
                    malac_core::tools::truncate_chars(&input.to_string(), 140).dark_grey()
                ),
                (
                    _,
                    Block::ToolResult {
                        content, is_error, ..
                    },
                ) => {
                    let first = content
                        .iter()
                        .find_map(|c| match c {
                            Block::Text { text } => text.lines().next(),
                            _ => Some("[image]"),
                        })
                        .unwrap_or_default();
                    let first = malac_core::tools::truncate_chars(first, 140);
                    if *is_error {
                        println!("{indent}  ⎿ {}", first.red());
                    } else {
                        println!("{indent}  ⎿ {}", first.dark_grey());
                    }
                }
                _ => {}
            }
        }
    }
    println!(
        "{indent}{}",
        format!(
            "─ {} in · {} out · ${:.4}",
            transcript.usage.input_tokens + transcript.usage.cache_read_tokens,
            transcript.usage.output_tokens,
            transcript.usage.cost
        )
        .dark_grey()
    );
    for child in session::list(true, usize::MAX)?
        .into_iter()
        .filter(|s| s.meta.parent.as_deref() == Some(id))
    {
        println!();
        show_session(&child.meta.id, depth + 1)?;
    }
    Ok(())
}

pub async fn provider(action: ProviderAction) -> Result<()> {
    match action {
        ProviderAction::Add {
            name,
            base_url,
            kind,
            model,
            api_key_env,
            api_key_stdin,
            set_default,
        } => {
            let kind = match kind.as_str() {
                "openai" => "openai",
                "anthropic" => "anthropic",
                other => bail!("unknown provider kind `{other}` (expected openai or anthropic)"),
            };
            if api_key_stdin {
                let mut key = String::new();
                std::io::stdin().read_to_string(&mut key)?;
                let key = key.trim();
                if key.is_empty() {
                    bail!("no API key on stdin");
                }
                config::save_api_key(&name, key)?;
            }
            if set_default && model.is_none() {
                bail!("--set-default needs --model");
            }
            config::edit_user_config(|table| {
                let providers = table
                    .entry("providers")
                    .or_insert_with(|| toml::Value::Table(Default::default()));
                let mut entry = toml::Table::new();
                entry.insert("kind".into(), kind.into());
                entry.insert("base_url".into(), base_url.clone().into());
                if let Some(var) = &api_key_env {
                    entry.insert("api_key_env".into(), var.clone().into());
                }
                if let Some(model) = &model {
                    entry.insert(
                        "models".into(),
                        toml::Value::Array(vec![model.clone().into()]),
                    );
                }
                if let Some(providers) = providers.as_table_mut() {
                    providers.insert(name.clone(), entry.into());
                }
                if let (true, Some(model)) = (set_default, &model) {
                    table.insert("model".into(), format!("{name}/{model}").into());
                }
            })?;
            println!(
                "saved provider `{name}` to {}",
                config::user_config_path().display()
            );
            if api_key_stdin {
                println!(
                    "stored its API key in {}",
                    config::credentials_path().display()
                );
            }
        }
        ProviderAction::List => {
            let config = Config::load(&working_dir(None)?, None)?.config;
            for (name, provider) in &config.providers {
                let key = if config::api_key(name, provider).is_some() {
                    "key set".green()
                } else {
                    "no key".dark_grey()
                };
                println!(
                    "{} ({}) {} · {}",
                    name.as_str().bold(),
                    provider.kind.as_str(),
                    provider.base_url,
                    key
                );
            }
            if let Some(model) = &config.model {
                println!("default model: {model}");
            }
        }
        ProviderAction::Use { name, model } => {
            let config = Config::load_user()?;
            let provider = config.providers.get(&name).with_context(|| {
                format!("unknown provider `{name}`; `malac provider list` shows them")
            })?;
            let model = model.or_else(|| provider.models.first().cloned()).with_context(|| {
                format!("`{name}` lists no models; pass --model (`malac provider models {name}` shows what it serves)")
            })?;
            let model = model
                .strip_prefix(&format!("{name}/"))
                .unwrap_or(&model)
                .to_owned();
            // The same model on the new provider, for the other roles.
            let moved = |spec: &Option<String>| {
                let id = spec.as_deref()?.split_once('/')?.1;
                provider
                    .models
                    .iter()
                    .any(|m| m == id)
                    .then(|| format!("{name}/{id}"))
            };
            let mut changes = vec![("model", format!("{name}/{model}"))];
            for (key, spec) in [
                ("small_model", &config.small_model),
                ("vision_model", &config.vision_model),
            ] {
                if let Some(next) = moved(spec).filter(|next| spec.as_ref() != Some(next)) {
                    changes.push((key, next));
                }
            }
            let path = config::user_config_path();
            let mut text = std::fs::read_to_string(&path).unwrap_or_default();
            for (key, value) in &changes {
                text = malac_core::tools::edit_config_text(
                    &text,
                    &[(*key).to_owned()],
                    Some(serde_json::json!(value)),
                )?;
            }
            config::validate_user_table(&text.parse()?)?;
            std::fs::write(&path, text)
                .with_context(|| format!("cannot write {}", path.display()))?;
            for (key, value) in &changes {
                println!("{} {value}", format!("{key:<12}").bold());
            }
            println!(
                "{}",
                "a running daemon takes it at once; new agents start on it".dark_grey()
            );
        }
        ProviderAction::Models { name } => {
            let config = Config::load(&working_dir(None)?, None)?.config;
            let provider = config
                .providers
                .get(&name)
                .with_context(|| format!("unknown provider `{name}`"))?;
            let key = config::api_key(&name, provider);
            let models = malac_core::provider::list_models(provider, key.as_deref()).await?;
            for model in models {
                println!("{name}/{model}");
            }
            if provider.kind == ProviderKind::Anthropic {
                println!(
                    "{}",
                    "(listed through the Anthropic models endpoint)".dark_grey()
                );
            }
        }
    }
    Ok(())
}

pub fn config(action: Option<ConfigAction>) -> Result<()> {
    match action.unwrap_or(ConfigAction::Path) {
        ConfigAction::Path => {
            let cwd = working_dir(None)?;
            println!("home:        {}", config::home_dir().display());
            println!("user:        {}", config::user_config_path().display());
            println!(
                "project:     {}",
                config::project_root(&cwd)
                    .join(".malac/config.toml")
                    .display()
            );
            println!("credentials: {}", config::credentials_path().display());
            println!("sessions:    {}", session::sessions_dir().display());
        }
        ConfigAction::Show { profile } => {
            let loaded = Config::load(&working_dir(None)?, profile.as_deref())?;
            for warning in loaded.warnings {
                eprintln!("! {warning}");
            }
            print!("{}", toml::to_string_pretty(&loaded.config)?);
        }
    }
    Ok(())
}

pub async fn memory(action: Option<MemoryAction>) -> Result<()> {
    let cwd = working_dir(None)?;
    let config = Config::load(&cwd, None)?.config;
    let runtime = Runtime::new(config, cwd)?;
    match action.unwrap_or(MemoryAction::List) {
        MemoryAction::List => {
            for entry in runtime.memory.list() {
                println!(
                    "[{:?}] {}: {}  {}",
                    entry.scope,
                    entry.name.as_str().bold(),
                    entry.description,
                    entry.path.display().to_string().dark_grey()
                );
            }
        }
        MemoryAction::Search { query } => {
            for hit in runtime.memory.search(&query.join(" "), 10).await? {
                println!(
                    "{:.2}  {}: {}",
                    hit.score,
                    hit.entry.name.as_str().bold(),
                    hit.entry.description
                );
            }
        }
        MemoryAction::Reindex => {
            let count = runtime.memory.reindex().await?;
            println!("indexed {count} memories");
        }
    }
    Ok(())
}

pub async fn update(check_only: bool) -> Result<()> {
    use malac_core::update::{self, Method};
    let status = update::check(true).await?;
    let Some(latest) = status.latest.clone() else {
        println!(
            "malac {} · no release has been published yet",
            status.current
        );
        return Ok(());
    };
    if let Some(installed) = &status.installed {
        if !status.available {
            println!(
                "malac {installed} is installed; restart malac to use it (running: {})",
                status.current
            );
            return Ok(());
        }
    }
    if !status.available {
        println!("malac {} is up to date", status.current);
        return Ok(());
    }
    println!("malac {latest} is available (running {})", status.current);
    if check_only {
        return Ok(());
    }
    if status.method != Method::SelfUpdate {
        bail!(
            status
                .hint
                .unwrap_or_else(|| "this installation cannot update itself".into())
        );
    }
    println!("{}", "downloading and verifying...".dark_grey());
    let version = update::install().await?;
    println!(
        "updated to malac {version}. Running sessions keep their version until you restart them."
    );
    Ok(())
}

pub async fn models() -> Result<()> {
    let config = Config::load(&working_dir(None)?, None)?.config;
    let default = config.model.clone().unwrap_or_default();
    for provider in malac_core::provider::discover_models(&config).await {
        let status = match &provider.error {
            Some(err) => format!(" ({})", err.lines().next().unwrap_or_default()).dark_grey(),
            None => String::new().reset(),
        };
        println!(
            "{} {}{status}",
            provider.provider.as_str().bold(),
            provider.kind.dark_grey()
        );
        for model in provider.all() {
            let spec = format!("{}/{model}", provider.provider);
            let marker = if spec == default { "*" } else { " " };
            println!("  {marker} {spec}");
        }
    }
    println!(
        "{}",
        "* default · use with -m provider/model or /model in a session".dark_grey()
    );
    Ok(())
}

pub async fn mcp() -> Result<()> {
    let cwd = working_dir(None)?;
    let config = Config::load(&cwd, None)?.config;
    let runtime = Runtime::new(config, cwd)?;
    let statuses = runtime.connect_mcp().await;
    if statuses.is_empty() {
        println!("no MCP servers configured");
    }
    let tools = runtime.tools();
    for status in statuses {
        match status.error {
            Some(err) => println!("{} {}\n  {}", "✗".red(), status.name.as_str().bold(), err),
            None => println!(
                "{} {} ({} tools)",
                "●".green(),
                status.name.as_str().bold(),
                status.tools
            ),
        }
    }
    let builtin = malac_core::tools::builtin().len();
    let names: Vec<&str> = tools.iter().skip(builtin).map(|t| t.name()).collect();
    if !names.is_empty() {
        println!("\n{}", names.join(", ").dark_grey());
    }
    runtime.shutdown().await;
    Ok(())
}

pub fn control(args: &[String]) -> Result<i32> {
    let binary = malac_core::mcp::find_control_binary()
        .context("malac-control not found next to malac or on PATH")?;
    let status = std::process::Command::new(binary).args(args).status()?;
    Ok(status.code().unwrap_or(1))
}
