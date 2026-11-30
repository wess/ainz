//! `ainz acp`: Ainz as an Agent Client Protocol agent, so an editor or another harness can drive
//! it over stdio without knowing anything Ainz-specific. JSON-RPC lines in and out, as `ainz rpc`
//! speaks; this front end only changes the vocabulary.
//!
//! Sessions are Ainz sessions: each one is saved where `ainz resume` finds it, and an ACP client
//! can load one back. One prompt runs at a time; while it does, stdin still carries the client's
//! answers to permission questions and its cancel.

mod link;
mod prompt;
mod update;

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use ainz::{
  Agent, Config, EventSink, McpHub, RunOptions, RuntimeProvider, Session, SessionStore,
  protocol::Role, run_control,
};
use anyhow::Result;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
  app::make_agent_parts,
  rpc_cli::{
    INVALID_PARAMS, Input, NO_SUCH_METHOD, PARSE_ERROR, RUN_ACTIVE, RUN_FAILED, failure, parse,
    writer,
  },
};
use link::Link;

const PROTOCOL_VERSION: u64 = 1;

struct Slot {
  agent: Agent<RuntimeProvider>,
  options: RunOptions,
  mcp: Arc<McpHub>,
  session: Session,
}

/// One line off stdin: a request or notification from the client, or its answer to one of ours.
enum Incoming {
  Request(crate::rpc_cli::Request),
  Answer(Value),
}

pub async fn run(config: Config, no_save: bool) -> Result<()> {
  let (out, writer) = writer();
  let link = Link::new(out.clone());
  let store = SessionStore::default_store()?;
  let mut sessions: HashMap<String, Slot> = HashMap::new();
  let mut input = Input::new(tokio::io::stdin());
  let served = async {
    while let Some(line) = input.next().await? {
      let Some(incoming) = read(line.as_deref(), &link) else {
        continue;
      };
      let request = match incoming {
        Incoming::Answer(answer) => {
          link.answer(&answer);
          continue;
        }
        Incoming::Request(request) => request,
      };
      let id = request.id.clone();
      let params = &request.params;
      match request.method.as_str() {
        "initialize" => out.reply(
          id,
          json!({
            "protocolVersion": PROTOCOL_VERSION,
            "agentCapabilities": {
              "loadSession": true,
              "promptCapabilities": {"image": true, "audio": false, "embeddedContext": true},
            },
            "authMethods": [],
            "agentInfo": {"name": "ainz", "title": "Ainz", "version": env!("CARGO_PKG_VERSION")},
          }),
        ),
        // the provider's key is Ainz's own configuration; there is nothing to sign in to here
        "authenticate" => out.reply(id, json!({})),
        "session/new" => {
          let Some(cwd) = workspace(params) else {
            out.fail(id, INVALID_PARAMS, "cwd must be an absolute path");
            continue;
          };
          match open(&config, &link, Session::new(cwd.clone()), &cwd).await {
            Ok(slot) => {
              let session = slot.session.id.to_string();
              sessions.insert(session.clone(), slot);
              out.reply(id, json!({"sessionId": session}));
            }
            Err(error) => out.fail(id, RUN_FAILED, &format!("{error:#}")),
          }
        }
        "session/load" => {
          let wanted = params
            .get("sessionId")
            .and_then(Value::as_str)
            .and_then(|id| Uuid::parse_str(id).ok());
          let (Some(wanted), Some(cwd)) = (wanted, workspace(params)) else {
            out.fail(
              id,
              INVALID_PARAMS,
              "sessionId and an absolute cwd are required",
            );
            continue;
          };
          let opened = match store.load(wanted).await {
            Ok(session) => open(&config, &link, session, &cwd).await,
            Err(error) => Err(error),
          };
          match opened {
            Ok(slot) => {
              let session = slot.session.id.to_string();
              replay(&link, &session, &slot.session);
              sessions.insert(session, slot);
              out.reply(id, Value::Null);
            }
            Err(error) => out.fail(id, RUN_FAILED, &format!("{error:#}")),
          }
        }
        "session/prompt" => {
          let named = params.get("sessionId").and_then(Value::as_str);
          let Some(slot) = named.and_then(|named| sessions.get_mut(named)) else {
            out.fail(id, INVALID_PARAMS, "no such session");
            continue;
          };
          let blocks = params
            .get("prompt")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
          let (text, images) = match prompt::read(blocks) {
            Ok(read) => read,
            Err(error) => {
              out.fail(id, INVALID_PARAMS, &error);
              continue;
            }
          };
          let (outcome, cancelled) = turn(slot, text, images, &mut input, &link).await?;
          // a transcript that could not be written does not stop the server
          let saved = match no_save {
            true => Ok(()),
            false => store.save(&slot.session).await,
          };
          match (outcome, cancelled) {
            (_, true) => out.reply(id, json!({"stopReason": "cancelled"})),
            (Ok(_), false) => out.reply(id, json!({"stopReason": "end_turn"})),
            (Err(error), false) => {
              let mut message = format!("{error:#}");
              if let Err(error) = saved {
                message.push_str(&format!("; the session was not saved: {error:#}"));
              }
              out.fail(id, RUN_FAILED, &message);
            }
          }
        }
        // a cancel with nothing running has nothing to stop
        "session/cancel" => {}
        _ => out.fail(id, NO_SUCH_METHOD, "method not found"),
      }
    }
    anyhow::Ok(())
  }
  .await;
  link.hang_up();
  for slot in sessions.values() {
    slot.mcp.shutdown();
  }
  out.close();
  drop(writer.await);
  served
}

