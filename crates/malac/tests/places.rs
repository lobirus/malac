//! Finding the way around a daemon: what `malac` opens, which model new
//! agents get, and conversations that go back or split.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::*;
use malac::client::{Client, Events, Launched};
use malac::protocol::{Command, Launch, ServerMessage, WorkspaceChoice};
use malac_core::event::Event;
use malac_core::message::Role;
use serde_json::Value;

struct Opened {
    launched: Launched,
    tab: String,
    cwd: PathBuf,
}

async fn launch(client: &Client, options: Launch) -> Opened {
    let launched = client.launch(options).await.unwrap();
    let id = launched.tab.clone().expect("a tab");
    let tab = launched.workspace.tab(&id).unwrap();
    Opened {
        tab: id,
        cwd: tab.cwd.clone(),
        launched,
    }
}

fn from(cwd: &Path) -> Launch {
    Launch {
        cwd: cwd.to_owned(),
        ..Default::default()
    }
}

/// Prompts an agent of a tab (a new one by default) and waits for the answer.
async fn ask(
    client: &Client,
    events: &mut Events,
    (tab, agent): (&str, Option<&str>),
    text: &str,
) -> String {
    let reply = client
        .request(Command::Prompt {
            tab: Some(tab.to_owned()),
            agent: agent.map(str::to_owned),
            text: text.to_owned(),
            images: Vec::new(),
            attachments: Vec::new(),
            model: None,
        })
        .await
        .unwrap();
    let ServerMessage::Ack {
        agent: Some(agent), ..
    } = reply
    else {
        panic!("ack with an agent expected, got {reply:?}");
    };
    wait_for(events, |m| match m {
        ServerMessage::Event { envelope, .. } if envelope.agent == agent => {
            matches!(envelope.event, Event::TurnFinished { .. }).then_some(())
        }
        _ => None,
    })
    .await;
    agent
}

