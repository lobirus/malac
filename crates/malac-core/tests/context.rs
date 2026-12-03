//! What the model is sent as a conversation goes on: requests only ever grow
//! at the end, stopped responses stay, and going back starts a branch.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, Once};

use anyhow::Result;
use async_trait::async_trait;
use malac_core::agent::{AgentHandle, HistoryEdit};
use malac_core::config::{Config, ProviderConfig};
use malac_core::message::{Block, Message, StopReason, Usage};
use malac_core::permission::Mode;
use malac_core::provider::{Completion, Delta, DeltaSink, Provider, Request};
use malac_core::tree::PointKind;
use malac_core::{AgentSpec, Runtime, session};
use serde_json::json;

enum Reply {
    Message(Message),
    /// Thinks and writes this much, then never finishes.
    Stuck(&'static str, &'static str),
}

/// A request as the provider would cache it, in order.
#[derive(Clone, Debug, PartialEq)]
struct Sent {
    fixed: String,
    blocks: Vec<String>,
}

#[derive(Default)]
struct Scripted {
    replies: Mutex<VecDeque<Reply>>,
    sent: Mutex<Vec<Sent>>,
    stuck: tokio::sync::Notify,
}

impl Scripted {
    fn new(replies: Vec<Reply>) -> Arc<Self> {
        Arc::new(Self {
            replies: Mutex::new(replies.into()),
            ..Default::default()
        })
    }

    fn sent(&self) -> Vec<Sent> {
        self.sent.lock().unwrap().clone()
    }

    fn last(&self) -> String {
        self.sent().last().unwrap().blocks.join("\n")
    }

    /// Every request starts with all of the one before it.
    fn assert_only_grows(&self) {
        for pair in self.sent().windows(2) {
            assert_eq!(pair[0].fixed, pair[1].fixed, "the system prompt and tools");
            assert!(
                pair[1].blocks.starts_with(&pair[0].blocks),
                "{:#?}\nis not how this starts:\n{:#?}",
                pair[0].blocks,
                pair[1].blocks
            );
        }
    }
}

#[async_trait]
impl Provider for Scripted {
    async fn complete(&self, req: &Request<'_>, on_delta: DeltaSink<'_>) -> Result<Completion> {
        self.sent.lock().unwrap().push(Sent {
            fixed: format!("{}{}", req.system, serde_json::to_string(req.tools)?),
            blocks: req
                .messages
                .iter()
                .flat_map(|m| m.content.iter().map(|b| format!("{:?} {b:?}", m.role)))
                .collect(),
        });
        let reply = self.replies.lock().unwrap().pop_front();
        let message = match reply {
            Some(Reply::Message(message)) => message,
            Some(Reply::Stuck(thinking, text)) => {
                on_delta(Delta::Thinking(thinking));
                on_delta(Delta::Text(text));
                self.stuck.notify_one();
                std::future::pending().await
            }
            None => answer("(script exhausted)"),
        };
        let stop = match message.tool_uses().next() {
            Some(_) => StopReason::ToolUse,
            None => StopReason::EndTurn,
        };
        Ok(Completion {
            message,
            usage: Usage::default(),
            stop,
        })
    }
}

fn answer(text: &str) -> Message {
    Message::assistant(vec![Block::text(text)])
}

fn says(text: &str) -> Reply {
    Reply::Message(answer(text))
}

fn runtime(script: Arc<Scripted>, cwd: &std::path::Path, keep_stopped: bool) -> Arc<Runtime> {
    static HOME: Once = Once::new();
    HOME.call_once(|| {
        let dir = tempfile::tempdir().unwrap().keep();
        unsafe { std::env::set_var("MALAC_HOME", dir) };
    });
    let mut config = Config {
        model: Some("mock/test".into()),
        mode: Mode::Ask,
        ..Default::default()
    };
    config
        .providers
        .insert("mock".into(), ProviderConfig::default());
    config.control.enabled = false;
    config.context.keep_stopped = keep_stopped;
    let runtime = Runtime::new(config, cwd.to_path_buf()).unwrap();
    runtime.insert_provider("mock", script);
    runtime
}

async fn ask(agent: &AgentHandle, text: &str) -> String {
    agent.prompt(vec![Block::text(text)]).await.unwrap()
}

async fn ask_and_stop(agent: &AgentHandle, script: &Scripted, text: &str) {
    agent.send(vec![Block::text(text)]);
    script.stuck.notified().await;
    agent.cancel();
    agent.wait_idle().await;
}

