//! Assembles the system prompt from the base text and what is on disk.

use std::path::Path;
use std::process::Command;

use crate::catalog::AgentType;
use crate::config;
use crate::memory::Scope;
use crate::permission::Mode;
use crate::runtime::Runtime;

const BASE: &str = include_str!("../prompts/system.md");
const SUBAGENT: &str = include_str!("../prompts/subagent.md");
pub const COMPACT: &str = include_str!("../prompts/compact.md");

pub struct PromptInputs<'a> {
    pub runtime: &'a Runtime,
    pub depth: u32,
    pub agent_type: Option<&'a AgentType>,
}

/// The system prompt, built once per agent. Providers cache a request's
/// beginning, so it holds nothing that changes as the agent works (see
/// [`environment`] and [`autonomy`]), what changes least comes first, and
/// what sets one agent apart comes last.
pub fn build(inputs: &PromptInputs<'_>) -> String {
    let runtime = inputs.runtime;
    let mut sections = vec![BASE.trim().to_owned()];
    if let Some(credit) = attribution(&runtime.config.attribution) {
        sections.push(credit);
    }

    for file in &runtime.instructions {
        sections.push(format!(
            "# Instructions from {}\n\nThese come from the user and take precedence over the defaults above.\n\n{}",
            file.path.display(),
            file.text
        ));
    }
    let rules = &runtime.context.instructions.rules;
    if !rules.is_empty() {
        let list: Vec<String> = rules
            .iter()
            .map(|r| {
                let applies = if r.globs.is_empty() {
                    String::new()
                } else {
                    format!(" (for {})", r.globs.join(", "))
                };
                format!("- {}{applies}: {}", r.path.display(), r.description)
            })
            .collect();
        sections.push(format!(
            "# Rules for some files\n\nThe project has rules that apply only to some files or tasks. Read a rule \
             before working on what it covers, and follow it like the instructions above.\n\n{}",
            list.join("\n")
        ));
    }

    if runtime.context.index.is_some() {
        sections.push(
            "# Project index\n\n`.malac/index.md` maps this repository: its tree with file counts, languages, \
             manifests and entry points, the top-level symbols of each source file, doc headings, and notes. It is \
             regenerated as files change. Before searching broadly, look there with `project_index` (or `query` it \
             for a name) and go straight to the files it points at. When you learn something that would have saved \
             you a search, add a `note`."
                .to_owned(),
        );
    }

    if !runtime.context.docs.is_empty() {
        sections.push(format!(
            "# Project docs\n\nThe project's documentation, not loaded. Read the ones that bear on the task.\n\n{}",
            crate::context::docs::render(&runtime.context.docs)
        ));
    }

    let skills: Vec<String> = runtime
        .skills
        .iter()
        .filter(|s| s.model_invocable)
        .map(|s| format!("- {}: {}", s.name, s.description))
        .collect();
    if !skills.is_empty() {
        sections.push(format!(
            "# Skills\n\nSkills are instruction packs for specific tasks. When one fits the task, load it with \
             `skill` and follow it; it may come with scripts to run and references to read.\n\n{}",
            skills.join("\n")
        ));
    }

    if inputs.depth < runtime.config.agents.max_depth && !runtime.agent_types.is_empty() {
        let list: Vec<String> = runtime
            .agent_types
            .iter()
            .map(|a| format!("- {}: {}", a.name, a.description))
            .collect();
        sections.push(format!(
            "# Agent types\n\nPass one as `agent` to `agent_spawn` for specialized work:\n\n{}",
            list.join("\n")
        ));
    }

    if inputs.depth < runtime.config.agents.max_depth {
        if let Some(models) = models_section(&runtime.config) {
            sections.push(models);
        }
    }

    for (server, text) in runtime.mcp_instructions() {
        sections.push(format!(
            "# Instructions from the `{server}` tool server\n\n{text}"
        ));
    }

    if let Some(knowledge) = &runtime.context.knowledge {
        sections.push(format!(
            "# Project knowledge\n\nWhat earlier sessions learned about this project, from {} (each entry is a \
             project memory).\n\n{knowledge}",
            crate::context::knowledge::path(&runtime.project_root).display()
        ));
    }

    if runtime.memory.enabled() {
        let project_in_knowledge = runtime.context.knowledge.is_some();
        let scope = project_in_knowledge.then_some(Scope::Global);
        let index = runtime.memory.prompt_index(scope);
        let mut memory = String::from(
            "# Memory\n\nYou have persistent memory across sessions. Save durable facts with `memory_save`: \
             the user's preferences and corrections with scope `global`; what you learn about this project with \
             scope `project` and a `kind` (`command` for how to build, test and run it, `convention`, `gotcha`, \
             `decision` with its reason, or `note`). Project memories are committed in `.malac/` and listed in \
             `.malac/MALAC.md`, so they reach the next session, other machines and teammates. Instructions for \
             agents belong in AGENTS.md, which the user owns: suggest changes to it rather than writing it \
             unasked. Update or forget memories that turn out wrong. Read a memory's file when its description \
             looks relevant.",
        );
        if !index.is_empty() {
            memory.push_str(if project_in_knowledge {
                "\n\nSaved global memories (project ones are under Project knowledge):\n"
            } else {
                "\n\nSaved memories:\n"
            });
            memory.push_str(&index);
        }
        sections.push(memory);
    }

    if inputs.depth > 0 {
        sections.push(SUBAGENT.trim().to_owned());
    }
    if let Some(agent) = inputs.agent_type {
        sections.push(format!("# Role: {}\n\n{}", agent.name, agent.instructions));
    }
    sections.join("\n\n")
}

