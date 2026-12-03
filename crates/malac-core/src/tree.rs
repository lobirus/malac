//! A conversation as a tree. Its transcript only grows: going back to an
//! earlier point and continuing from there starts another branch, and every
//! branch stays reachable.

use serde::{Deserialize, Serialize};

use crate::attach;
use crate::message::{Message, Role};
use crate::tools::truncate_chars;

/// A message or compaction, by its position in the transcript.
pub type EntryId = u32;

/// Answers are shown cut to this; prompts whole, to be edited and sent again.
const ANSWER_CHARS: usize = 300;

#[derive(Debug, Clone)]
pub enum Node {
    Message(Message),
    Compaction(String),
}

#[derive(Debug, Clone)]
struct Entry {
    parent: Option<EntryId>,
    node: Node,
}

#[derive(Debug, Clone, Default)]
pub struct Tree {
    entries: Vec<Entry>,
    /// The entry the conversation continues after; `None` at its start.
    head: Option<EntryId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointKind {
    /// Something the user sent: go back to before it, to send something else.
    Prompt,
    /// The end of a turn: go there, to continue from it.
    Answer,
    /// Where a branch ends without an answer, stopped or failed.
    Stopped,
    Compaction,
}

/// A place in a conversation worth going back to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub entry: EntryId,
    pub kind: PointKind,
    pub text: String,
    /// The entry to continue after when this point is picked: the one
    /// before a prompt, else the point itself. `None` is the start.
    pub after: Option<EntryId>,
    /// The nearest earlier point on its branch.
    pub parent: Option<EntryId>,
    /// On the branch the conversation is on.
    pub current: bool,
}

impl Tree {
    /// Adds an entry after the head and makes it the head.
    pub fn push(&mut self, node: Node) -> EntryId {
        let id = self.entries.len() as EntryId;
        self.entries.push(Entry {
            parent: self.head,
            node,
        });
        self.head = Some(id);
        id
    }