#[tokio::test]
async fn requests_only_grow_at_the_end() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "hello\n").unwrap();
    let script = Scripted::new(vec![
        Reply::Message(Message::assistant(vec![Block::ToolUse {
            id: "c1".into(),
            name: "read".into(),
            input: json!({ "path": "a.txt" }),
        }])),
        says("read it"),
        says("sure"),
        says("again"),
        Reply::Stuck("hm", "wel"),
        says("back"),
    ]);
    let runtime = runtime(script.clone(), dir.path(), true);
    let agent = runtime.spawn_agent(AgentSpec::default()).unwrap();
    ask(&agent, "read a.txt").await;
    runtime.policy.set_mode(Mode::Autopilot);
    ask(&agent, "now alone").await;
    assert!(
        script.last().contains("You are on autopilot"),
        "a new mode reaches the model"
    );
    std::fs::write(dir.path().join("b.txt"), "new\n").unwrap();
    ask(&agent, "once more").await;
    ask_and_stop(&agent, &script, "think about it").await;
    ask(&agent, "go on").await;
    script.assert_only_grows();

    // Also when it continues in another process.
    let resumed = Runtime::new(runtime.config.clone(), dir.path().to_path_buf()).unwrap();
    resumed.insert_provider("mock", script.clone());
    let again = resumed.resume_agent(&agent.id).unwrap();
    ask(&again, "still there?").await;
    script.assert_only_grows();
    assert_eq!(script.sent().len(), 7);
}

#[tokio::test]
async fn a_stopped_response_stays_until_it_is_removed() {
    let dir = tempfile::tempdir().unwrap();
    let script = Scripted::new(vec![
        Reply::Stuck("the cause is the cache", "So far: "),
        says("ok"),
        says("ok"),
        says("ok"),
    ]);
    let runtime = runtime(script.clone(), dir.path(), true);
    let agent = runtime.spawn_agent(AgentSpec::default()).unwrap();
    ask_and_stop(&agent, &script, "find the bug").await;

    let saved = session::load(&agent.id).unwrap().history;
    assert_eq!(saved.last().unwrap().1.stopped, Some(true));
    ask(&agent, "use that").await;
    assert!(script.last().contains("the cause is the cache"));
    assert!(script.last().contains("So far: "));

    let edit = |keep| HistoryEdit::KeepStopped { entry: None, keep };
    agent.edit_history(edit(false)).await.unwrap();
    ask(&agent, "without it").await;
    assert!(!script.last().contains("the cause is the cache"));
    let saved = session::load(&agent.id).unwrap().history;
    assert!(
        saved.iter().any(|(_, m)| m.stopped == Some(false)),
        "it stays in the history"
    );
    agent.edit_history(edit(true)).await.unwrap();
    ask(&agent, "with it again").await;
    assert!(script.last().contains("the cause is the cache"));
}

#[tokio::test]
async fn stopped_responses_can_be_left_out_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let script = Scripted::new(vec![Reply::Stuck("dead end", ""), says("ok")]);
    let runtime = runtime(script.clone(), dir.path(), false);
    let agent = runtime.spawn_agent(AgentSpec::default()).unwrap();
    ask_and_stop(&agent, &script, "try").await;
    ask(&agent, "try again").await;
    assert!(!script.last().contains("dead end"));
}

#[tokio::test]
async fn rewinding_branches_and_forking_copies() {
    let dir = tempfile::tempdir().unwrap();
    let script = Scripted::new(vec![
        says("one"),
        says("two"),
        says("other two"),
        says("three"),
        says("forked"),
    ]);
    let runtime = runtime(script.clone(), dir.path(), true);
    let agent = runtime.spawn_agent(AgentSpec::default()).unwrap();
    ask(&agent, "first").await;
    ask(&agent, "second").await;

    let points = session::load(&agent.id).unwrap().tree.points();
    let second = points.iter().find(|p| p.text == "second").unwrap().clone();
    assert_eq!(second.kind, PointKind::Prompt);
    agent
        .edit_history(HistoryEdit::Rewind(second.after))
        .await
        .unwrap();
    ask(&agent, "second, differently").await;
    assert!(script.last().contains("first") && !script.last().contains("\"two\""));

    // The first branch is still there to go back to.
    let points = session::load(&agent.id).unwrap().tree.points();
    let two = points.iter().find(|p| p.text == "two").unwrap().clone();
    assert!(!two.current);
    agent
        .edit_history(HistoryEdit::Rewind(two.after))
        .await
        .unwrap();
    ask(&agent, "third").await;
    assert!(script.last().contains("\"two\"") && !script.last().contains("differently"));

    let copy = session::fork(&agent.id, two.after).unwrap();
    let copy = runtime.resume_agent(&copy).unwrap();
    assert_ne!(copy.id, agent.id);
    ask(&copy, "elsewhere").await;
    assert!(script.last().contains("\"two\"") && !script.last().contains("third"));
    let original = session::load(&agent.id).unwrap().history;
    assert!(!format!("{original:?}").contains("elsewhere"));
    assert!(
        agent
            .edit_history(HistoryEdit::Rewind(Some(999)))
            .await
            .is_err()
    );
}
