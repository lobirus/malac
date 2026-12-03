//! The conversation as a tree: going back to an earlier point, copying it
//! into a new tab, and what stays of responses the user stopped.

use malac_core::tree::{EntryId, Point, PointKind};

use super::*;
use crate::protocol::Command;

/// What picking a point of a conversation does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Branch {
    /// Any point, on every branch: continue from there.
    Tree,
    /// A prompt of this branch: go back to before it.
    Rewind,
    /// A point of this branch: continue from there in a new tab.
    Fork,
}

impl App {
    /// Asks where the shown agent's conversation can go back to.
    pub(super) fn open_branches(&mut self, branch: Branch) {
        match self.tab().root().map(str::to_owned) {
            Some(agent) => self.backend.tree(&agent, branch),
            None => self.flash("this tab has no conversation yet"),
        }
    }

    pub(super) fn show_branches(&mut self, agent: &str, branch: Branch, points: Vec<Point>) {
        if self.tab().root() != Some(agent) {
            return;
        }
        let rows = rows(&points, branch);
        if rows.is_empty() {
            self.flash("there is nothing to go back to yet");
            return;
        }
        let (title, hint) = match branch {
            Branch::Tree => ("Conversation tree", "enter continue from there · esc close"),
            Branch::Rewind => ("Rewind", "enter go back to before it · esc close"),
            Branch::Fork => ("Fork", "enter continue from there in a new tab · esc close"),
        };
        self.points = points;
        let picker = Picker::new(PickKind::Point(branch), title, hint, rows);
        self.overlay = Some(Overlay::Branches(picker));
    }

    /// Continues from a point. A prompt goes back into the editor, to be
    /// changed and sent again.
    pub(super) fn take_branch(&mut self, branch: Branch, value: &str) {
        let Some(agent) = self.tab().root().map(str::to_owned) else {
            return;
        };
        let point = value
            .parse::<EntryId>()
            .ok()
            .and_then(|entry| self.points.iter().find(|p| p.entry == entry));
        let entry = point.and_then(|p| p.after);
        let draft = match point {
            Some(p) if p.kind == PointKind::Prompt => p.text.clone(),
            _ => String::new(),
        };
        match branch {
            Branch::Fork => self
                .backend
                .request(Command::Fork { agent, entry }, Reply::Forked { draft }),
            Branch::Tree | Branch::Rewind => self
                .backend
                .request(Command::Rewind { agent, entry }, Reply::Rewound { draft }),
        }
    }

    /// Puts the prompt that was gone back to into the editor, unless
    /// something is being written there.
    pub(super) fn rewound(&mut self, draft: String) {
        self.flash_ok("continuing from there · /tree has the other branches");
        if !draft.is_empty() && self.editor.is_empty() {
            self.editor.set_text(&draft);
            self.focus = Focus::Input;
        }
    }

    /// Keeps a stopped response in the model's context or leaves it out:
    /// the one at `entry`, else the latest.
    pub(super) fn keep_stopped(&mut self, entry: Option<EntryId>, keep: bool) {
        let Some(agent) = self.tab().shown().map(str::to_owned) else {
            return;
        };
        self.backend
            .command(Command::KeepStopped { agent, entry, keep });
    }
}

/// The points to choose from, each branch's in order. Where a conversation
/// branched, the branches left behind come first and are indented.
fn rows(points: &[Point], branch: Branch) -> Vec<Row> {
    let last = points.iter().rfind(|p| p.current).map(|p| p.entry);
    let row = |point: &Point, depth: usize| {
        let mark = match point.kind {
            PointKind::Prompt => "›",
            PointKind::Answer => "┃",
            PointKind::Stopped => "■",
            PointKind::Compaction => "─",
        };
        let line = text::sanitize(text::first_line(&point.text)).into_owned();
        Row {
            group: String::new(),
            label: format!(
                "{}{mark} {}",
                "  ".repeat(depth),
                text::truncate(&line, 70_usize.saturating_sub(depth * 2))
            ),
            detail: if Some(point.entry) == last {
                "here".into()
            } else {
                String::new()
            },
            value: point.entry.to_string(),
            current: Some(point.entry) == last,
        }
    };
    let here = || points.iter().filter(|p| p.current);
    match branch {
        Branch::Rewind => here()
            .filter(|p| p.kind == PointKind::Prompt)
            .map(|p| row(p, 0))
            .collect(),
        Branch::Fork => here()
            .filter(|p| p.after.is_some())
            .map(|p| row(p, 0))
            .collect(),
        Branch::Tree => {
            let mut out = Vec::new();
            let mut next = vec![(None, 0)];
            // Depth first; a point without siblings stays at its parent's depth.
            while let Some((parent, depth)) = next.pop() {
                if let Some(point) = parent.and_then(|id| points.iter().find(|p| p.entry == id)) {
                    out.push(row(point, depth));
                }
                let mut children: Vec<&Point> =
                    points.iter().filter(|p| p.parent == parent).collect();
                // Popped last to first, so the branch in use comes last.
                children.sort_by_key(|p| !p.current);
                let in_use = children.iter().position(|p| p.current).unwrap_or(0);
                for (i, child) in children.iter().enumerate() {
                    next.push((Some(child.entry), depth + usize::from(i != in_use)));
                }
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(entry: EntryId, parent: Option<EntryId>, kind: PointKind, current: bool) -> Point {
        Point {
            entry,
            kind,
            text: format!("p{entry}"),
            after: match kind {
                PointKind::Prompt => entry.checked_sub(1),
                _ => Some(entry),
            },
            parent,
            current,
        }
    }

    #[test]
    fn the_branch_in_use_reads_straight_down() {
        use PointKind::{Answer, Prompt};
        let points = [
            point(0, None, Prompt, true),
            point(1, Some(0), Answer, true),
            point(2, Some(1), Prompt, false),
            point(3, Some(2), Answer, false),
            point(4, Some(1), Prompt, true),
            point(5, Some(4), Answer, true),
        ];
        let labels = |branch| -> Vec<String> {
            rows(&points, branch).into_iter().map(|r| r.label).collect()
        };
        assert_eq!(
            labels(Branch::Tree),
            ["› p0", "┃ p1", "  › p2", "  ┃ p3", "› p4", "┃ p5"]
        );
        assert_eq!(labels(Branch::Rewind), ["› p0", "› p4"]);
        assert_eq!(labels(Branch::Fork), ["┃ p1", "› p4", "┃ p5"]);
        assert!(rows(&points, Branch::Tree).last().unwrap().current);
    }
}