    pub fn len(&self) -> u32 {
        self.entries.len() as u32
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn message_mut(&mut self, id: EntryId) -> Option<&mut Message> {
        match &mut self.entries.get_mut(id as usize)?.node {
            Node::Message(message) => Some(message),
            Node::Compaction(_) => None,
        }
    }

    /// Moves the head. Entries the transcript does not have are ignored.
    pub fn set_head(&mut self, head: Option<EntryId>) {
        if head.is_none_or(|id| id < self.len()) {
            self.head = head;
        }
    }

    /// Whether the conversation can continue after `id`: it exists, and no
    /// tool call is left without its result.
    pub fn can_continue_after(&self, id: Option<EntryId>) -> bool {
        match id.map(|id| self.entries.get(id as usize)) {
            None => true,
            Some(None) => false,
            Some(Some(entry)) => match &entry.node {
                Node::Message(message) => message.tool_uses().next().is_none(),
                Node::Compaction(_) => true,
            },
        }
    }

    /// The entries from the start to `to`, in order.
    pub fn path(&self, to: Option<EntryId>) -> Vec<(EntryId, &Node)> {
        let mut path = Vec::new();
        let mut next = to;
        while let Some(id) = next {
            let Some(entry) = self.entries.get(id as usize) else {
                break;
            };
            path.push((id, &entry.node));
            next = entry.parent;
        }
        path.reverse();
        path
    }

    pub fn head(&self) -> Option<EntryId> {
        self.head
    }

    pub fn current(&self) -> Vec<(EntryId, &Node)> {
        self.path(self.head)
    }

    /// Every place to go back to, oldest first.
    pub fn points(&self) -> Vec<Point> {
        let mut on_branch = vec![false; self.entries.len()];
        for (id, _) in self.current() {
            on_branch[id as usize] = true;
        }
        let mut leaf = vec![true; self.entries.len()];
        for parent in self.entries.iter().filter_map(|e| e.parent) {
            leaf[parent as usize] = false;
        }
        // The nearest point at or before each entry; parents come first.
        let mut nearest: Vec<Option<EntryId>> = Vec::with_capacity(self.entries.len());
        let mut points = Vec::new();
        for (index, entry) in self.entries.iter().enumerate() {
            let id = index as EntryId;
            let parent = entry.parent.and_then(|p| nearest[p as usize]);
            let found = describe(&entry.node).or_else(|| {
                let stopped = leaf[index] && self.can_continue_after(Some(id));
                stopped.then(|| (PointKind::Stopped, String::new()))
            });
            let Some((kind, text)) = found else {
                nearest.push(parent);
                continue;
            };
            nearest.push(Some(id));
            points.push(Point {
                entry: id,
                kind,
                text,
                after: match kind {
                    PointKind::Prompt => entry.parent,
                    _ => Some(id),
                },
                parent,
                current: on_branch[index],
            });
        }
        points
    }
}

fn describe(node: &Node) -> Option<(PointKind, String)> {
    match node {
        Node::Compaction(summary) => {
            Some((PointKind::Compaction, truncate_chars(summary, ANSWER_CHARS)))
        }
        Node::Message(message) if message.role == Role::User => {
            let typed = attach::typed_text(&message.content);
            let attached = message.content.iter().any(|block| match block {
                crate::message::Block::Text { text } => attach::is_attachment(text),
                _ => false,
            });
            (!typed.trim().is_empty() || attached).then_some((PointKind::Prompt, typed))
        }
        Node::Message(message) => {
            let text = message.text();
            (message.tool_uses().next().is_none() && !text.trim().is_empty())
                .then(|| (PointKind::Answer, truncate_chars(&text, ANSWER_CHARS)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::Block;

    fn say(tree: &mut Tree, text: &str) -> EntryId {
        tree.push(Node::Message(Message::user_text(text)))
    }

    fn answer(tree: &mut Tree, text: &str) -> EntryId {
        tree.push(Node::Message(Message::assistant(vec![Block::text(text)])))
    }

    #[test]
    fn going_back_starts_a_branch_and_keeps_the_old_one() {
        let mut tree = Tree::default();
        say(&mut tree, "one");
        let first = answer(&mut tree, "1");
        say(&mut tree, "two");
        let second = answer(&mut tree, "2");
        tree.set_head(Some(first));
        let other = say(&mut tree, "deux");

        let ids = |path: Vec<(EntryId, &Node)>| path.iter().map(|(id, _)| *id).collect::<Vec<_>>();
        assert_eq!(ids(tree.current()), [0, first, other]);
        assert_eq!(ids(tree.path(Some(second))), [0, 1, 2, 3]);

        let points = tree.points();
        assert_eq!(points.len(), 5);
        let prompt = points.iter().find(|p| p.text == "two").unwrap();
        assert_eq!((prompt.after, prompt.parent), (Some(first), Some(first)));
        assert!(!prompt.current);
        let branch = points.iter().find(|p| p.text == "deux").unwrap();
        assert!(branch.current && branch.kind == PointKind::Prompt);
        assert_eq!(
            points[0].after, None,
            "before the first prompt is the start"
        );
    }

    #[test]
    fn tool_calls_are_not_a_place_to_continue_from() {
        let mut tree = Tree::default();
        say(&mut tree, "run it");
        let call = tree.push(Node::Message(Message::assistant(vec![Block::ToolUse {
            id: "c1".into(),
            name: "bash".into(),
            input: serde_json::json!({}),
        }])));
        assert!(!tree.can_continue_after(Some(call)));
        assert!(!tree.can_continue_after(Some(99)));
        let result = tree.push(Node::Message(Message::user(vec![Block::ToolResult {
            tool_use_id: "c1".into(),
            content: vec![Block::text("ok")],
            is_error: false,
        }])));
        let points = tree.points();
        assert_eq!(points.last().unwrap().kind, PointKind::Stopped);
        assert_eq!(points.last().unwrap().entry, result);
    }
}