#[tokio::test(flavor = "multi_thread")]
async fn launching_goes_to_a_session_workspace_or_tab() {
    let _guard = exclusive().await;
    let daemon = start_daemon(Scripted::new(Vec::new()), false).await;
    let file = daemon.file().clone();
    let hub = daemon.hub().clone();
    let server = tokio::spawn(daemon.run());
    let (client, _events, _) = Client::connect(&file).await.unwrap();
    let (api, web) = (project(&[]), project(&[]));
    let name = |path: &Path| path.file_name().unwrap().to_string_lossy().into_owned();

    let first = launch(&client, from(&api)).await;
    assert_eq!(first.cwd, api);
    let again = launch(&client, from(&web)).await;
    assert_eq!(again.tab, first.tab, "the most recent tab, from anywhere");

    let new = Launch {
        new_tab: true,
        ..from(&web)
    };
    let second = launch(&client, new).await;
    assert_ne!(second.tab, first.tab);
    assert_eq!(second.cwd, api, "a new tab in the workspace last used");
    assert_eq!(second.launched.workspace.tabs.len(), 2);

    let by_path = Launch {
        folder: Some(".".into()),
        ..from(&web)
    };
    let third = launch(&client, by_path).await;
    assert_eq!(third.cwd, web, "a workspace the folder did not have yet");
    let by_name = Launch {
        folder: Some(name(&api)),
        ..from(&web)
    };
    let back = launch(&client, by_name).await;
    assert_eq!(back.tab, second.tab, "the tab last used there");
    let numbered = Launch {
        tab: Some("1".into()),
        ..from(&web)
    };
    assert_eq!(launch(&client, numbered).await.tab, first.tab);

    let fresh = Launch {
        workspace: WorkspaceChoice::New,
        name: Some("spike".into()),
        ..from(&web)
    };
    let spike = launch(&client, fresh).await;
    assert_eq!(spike.launched.workspace.name, "spike");
    // A tab is found in other sessions too, and one named by its session.
    let elsewhere = Launch {
        tab: Some(first.tab.clone()),
        ..from(&web)
    };
    let found = launch(&client, elsewhere).await;
    assert_eq!(found.launched.workspace.id, first.launched.workspace.id);
    let named = Launch {
        workspace: WorkspaceChoice::Open("spike".into()),
        ..from(&api)
    };
    assert_eq!(launch(&client, named).await.tab, spike.tab);

    let wrong = Launch {
        tab: Some("nowhere".into()),
        ..from(&api)
    };
    let err = client.launch(wrong).await.err().unwrap().to_string();
    assert!(err.contains("no tab `nowhere`"), "{err}");

    hub.request_stop("done");
    server.await.unwrap().unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn new_agents_get_the_nearest_model_set() {
    let _guard = exclusive().await;
    let daemon = start_daemon(Scripted::new(Vec::new()), false).await;
    let file = daemon.file().clone();
    let hub = daemon.hub().clone();
    let server = tokio::spawn(daemon.run());
    let (client, _events, snapshot) = Client::connect(&file).await.unwrap();
    assert_eq!(snapshot.default_model.as_deref(), Some("mock/test"));
    let api = project(&[]);
    let opened = launch(&client, from(&api)).await;
    let session = opened.launched.workspace.id.clone();

    let start = async |model: Option<&str>| -> (String, String) {
        let reply = client
            .request(Command::AgentStart {
                tab: opened.tab.clone(),
                model: model.map(str::to_owned),
                label: None,
            })
            .await
            .unwrap();
        let ServerMessage::Ack {
            agent: Some(agent), ..
        } = reply
        else {
            panic!("ack with an agent expected, got {reply:?}");
        };
        let reply = client
            .request(Command::Snapshot { workspace: None })
            .await
            .unwrap();
        let ServerMessage::Snapshot(snapshot) = reply else {
            panic!("snapshot expected");
        };
        let workspace = snapshot.workspace.unwrap();
        let agents = &workspace.tab(&opened.tab).unwrap().snapshots;
        let started = agents.iter().find(|a| a.snapshot.info.id == agent);
        (agent, started.unwrap().snapshot.model.clone())
    };
    let set = async |folder: Option<&Path>, model: Option<&str>| {
        client
            .request(Command::DefaultModel {
                workspace: Some(session.clone()),
                folder: folder.map(Path::to_path_buf),
                model: model.map(str::to_owned),
            })
            .await
            .unwrap();
    };

    let (agent, model) = start(None).await;
    assert_eq!(model, "mock/test", "the configured one");
    client
        .request(Command::Model {
            agent,
            model: "mock/fast".into(),
        })
        .await
        .unwrap();
    assert_eq!(start(None).await.1, "mock/fast", "the one picked last");
    set(None, Some("mock/test")).await;
    assert_eq!(start(None).await.1, "mock/test", "the session's");
    set(Some(&api), Some("mock/fast")).await;
    assert_eq!(start(None).await.1, "mock/fast", "the workspace's");
    set(Some(&api), None).await;
    set(None, None).await;
    assert_eq!(start(Some("mock/test")).await.1, "mock/test");
    assert_eq!(start(None).await.1, "mock/test", "picked last again");

    hub.request_stop("done");
    server.await.unwrap().unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn conversations_go_back_and_split() {
    let _guard = exclusive().await;
    let script: Arc<Scripted> = Scripted::new(vec![
        answer("one"),
        answer("two"),
        answer("three"),
        answer("four"),
    ]);
    let daemon = start_daemon(script.clone(), false).await;
    let file = daemon.file().clone();
    let hub = daemon.hub().clone();
    let server = tokio::spawn(daemon.run());
    let (client, mut events, _) = Client::connect(&file).await.unwrap();
    let opened = launch(&client, from(&project(&[]))).await;
    let agent = ask(&client, &mut events, (&opened.tab, None), "first").await;
    ask(&client, &mut events, (&opened.tab, Some(&agent)), "second").await;

    let points = async || -> Vec<Value> {
        let path = format!("/api/sessions/{agent}/tree");
        let tree: Value = client.get(&path).await.unwrap();
        tree["points"].as_array().unwrap().clone()
    };
    let before = points().await;
    let texts: Vec<&str> = before.iter().filter_map(|p| p["text"].as_str()).collect();
    assert_eq!(texts, ["first", "one", "second", "two"]);

    let entry = serde_json::from_value(before[2]["after"].clone()).unwrap();
    let rewind = Command::Rewind {
        agent: agent.clone(),
        entry,
    };
    client.request(rewind).await.unwrap();
    wait_for(&mut events, |m| match m {
        ServerMessage::Event { envelope, .. } => {
            matches!(envelope.event, Event::HistoryChanged).then_some(())
        }
        _ => None,
    })
    .await;
    ask(&client, &mut events, (&opened.tab, Some(&agent)), "instead").await;
    let sent = request_text(&script.last_request());
    assert!(sent.contains("one") && sent.contains("instead"), "{sent}");
    assert!(!sent.contains("second"), "{sent}");
    let after = points().await;
    assert_eq!(after.len(), 6, "the other branch is still there");
    assert_eq!(after[2]["current"], false);

    let reply = client
        .request(Command::Fork {
            agent: agent.clone(),
            entry: None,
        })
        .await
        .unwrap();
    let ServerMessage::Ack {
        agent: Some(copy),
        tab: Some(tab),
        ..
    } = reply
    else {
        panic!("ack with the copy and its tab expected, got {reply:?}");
    };
    assert_ne!((&copy, &tab), (&agent, &opened.tab));
    ask(&client, &mut events, (&tab, Some(&copy)), "onwards").await;
    let sent = script.last_request();
    let prompts = sent.iter().filter(|m| m.role == Role::User).count();
    assert_eq!(prompts, 3, "the copy has the whole conversation");
    assert_eq!(points().await.len(), 6, "and the original is as it was");

    hub.request_stop("done");
    server.await.unwrap().unwrap();
}
