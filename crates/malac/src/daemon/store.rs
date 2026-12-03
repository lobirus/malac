//! Workspaces on disk: `~/.malac/workspaces/<id>.json`, plus
//! `~/.malac/state.json`, which remembers what was last used.
//!
//! What front ends call a session is a [`Workspace`] here and on the wire,
//! and what they call a workspace is one of its folders with the tabs open
//! on it. The names stay for the apps already installed.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use malac_core::event::AgentId;
use serde::{Deserialize, Serialize};

use crate::protocol::{FolderView, TabId, TabOptions, WorkspaceId};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    pub id: WorkspaceId,
    pub name: String,
    pub tabs: Vec<Tab>,
    pub active_tab: Option<TabId>,
    /// The model for new agents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// What is remembered about the folders its tabs are, or were, open on.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub folders: BTreeMap<PathBuf, Folder>,
    pub created: DateTime<Utc>,
    pub updated: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Folder {
    /// The tab last used there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_tab: Option<TabId>,
    /// The model for new agents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// A project: a directory with its own runtime, and the top-level agents
/// working in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tab {
    pub id: TabId,
    pub name: String,
    pub cwd: PathBuf,
    #[serde(default)]
    pub agents: Vec<AgentId>,
    #[serde(default)]
    pub active_agent: Option<AgentId>,
    #[serde(default, flatten)]
    pub options: TabOptions,
}

impl Workspace {
    pub fn new(name: &str) -> Self {
        let now = Utc::now();
        Self {
            id: uuid::Uuid::now_v7().to_string(),
            name: name.to_owned(),
            tabs: Vec::new(),
            active_tab: None,
            model: None,
            folders: BTreeMap::new(),
            created: now,
            updated: now,
        }
    }

    pub fn tab(&self, id: &str) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn tab_mut(&mut self, id: &str) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    /// Makes a tab the one in use, in the workspace and in its folder.
    pub fn activate(&mut self, id: &str) {
        self.active_tab = Some(id.to_owned());
        if let Some(cwd) = self.tab(id).map(|t| t.cwd.clone()) {
            self.folders.entry(cwd).or_default().active_tab = Some(id.to_owned());
        }
    }

    pub fn tabs_in(&self, folder: &Path) -> impl Iterator<Item = &Tab> {
        self.tabs.iter().filter(move |t| t.cwd == folder)
    }

    /// The tab last used in a folder, else its first.
    pub fn tab_in(&self, folder: &Path) -> Option<&Tab> {
        self.folders
            .get(folder)
            .and_then(|f| self.tab(f.active_tab.as_deref()?))
            .or_else(|| self.tabs_in(folder).next())
    }

    /// The folders with tabs, in the order they were opened.
    pub fn folder_views(&self) -> Vec<FolderView> {
        let mut views: Vec<FolderView> = Vec::new();
        for tab in &self.tabs {
            if views.iter().any(|v| v.path == tab.cwd) {
                continue;
            }
            views.push(FolderView {
                name: folder_name(&tab.cwd),
                tabs: self.tabs_in(&tab.cwd).count(),
                active_tab: self.tab_in(&tab.cwd).map(|t| t.id.clone()),
                model: self.folders.get(&tab.cwd).and_then(|f| f.model.clone()),
                path: tab.cwd.clone(),
            });
        }
        views
    }

    pub fn touch(&mut self) {
        self.updated = Utc::now();
    }
}

impl Tab {
    pub fn new(name: &str, cwd: &Path, options: TabOptions) -> Self {
        Self {
            id: uuid::Uuid::now_v7().to_string(),
            name: name.to_owned(),
            cwd: cwd.to_path_buf(),
            agents: Vec::new(),
            active_agent: None,
            options,
        }
    }

    /// Adds a top-level agent and makes it the active one.
    pub fn add_agent(&mut self, id: &str) {
        if !self.agents.iter().any(|a| a == id) {
            self.agents.push(id.to_owned());
        }
        self.active_agent = Some(id.to_owned());
    }
}

pub fn folder_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct State {
    last_workspace: Option<WorkspaceId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    picked: Option<PickedModel>,
}

