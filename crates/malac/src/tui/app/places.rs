//! Where the user is and can go: sessions hold workspaces (folders), and
//! workspaces hold tabs. A session is a `Workspace` in the protocol, and a
//! workspace one of its folders.

use super::*;
use crate::connections;
use crate::daemon::store::folder_name;
use crate::protocol::{Command, FolderView};
use crate::repl::Scope;

/// A tab to show once the daemon announces it, and the text its prompt
/// starts with.
pub(super) struct Arrival {
    tab: TabId,
    draft: String,
}

impl App {
    /// The tabs of the workspace in use: those on the active tab's folder.
    pub fn folder_tabs(&self) -> Vec<usize> {
        let folder = &self.tab().cwd;
        (0..self.tabs.len())
            .filter(|&i| self.tabs[i].cwd == *folder)
            .collect()
    }

    /// The tab `step` places from the active one in its workspace.
    pub(super) fn neighbour(&self, step: isize) -> Option<usize> {
        let tabs = self.folder_tabs();
        let at = tabs.iter().position(|&i| i == self.active)? as isize + step;
        usize::try_from(at)
            .ok()
            .and_then(|at| tabs.get(at).copied())
    }

    /// The next or previous tab of the workspace, around its ends.
    pub(super) fn step_tab(&mut self, step: isize) {
        let tabs = self.folder_tabs();
        if let Some(at) = tabs.iter().position(|&i| i == self.active) {
            let next = (at as isize + step).rem_euclid(tabs.len() as isize);
            self.switch_tab(tabs[next as usize]);
        }
    }

    pub fn folder_label(&self) -> String {
        folder_name(&self.tab().cwd)
    }

    /// Where the active tab is: `session › workspace`.
    pub fn place(&self) -> String {
        format!("{} › {}", self.workspace_name, self.folder_label())
    }

    /// Shows a tab now, or once the daemon announces it. `draft` goes into
    /// its prompt.
    pub(super) fn arrive(&mut self, tab: TabId, draft: String) {
        let Some(index) = self.tab_index(&tab) else {
            self.arrival = Some(Arrival { tab, draft });
            return;
        };
        self.switch_tab(index);
        if !draft.is_empty() {
            self.editor.set_text(&draft);
        }
    }

    /// Shows the awaited tab if it is here by now.
    pub(super) fn arrived(&mut self) {
        let here = |a: &mut Arrival| self.tabs.iter().any(|t| t.id.as_ref() == Some(&a.tab));
        if let Some(arrival) = self.arrival.take_if(here) {
            self.arrive(arrival.tab, arrival.draft);
        }
    }

    /// The model new agents of this tab get when the tab itself names none.
    pub(super) fn inherited_model(&self) -> Option<String> {
        self.scope_model(Scope::Workspace)
            .or_else(|| self.scope_model(Scope::Session))
            .or_else(|| self.default_model.clone())
    }

    /// The default model the user set for the workspace or session in use.
    pub fn scope_model(&self, scope: Scope) -> Option<String> {
        let session = self.workspaces.iter().find(|w| self.is_ours(&w.id))?;
        match scope {
            Scope::Session => session.model.clone(),
            Scope::Workspace => session
                .folders
                .iter()
                .find(|f| f.path == self.tab().cwd)?
                .model
                .clone(),
        }
    }

    /// Sets or clears the default model of the workspace or session in use.
    pub(super) fn set_scope_model(&mut self, scope: Scope, model: Option<String>) {
        let Some(workspace) = self.workspace_id.clone() else {
            return;
        };
        self.flash_ok(match &model {
            Some(model) => format!("new agents in this {} use {model}", scope.name()),
            None => format!("this {} uses the model you picked last", scope.name()),
        });
        self.backend.command(Command::DefaultModel {
            workspace: Some(workspace),
            folder: (scope == Scope::Workspace).then(|| self.tab_cwd()),
            model,
        });
    }

    /// This daemon's sessions with their workspaces, then those of the other
    /// daemons this terminal knows. A row's value is `<session>#<tab>`, with
    /// `<connection>:` before it on another daemon (`local` for this machine's).
    pub fn place_rows(&self) -> Vec<Row> {
        let here = self.backend.endpoint().label();
        let prefix = match self.other_workspaces.is_empty() {
            true => String::new(),
            false => format!("{here} (here) › "),
        };
        let mut rows = Vec::new();
        for session in by_use(&self.workspaces) {
            let ours = self.is_ours(&session.id);
            let current = |f: &FolderView| ours && f.path == self.tab().cwd;
            rows.extend(session_places(session, &prefix, "", current));
        }
        for (endpoint, result) in &self.other_workspaces {
            let name = endpoint.name().unwrap_or(connections::LOCAL);
            match result {
                Ok(list) => {
                    let prefix = format!("{} › ", endpoint.label());
                    let from = format!("{name}:");
                    for session in by_use(list) {
                        rows.extend(session_places(session, &prefix, &from, |_| false));
                    }
                }
                Err(err) => rows.push(Row {
                    group: format!("{} · {}", endpoint.label(), text::truncate(err, 40)),
                    label: "connect anyway".into(),
                    detail: String::new(),
                    value: format!("{name}:"),
                    current: false,
                }),
            }
        }
        rows
    }

    /// Goes to a place from [`Self::place_rows`].
    pub(super) fn open_place(&mut self, value: &str) {
        let (connection, place) = match value.split_once(':') {
            Some((name, place)) => (Some(name), place),
            None => (None, value),
        };
        let (session, tab) = place.split_once('#').unwrap_or((place, ""));
        let some = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        match connection {
            Some(name) => {
                let name = (name != connections::LOCAL).then(|| name.to_owned());
                self.connect(name, some(session), some(tab));
            }
            None if self.is_ours(session) => {
                if let Some(index) = self.tab_index(tab) {
                    self.switch_tab(index);
                }
            }
            None => self.backend.request(
                Command::WorkspaceOpen {
                    workspace: session.to_owned(),
                },
                Reply::WorkspaceOpened {
                    fresh: false,
                    tab: some(tab),
                },
            ),
        }
    }
}

/// The last used first.
fn by_use(sessions: &[WorkspaceSummary]) -> Vec<&WorkspaceSummary> {
    let mut sorted: Vec<&WorkspaceSummary> = sessions.iter().collect();
    sorted.sort_by(|a, b| b.updated.cmp(&a.updated));
    sorted
}

/// A session's rows in the switcher: one for each of its workspaces.
fn session_places(
    session: &WorkspaceSummary,
    group_prefix: &str,
    value_prefix: &str,
    current: impl Fn(&FolderView) -> bool,
) -> Vec<Row> {
    let running = match session.running {
        0 => String::new(),
        n => format!(" · {n} running"),
    };
    let when = session
        .updated
        .with_timezone(&chrono::Local)
        .format("%m-%d %H:%M");
    let group = format!("{group_prefix}{}{running} · {when}", session.name);
    let id = &session.id;
    if session.folders.is_empty() {
        return vec![Row {
            group,
            label: "open".into(),
            detail: String::new(),
            value: format!("{value_prefix}{id}"),
            current: false,
        }];
    }
    session
        .folders
        .iter()
        .map(|folder| {
            let tabs = if folder.tabs == 1 { "tab" } else { "tabs" };
            let tab = folder.active_tab.as_deref().unwrap_or_default();
            Row {
                group: group.clone(),
                label: folder.name.clone(),
                detail: format!("{} {tabs} · {}", folder.tabs, short_path(&folder.path)),
                value: format!("{value_prefix}{id}#{tab}"),
                current: current(folder),
            }
        })
        .collect()
}
