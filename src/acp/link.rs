//! The requests Ainz sends the client, and the answers that come back on the same stdin the
//! client's own requests arrive on. Asking for permission is the only one today.

use std::{
  collections::{HashMap, HashSet},
  sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
  },
};

use ainz::{Approver, protocol::ToolCall};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use super::update;
use crate::rpc_cli::Out;

#[derive(Clone)]
pub(crate) struct Link {
  out: Out,
  waiting: Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>,
  next: Arc<AtomicU64>,
}

impl Link {
  pub(crate) fn new(out: Out) -> Self {
    Self {
      out,
      waiting: Arc::default(),
      next: Arc::default(),
    }
  }

  pub(crate) fn out(&self) -> &Out {
    &self.out
  }

  pub(crate) fn notify(&self, session: &str, update: Value) {
    self.out.send(&json!({
      "jsonrpc": "2.0",
      "method": "session/update",
      "params": {"sessionId": session, "update": update},
    }));
  }

  fn ask(&self, method: &str, params: Value) -> oneshot::Receiver<Value> {
    let id = self.next.fetch_add(1, Ordering::Relaxed);
    let (sender, receiver) = oneshot::channel();
    if let Ok(mut waiting) = self.waiting.lock() {
      waiting.insert(id, sender);
    }
    self
      .out
      .send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
    receiver
  }

  /// Hands an answer to whoever asked. An error, or an id nobody is waiting on, answers with
  /// null, which every asker reads as no.
  pub(crate) fn answer(&self, message: &Value) {
    let Some(id) = message.get("id").and_then(Value::as_u64) else {
      return;
    };
    let sender = self
      .waiting
      .lock()
      .ok()
      .and_then(|mut waiting| waiting.remove(&id));
    if let Some(sender) = sender {
      drop(sender.send(message.get("result").cloned().unwrap_or(Value::Null)));
    }
  }

  /// Drops every question still open, so nothing waits on a client that has gone.
  pub(crate) fn hang_up(&self) {
    if let Ok(mut waiting) = self.waiting.lock() {
      waiting.clear();
    }
  }

  /// Asks the client about each call the mode and rules leave open. "Always" holds for that tool
  /// for the rest of this session.
  pub(crate) fn approver(&self, session: String) -> Approver {
    let link = self.clone();
    let always: Arc<Mutex<HashSet<String>>> = Arc::default();
    Arc::new(move |call, _risk| {
      if always
        .lock()
        .is_ok_and(|always| always.contains(&call.name))
      {
        return Box::pin(async { true });
      }
      let answer = link.ask("session/request_permission", request(&session, call));
      let always = always.clone();
      let name = call.name.clone();
      Box::pin(async move {
        let chosen = answer.await.ok().and_then(|result| chosen(&result));
        if chosen.as_deref() == Some("allow_always")
          && let Ok(mut always) = always.lock()
        {
          always.insert(name);
        }
        matches!(chosen.as_deref(), Some("allow_once" | "allow_always"))
      })
    })
  }
}

fn request(session: &str, call: &ToolCall) -> Value {
  json!({
    "sessionId": session,
    "toolCall": {
      "toolCallId": call.id,
      "title": update::title(call),
      "kind": update::kind(&call.name),
      "status": "pending",
      "rawInput": call.arguments,
    },
    "options": [
      {"optionId": "allow_once", "name": "Allow", "kind": "allow_once"},
      {"optionId": "allow_always", "name": format!("Always allow {}", call.name), "kind": "allow_always"},
      {"optionId": "reject_once", "name": "Refuse", "kind": "reject_once"},
    ],
  })
}

/// The option a client picked; a cancelled question picked nothing.
pub(crate) fn chosen(result: &Value) -> Option<String> {
  let outcome = result.get("outcome")?;
  (outcome.get("outcome")?.as_str()? == "selected")
    .then(|| outcome.get("optionId")?.as_str().map(str::to_string))
    .flatten()
}
