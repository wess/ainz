#![cfg(feature = "cli")]

use std::process::Stdio;

use serde_json::{Value, json};
use tokio::{
  io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines},
  net::TcpListener,
  process::{ChildStdin, ChildStdout, Command},
};

/// A provider that asks to write a file, then says it is done.
async fn provider() -> (String, tokio::task::JoinHandle<()>) {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = listener.local_addr().unwrap();
  let bodies = [
    json!({"choices": [{"message": {"content": "", "tool_calls": [{
      "id": "call_1", "type": "function",
      "function": {"name": "write", "arguments": "{\"path\":\"note.txt\",\"content\":\"hi\"}"},
    }]}}], "usage": {"prompt_tokens": 2, "completion_tokens": 1}}),
    json!({"choices": [{"message": {"content": "wrote it", "tool_calls": []}}],
      "usage": {"prompt_tokens": 2, "completion_tokens": 1}}),
  ];
  let server = tokio::spawn(async move {
    for body in bodies {
      let (mut socket, _) = listener.accept().await.unwrap();
      let mut request = vec![0; 64 * 1024];
      let _ = socket.read(&mut request).await.unwrap();
      let body = body.to_string();
      let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len(),
      );
      socket.write_all(response.as_bytes()).await.unwrap();
    }
  });
  (format!("http://{address}"), server)
}

async fn send(stdin: &mut ChildStdin, value: Value) {
  stdin
    .write_all(format!("{value}\n").as_bytes())
    .await
    .unwrap();
}

async fn next(lines: &mut Lines<BufReader<ChildStdout>>) -> Value {
  let line = lines
    .next_line()
    .await
    .unwrap()
    .expect("ainz acp closed stdout");
  serde_json::from_str(&line).unwrap()
}

#[tokio::test]
async fn an_acp_client_drives_a_turn_and_answers_its_permission_question() {
  let (endpoint, server) = provider().await;
  let home = tempfile::tempdir().unwrap();
  let workspace = tempfile::tempdir().unwrap();
  let cwd = workspace.path().canonicalize().unwrap();
  let mut child = Command::new(env!("CARGO_BIN_EXE_ainz"))
    .env("HOME", home.path())
    .env("XDG_DATA_HOME", home.path().join("data"))
    .env("XDG_CONFIG_HOME", home.path().join("config"))
    .env("AINZ_INIT", "NONE")
    .args([
      "--model",
      "test",
      "--endpoint",
      &endpoint,
      "--permissions",
      "ask",
      "acp",
      "--no-save",
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true)
    .spawn()
    .unwrap();
  let mut stdin = child.stdin.take().unwrap();
  let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();

  send(
    &mut stdin,
    json!({"jsonrpc": "2.0", "id": 0, "method": "initialize",
      "params": {"protocolVersion": 1, "clientCapabilities": {}}}),
  )
  .await;
  let initialized = next(&mut lines).await;
  assert_eq!(initialized["result"]["protocolVersion"], 1);
  assert_eq!(
    initialized["result"]["agentCapabilities"]["loadSession"],
    true
  );

  send(
    &mut stdin,
    json!({"jsonrpc": "2.0", "id": 1, "method": "session/new",
      "params": {"cwd": cwd, "mcpServers": []}}),
  )
  .await;
  let created = next(&mut lines).await;
  let session = created["result"]["sessionId"]
    .as_str()
    .unwrap_or_else(|| panic!("{created}"))
    .to_string();

  send(
    &mut stdin,
    json!({"jsonrpc": "2.0", "id": 2, "method": "session/prompt",
      "params": {"sessionId": session, "prompt": [{"type": "text", "text": "write a note"}]}}),
  )
  .await;

  let mut updates = Vec::new();
  let finished = loop {
    let message = next(&mut lines).await;
    match message["method"].as_str() {
      Some("session/request_permission") => {
        assert_eq!(message["params"]["sessionId"], session);
        assert_eq!(message["params"]["toolCall"]["kind"], "edit");
        send(
          &mut stdin,
          json!({"jsonrpc": "2.0", "id": message["id"],
            "result": {"outcome": {"outcome": "selected", "optionId": "allow_once"}}}),
        )
        .await;
      }
      Some("session/update") => updates.push(message["params"]["update"].clone()),
      _ if message["id"] == 2 => break message,
      _ => panic!("unexpected {message}"),
    }
  };
  assert_eq!(finished["result"]["stopReason"], "end_turn", "{finished}");
  assert_eq!(
    tokio::fs::read_to_string(cwd.join("note.txt"))
      .await
      .unwrap(),
    "hi"
  );
  let kinds: Vec<&str> = updates
    .iter()
    .filter_map(|update| update["sessionUpdate"].as_str())
    .collect();
  assert!(kinds.contains(&"tool_call"), "{kinds:?}");
  assert!(kinds.contains(&"tool_call_update"), "{kinds:?}");
  let said: String = updates
    .iter()
    .filter(|update| update["sessionUpdate"] == "agent_message_chunk")
    .filter_map(|update| update["content"]["text"].as_str())
    .collect();
  assert_eq!(said, "wrote it");

  drop(stdin);
  let status = child.wait().await.unwrap();
  assert!(status.success());
  server.await.unwrap();
}
