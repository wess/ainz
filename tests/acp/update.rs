use ainz::{
  Event,
  protocol::ToolCall,
  todo::{Todo, TodoStatus},
};
use serde_json::json;

use super::from;

#[test]
fn text_and_thinking_are_chunks() {
  let update = from(&Event::TextDelta { text: "hi".into() }).unwrap();
  assert_eq!(update["sessionUpdate"], "agent_message_chunk");
  assert_eq!(update["content"], json!({"type": "text", "text": "hi"}));
  let thought = from(&Event::ThinkingDelta { text: "hm".into() }).unwrap();
  assert_eq!(thought["sessionUpdate"], "agent_thought_chunk");
}

#[test]
fn a_call_opens_with_its_kind_and_closes_with_its_output() {
  let started = from(&Event::ToolStart {
    call: ToolCall {
      id: "c1".into(),
      name: "shell".into(),
      arguments: json!({"command": "cargo test"}),
    },
  })
  .unwrap();
  assert_eq!(started["kind"], "execute");
  assert_eq!(started["title"], "shell cargo test");
  assert_eq!(started["status"], "in_progress");
  let ended = from(&Event::ToolEnd {
    id: "c1".into(),
    output: "ok".into(),
    error: true,
  })
  .unwrap();
  assert_eq!(ended["status"], "failed");
  assert_eq!(ended["content"][0]["content"]["text"], "ok");
}

#[test]
fn the_plan_carries_every_status() {
  let plan = from(&Event::Todos {
    items: vec![
      Todo {
        text: "a".into(),
        status: TodoStatus::Done,
      },
      Todo {
        text: "b".into(),
        status: TodoStatus::InProgress,
      },
    ],
  })
  .unwrap();
  assert_eq!(plan["entries"][0]["status"], "completed");
  assert_eq!(plan["entries"][1]["status"], "in_progress");
}

#[test]
fn a_huge_output_is_clipped_on_a_character_boundary() {
  let output = "é".repeat(40 * 1024);
  let ended = from(&Event::ToolEnd {
    id: "c".into(),
    output,
    error: false,
  })
  .unwrap();
  let text = ended["content"][0]["content"]["text"].as_str().unwrap();
  assert!(text.len() < 70 * 1024);
  assert!(text.ends_with("more bytes"));
}