/// The model the user last picked, and the configuration's at the time:
/// changing that one later is the more recent choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickedModel {
    pub model: String,
    pub configured: Option<String>,
}

/// Reads and writes workspace files under a malac home directory.
#[derive(Debug, Clone)]
pub struct Store {
    home: PathBuf,
}

impl Store {
    pub fn new(home: PathBuf) -> Self {
        Self { home }
    }

    fn dir(&self) -> PathBuf {
        self.home.join("workspaces")
    }

    fn path(&self, id: &str) -> Result<PathBuf> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            bail!("invalid workspace id `{id}`");
        }
        Ok(self.dir().join(format!("{id}.json")))
    }

    /// Every readable workspace, oldest first. Unreadable files are skipped
    /// with a warning rather than failing the daemon.
    pub fn load_all(&self) -> Vec<Workspace> {
        let Ok(entries) = fs::read_dir(self.dir()) else {
            return Vec::new();
        };
        let mut workspaces: Vec<Workspace> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .filter_map(|path| {
                let parsed = fs::read_to_string(&path)
                    .map_err(anyhow::Error::from)
                    .and_then(|text| Ok(serde_json::from_str::<Workspace>(&text)?));
                match parsed {
                    Ok(workspace) => Some(workspace),
                    Err(err) => {
                        tracing::warn!("skipping {}: {err:#}", path.display());
                        None
                    }
                }
            })
            .collect();
        workspaces.sort_by(|a, b| a.created.cmp(&b.created));
        workspaces
    }

    pub fn save(&self, workspace: &Workspace) -> Result<()> {
        let path = self.path(&workspace.id)?;
        write_atomic(&path, &serde_json::to_vec_pretty(workspace)?)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let path = self.path(id)?;
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err).with_context(|| format!("cannot delete {}", path.display())),
        }
    }

    fn state(&self) -> State {
        fs::read_to_string(self.home.join("state.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn last(&self) -> Option<WorkspaceId> {
        self.state().last_workspace
    }

    pub fn set_last(&self, id: Option<&str>) -> Result<()> {
        self.save_state(&State {
            last_workspace: id.map(str::to_owned),
            ..self.state()
        })
    }

    pub fn picked_model(&self) -> Option<PickedModel> {
        self.state().picked
    }

    pub fn set_picked_model(&self, picked: Option<PickedModel>) -> Result<()> {
        self.save_state(&State {
            picked,
            ..self.state()
        })
    }

    fn save_state(&self, state: &State) -> Result<()> {
        write_atomic(
            &self.home.join("state.json"),
            &serde_json::to_vec_pretty(state)?,
        )
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().context("path has no parent")?;
    fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes).with_context(|| format!("cannot write {}", tmp.display()))?;
    fs::rename(&tmp, path).with_context(|| format!("cannot write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_workspaces_and_the_last_one() {
        let home = tempfile::tempdir().unwrap();
        let store = Store::new(home.path().to_path_buf());
        assert!(store.load_all().is_empty());
        assert_eq!(store.last(), None);

        let mut workspace = Workspace::new("default");
        let mut tab = Tab::new(
            "app",
            Path::new("/src/app"),
            TabOptions {
                model: Some("lora/fast".into()),
                ..Default::default()
            },
        );
        tab.add_agent("a1");
        tab.add_agent("a2");
        tab.add_agent("a1");
        workspace.active_tab = Some(tab.id.clone());
        workspace.tabs.push(tab);
        store.save(&workspace).unwrap();
        store.set_last(Some(&workspace.id)).unwrap();

        let loaded = store.load_all();
        assert_eq!(loaded, vec![workspace.clone()]);
        let tab = &loaded[0].tabs[0];
        assert_eq!(tab.agents, ["a1", "a2"]);
        assert_eq!(tab.active_agent.as_deref(), Some("a1"));
        assert_eq!(tab.options.model.as_deref(), Some("lora/fast"));
        assert_eq!(store.last().as_deref(), Some(workspace.id.as_str()));

        std::fs::write(home.path().join("workspaces/broken.json"), "{").unwrap();
        assert_eq!(store.load_all().len(), 1);
        store.delete(&workspace.id).unwrap();
        assert!(store.load_all().is_empty());
        assert!(store.delete("../evil").is_err());
    }
}