/// How the commits and pull requests the agent makes credit malac, or
/// `None` when the user turned both off.
fn attribution(config: &config::AttributionConfig) -> Option<String> {
    let commit = config.commit.trim();
    let pr = config.pr.trim();
    let mut parts = Vec::new();
    if !commit.is_empty() {
        parts.push(format!(
            "When you make a commit, end its message with a blank line and:\n\n{commit}"
        ));
    }
    if !pr.is_empty() {
        parts.push(format!(
            "When you open a pull request, end its description with:\n\n{pr}"
        ));
    }
    (!parts.is_empty()).then(|| {
        format!(
            "# Commits and pull requests\n\n{}\n\nKeep any other trailers the user's instructions ask for. If \
             they ask for no attribution, leave these out.",
            parts.join("\n\n")
        )
    })
}

/// Most models listed in the prompt.
const MAX_LISTED_MODELS: usize = 40;

/// The configured models and what they are for, so subagents get a model
/// that fits their task. `None` when there is nothing to choose from.
fn models_section(config: &config::Config) -> Option<String> {
    let mut specs: Vec<String> = config
        .providers
        .iter()
        .flat_map(|(name, p)| p.models.iter().map(move |m| format!("{name}/{m}")))
        .collect();
    for (spec, model) in &config.models {
        if model.description.is_some() && !specs.contains(spec) {
            specs.push(spec.clone());
        }
    }
    if specs.len() < 2 {
        return None;
    }
    let lines: Vec<String> = specs
        .iter()
        .take(MAX_LISTED_MODELS)
        .map(|spec| match &config.model_config(spec).description {
            Some(description) => format!("- {spec}: {description}"),
            None => format!("- {spec}"),
        })
        .collect();
    Some(format!(
        "# Available models\n\n`agent_spawn` takes a `model`; without one a subagent uses yours. \
         Match the model to the task: a fast, cheap one for searches, lookups, summaries and mechanical \
         edits; the strongest one for design, hard debugging and reviews; one with vision for screenshots.\n\n{}",
        lines.join("\n")
    ))
}

/// What the permission mode means for the agent.
pub fn autonomy(mode: Mode, depth: u32) -> String {
    let body = match mode {
        Mode::Autopilot if depth == 0 => {
            "You are on autopilot: the user is away and every tool call is pre-approved. Do not stop to ask \
             questions. Make sensible decisions, note the assumptions you made, and carry the task to completion. \
             Still never do anything destructive or irreversible that the user did not ask for."
        }
        Mode::Autopilot => "Tool calls are pre-approved.",
        Mode::Edits => "File edits are pre-approved; commands may need the user's approval.",
        Mode::Ask => {
            "The user approves edits and commands as you make them. If they deny a call, adjust your approach."
        }
    };
    format!("# Permissions\n\n{body}")
}

/// Most uncommitted changes listed in the environment.
const MAX_LISTED_CHANGES: usize = 20;

/// What can change around an agent between its turns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Surroundings {
    date: String,
    model: String,
    branch: Option<String>,
}

impl Surroundings {
    pub fn now(cwd: &Path, model: &str) -> Self {
        Self {
            date: chrono::Local::now().format("%Y-%m-%d").to_string(),
            model: model.to_owned(),
            branch: git(cwd, &["branch", "--show-current"]).map(|name| match name.as_str() {
                "" => "none, HEAD is detached".to_owned(),
                _ => name,
            }),
        }
    }