/// One prompt, to its end. The client can still answer permission questions and cancel while it
/// runs; anything else it asks waits for the turn to finish. The flag says the turn was
/// cancelled, by the client or by its going away.
async fn turn<R: tokio::io::AsyncRead + Unpin>(
  slot: &mut Slot,
  text: String,
  images: Vec<ainz::protocol::Image>,
  input: &mut Input<R>,
  link: &Link,
) -> Result<(Result<String>, bool)> {
  let (controller, mut inbox) = run_control();
  let session = slot.session.id.to_string();
  let execution = async {
    match images.is_empty() {
      true => {
        slot
          .agent
          .run_controlled(&mut slot.session, text, slot.options.clone(), &mut inbox)
          .await
      }
      false => {
        slot
          .agent
          .run_controlled_with_images(
            &mut slot.session,
            text,
            images,
            slot.options.clone(),
            &mut inbox,
          )
          .await
      }
    }
  };
  tokio::pin!(execution);
  let mut cancelled = false;
  let mut open = true;
  let outcome = loop {
    tokio::select! {
      result = &mut execution => break result,
      line = input.next(), if open => match line? {
        Some(line) => match read(line.as_deref(), link) {
          Some(Incoming::Answer(answer)) => link.answer(&answer),
          Some(Incoming::Request(request)) if request.method == "session/cancel" => {
            if request.params.get("sessionId").and_then(Value::as_str) == Some(session.as_str()) {
              cancelled = true;
              controller.cancel();
            }
          }
          Some(Incoming::Request(request)) => {
            link.out().fail(request.id, RUN_ACTIVE, "a prompt is already running");
          }
          None => {}
        },
        None => {
          open = false;
          cancelled = true;
          controller.cancel();
          link.hang_up();
        }
      },
    }
  };
  Ok((outcome, cancelled))
}

async fn open(
  config: &Config,
  link: &Link,
  session: Session,
  cwd: &std::path::Path,
) -> Result<Slot> {
  let id = session.id.to_string();
  let events = EventSink::new({
    let link = link.clone();
    let id = id.clone();
    move |event| {
      if let Some(update) = update::from(&event) {
        link.notify(&id, update);
      }
    }
  });
  let (agent, options, mcp) = make_agent_parts(cwd, config, events, link.approver(id)).await?;
  Ok(Slot {
    agent,
    options,
    mcp,
    session,
  })
}

/// A loaded session's conversation, sent back as the updates that would have drawn it.
fn replay(link: &Link, id: &str, session: &Session) {
  for message in session.messages().unwrap_or_default() {
    let Some(text) = message.content.as_deref().filter(|text| !text.is_empty()) else {
      continue;
    };
    match message.role {
      Role::User => link.notify(id, update::chunk("user_message_chunk", text)),
      Role::Assistant => link.notify(id, update::chunk("agent_message_chunk", text)),
      Role::System | Role::Tool => {}
    }
  }
}

fn workspace(params: &Value) -> Option<PathBuf> {
  params
    .get("cwd")
    .and_then(Value::as_str)
    .map(PathBuf::from)
    .filter(|path| path.is_absolute())
}

/// A line is either a message with a method, or the client's answer to one of ours. Anything
/// else is answered as JSON-RPC answers it.
fn read(line: Option<&[u8]>, link: &Link) -> Option<Incoming> {
  let Some(line) = line else {
    link.out().send(&failure(
      Value::Null,
      PARSE_ERROR,
      "request line is too long",
    ));
    return None;
  };
  if let Ok(value) = serde_json::from_slice::<Value>(line)
    && value.get("method").is_none()
    && value.get("id").is_some()
    && (value.get("result").is_some() || value.get("error").is_some())
  {
    return Some(Incoming::Answer(value));
  }
  match parse(line) {
    Ok(request) => Some(Incoming::Request(request)),
    Err(rejected) => {
      link.out().send(&rejected);
      None
    }
  }
}
