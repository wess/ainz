//! Puts text on the clipboard of whoever is looking at the terminal.
//!
//! OSC 52 asks the terminal itself, which is the only way that reaches the right machine over
//! ssh. Not every terminal honours it (Terminal.app ignores it; iTerm only with clipboard
//! access turned on), so a local session also hands the text to the platform's own copy tool.

use std::io::Write;
use std::process::{Command, Stdio};

use base64::{Engine, engine::general_purpose::STANDARD};

pub(super) fn write(text: &str) -> Result<(), String> {
  let terminal = osc52(text);
  let local = match std::env::var_os("SSH_CONNECTION") {
    Some(_) => Err("over ssh".to_string()),
    None => native(text),
  };
  match (terminal, local) {
    (Ok(()), _) | (_, Ok(())) => Ok(()),
    (Err(error), _) => Err(error),
  }
}

pub(super) fn sequence(text: &str) -> String {
  format!("\x1b]52;c;{}\x1b\\", STANDARD.encode(text))
}

fn osc52(text: &str) -> Result<(), String> {
  let mut out = std::io::stdout();
  out
    .write_all(sequence(text).as_bytes())
    .and_then(|()| out.flush())
    .map_err(|error| format!("the terminal would not take it: {error}"))
}

fn native(text: &str) -> Result<(), String> {
  let tools: &[&[&str]] = if cfg!(target_os = "macos") {
    &[&["pbcopy"]]
  } else {
    &[
      &["wl-copy"],
      &["xclip", "-selection", "clipboard"],
      &["xsel", "--clipboard", "--input"],
    ]
  };
  for tool in tools {
    let Ok(mut child) = Command::new(tool[0])
      .args(&tool[1..])
      .stdin(Stdio::piped())
      .stdout(Stdio::null())
      .stderr(Stdio::null())
      .spawn()
    else {
      continue;
    };
    // the pipe closes when stdin drops, which is what lets the tool finish
    let fed = child
      .stdin
      .take()
      .is_some_and(|mut stdin| stdin.write_all(text.as_bytes()).is_ok());
    let done = child.wait().is_ok_and(|status| status.success());
    if fed && done {
      return Ok(());
    }
  }
  Err("no clipboard tool".into())
}
