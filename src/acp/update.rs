//! What a run reports, said the way an ACP client draws it: `session/update` notifications for
//! message text, thinking, tool calls and the plan.

use ainz::{
  Event,
  protocol::ToolCall,
  todo::{Todo, TodoStatus},
};
use serde_json::{Value, json};

/// The most of one call's output a client is sent; the whole of it stays in the session.
const MAX_OUTPUT: usize = 64 * 1024;

/// The update for one event, or nothing for an event a client has no place for. A subagent's
/// own stream stays with Ainz; the client sees the call that started it.
pub(crate) fn from(event: &Event) -> Option<Value> {
  match event {
    Event::TextDelta { text } => Some(chunk("agent_message_chunk", text)),
    Event::ThinkingDelta { text } => Some(chunk("agent_thought_chunk", text)),
    Event::Notice { message } => Some(chunk("agent_thought_chunk", &format!("{message}\n"))),
    Event::ToolStart { call } => Some(json!({
      "sessionUpdate": "tool_call",
      "toolCallId": call.id,
      "title": title(call),
      "kind": kind(&call.name),
      "status": "in_progress",
      "rawInput": call.arguments,
    })),
    Event::ToolEnd { id, output, error } => Some(json!({
      "sessionUpdate": "tool_call_update",
      "toolCallId": id,
      "status": if *error { "failed" } else { "completed" },
      "content": [{"type": "content", "content": {"type": "text", "text": clip(output)}}],
    })),
    Event::Todos { items } => Some(plan(items)),
    _ => None,
  }
}

pub(crate) fn chunk(kind: &str, text: &str) -> Value {
  json!({"sessionUpdate": kind, "content": {"type": "text", "text": text}})
}

/// What ran and on what, as one line: `shell cargo test`, `edit src/main.rs`.
pub(crate) fn title(call: &ToolCall) -> String {
  match ainz::agent::subject(&call.arguments) {
    Some(subject) => format!("{} {subject}", call.name),
    None => call.name.clone(),
  }
}

/// ACP's tool kinds pick the icon a client shows; anything Ainz does not name is `other`.
pub(crate) fn kind(name: &str) -> &'static str {
  match name {
    "read" => "read",
    "list" | "search" => "search",
    "write" | "edit" => "edit",
    "shell" => "execute",
    "fetch" => "fetch",
    "todo" => "think",
    _ => "other",
  }
}

fn plan(items: &[Todo]) -> Value {
  let entries: Vec<Value> = items
    .iter()
    .map(|todo| {
      json!({
        "content": todo.text,
        "priority": "medium",
        "status": match todo.status {
          TodoStatus::Pending => "pending",
          TodoStatus::InProgress => "in_progress",
          TodoStatus::Done => "completed",
        },
      })
    })
    .collect();
  json!({"sessionUpdate": "plan", "entries": entries})
}

fn clip(output: &str) -> String {
  if output.len() <= MAX_OUTPUT {
    return output.into();
  }
  let mut end = MAX_OUTPUT;
  while !output.is_char_boundary(end) {
    end -= 1;
  }
  format!("{}\n… {} more bytes", &output[..end], output.len() - end)
}

#[cfg(test)]
#[path = "../../tests/acp/update.rs"]
mod tests;