    /// What to tell an agent that knows `old`.
    pub fn changes_since(&self, old: &Self) -> Option<String> {
        let mut lines = Vec::new();
        if self.date != old.date {
            lines.push(format!("- Date: {}", self.date));
        }
        if self.model != old.model {
            lines.push(format!("- Model: {}", self.model));
        }
        if self.branch != old.branch {
            let name = |branch: &Option<String>| branch.clone().unwrap_or_else(|| "none".into());
            lines.push(format!(
                "- Git branch: {} (was {})",
                name(&self.branch),
                name(&old.branch)
            ));
        }
        (!lines.is_empty())
            .then(|| format!("# Changed since your last turn\n\n{}", lines.join("\n")))
    }
}

/// Where the agent works, for its first message.
pub fn environment(cwd: &Path, runtime: &Runtime, now: &Surroundings) -> String {
    let project_root = &runtime.project_root;
    let mut lines = vec![
        format!("- Working directory: {}", cwd.display()),
        format!(
            "- Platform: {} ({})",
            std::env::consts::OS,
            std::env::consts::ARCH
        ),
        format!("- Date: {}", now.date),
        format!("- Model: {}", now.model),
        format!("- malac home: {}", config::home_dir().display()),
    ];
    if let Some(branch) = &now.branch {
        lines.push(format!("- Git repository: {}", project_root.display()));
        lines.push(format!("- Git branch: {branch}"));
        if let Some(default) = git(cwd, &["rev-parse", "--abbrev-ref", "origin/HEAD"]) {
            lines.push(format!("- Default branch: {default}"));
        }
        // Its first line has the upstream and how far the branch is from it.
        if let Some(status) = git(cwd, &["status", "--short", "--branch"]) {
            let mut shown: Vec<&str> = status.lines().take(1 + MAX_LISTED_CHANGES).collect();
            if status.lines().count() > shown.len() {
                shown.push("… and more");
            }
            lines.push(format!("- Git status:\n  {}", shown.join("\n  ")));
        }
    }
    lines.extend(runtime.context.layout.prompt_line());
    format!("# Environment\n\n{}", lines.join("\n"))
}

fn git(cwd: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, ModelConfig, ProviderConfig};

    #[test]
    fn lists_models_with_descriptions() {
        let mut config = Config::default();
        config.providers.insert(
            "lora".into(),
            ProviderConfig {
                models: vec!["smart".into(), "fast".into()],
                ..Default::default()
            },
        );
        config.models.insert(
            "lora/fast".into(),
            ModelConfig {
                description: Some("fast and cheap".into()),
                ..Default::default()
            },
        );
        config.models.insert(
            "other/vision".into(),
            ModelConfig {
                description: Some("sees images".into()),
                ..Default::default()
            },
        );
        let section = models_section(&config).unwrap();
        assert!(section.contains("- lora/smart\n"));
        assert!(section.contains("- lora/fast: fast and cheap"));
        assert!(section.contains("- other/vision: sees images"));
    }

    #[test]
    fn names_the_branch_also_without_commits_or_when_detached() {
        let dir = tempfile::tempdir().unwrap();
        let branch = || Surroundings::now(dir.path(), "lora/smart").branch;
        let run = |args: &[&str]| assert!(git(dir.path(), args).is_some(), "git {args:?}");
        assert_eq!(branch(), None);
        run(&["init", "-b", "topic"]);
        assert_eq!(branch().as_deref(), Some("topic"));
        run(&[
            "-c",
            "user.name=a",
            "-c",
            "user.email=a@example.com",
            "commit",
            "--allow-empty",
            "-m",
            "first",
        ]);
        run(&["checkout", "--detach"]);
        assert_eq!(branch().as_deref(), Some("none, HEAD is detached"));
    }

    #[test]
    fn credits_malac_unless_turned_off() {
        let section = attribution(&config::AttributionConfig::default()).unwrap();
        assert!(section.contains("blank line and:\n\nCo-Authored-By: malac <noreply@malac.io>"));
        assert!(section.contains("Generated with [malac](https://malac.io)"));
        let commits_only = config::AttributionConfig {
            pr: String::new(),
            ..Default::default()
        };
        assert!(
            !attribution(&commits_only)
                .unwrap()
                .contains("open a pull request")
        );
        let none = config::AttributionConfig {
            commit: " ".into(),
            pr: String::new(),
        };
        assert!(attribution(&none).is_none());
    }

    #[test]
    fn skips_the_section_without_a_choice() {
        let mut config = Config::default();
        config.providers.insert(
            "lora".into(),
            ProviderConfig {
                models: vec!["smart".into()],
                ..Default::default()
            },
        );
        assert!(models_section(&config).is_none());
    }
}
