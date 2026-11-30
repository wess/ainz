//! What a finished reply offers to copy: each link and each fenced block, whole. Dragging
//! across the screen picks up the hanging indent, the row breaks of a wrapped link, and the
//! transcript's border; these come out the way the model wrote them.

use unicode_width::UnicodeWidthStr;

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
  Link,
  Code,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Target {
  pub(super) kind: Kind,
  pub(super) text: String,
}

/// A target as the footer draws it: the row of the entry it sits on and the columns it spans.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Chip {
  pub(super) row: usize,
  pub(super) start: usize,
  pub(super) end: usize,
  pub(super) target: Target,
}

const LINK_LABEL: usize = 40;
const CODE_LABEL: usize = 28;

/// Links and fenced blocks in the order they appear, each once. A link inside a block is part
/// of the block.
pub(super) fn targets(text: &str) -> Vec<Target> {
  let mut found: Vec<Target> = Vec::new();
  let mut fence: Option<(&str, Vec<&str>)> = None;
  for line in text.lines() {
    let trimmed = line.trim();
    match &mut fence {
      // a block closes on a bare run of the character that opened it
      Some((open, body)) => {
        if trimmed.len() >= 3 && trimmed.chars().all(|c| open.starts_with(c)) {
          let block = body.join("\n");
          fence = None;
          push(&mut found, Kind::Code, block);
        } else {
          body.push(line);
        }
      }
      None => match ["```", "~~~"]
        .into_iter()
        .find(|marker| trimmed.starts_with(marker))
      {
        Some(marker) => fence = Some((marker, Vec::new())),
        None => {
          for link in links(line) {
            push(&mut found, Kind::Link, link.into());
          }
        }
      },
    }
  }
  if let Some((_, body)) = fence {
    push(&mut found, Kind::Code, body.join("\n"));
  }
  found
}

fn push(found: &mut Vec<Target>, kind: Kind, text: String) {
  if text.trim().is_empty() || found.iter().any(|target| target.text == text) {
    return;
  }
  found.push(Target { kind, text });
}

fn links(line: &str) -> Vec<&str> {
  let mut found = Vec::new();
  let mut rest = line;
  while let Some(at) = ["https://", "http://"]
    .into_iter()
    .filter_map(|scheme| rest.find(scheme))
    .min()
  {
    let tail = &rest[at..];
    let end = tail
      .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '`'))
      .unwrap_or(tail.len());
    let link = trim_link(&tail[..end]);
    if !link.ends_with("://") {
      found.push(link);
    }
    rest = &tail[end..];
  }
  found
}

/// Prose and Markdown close around a link: the full stop after it, the `)` of `[text](url)`,
/// the `**` of bold. A bracket the link itself opened stays.
fn trim_link(mut link: &str) -> &str {
  loop {
    let before = link;
    link = link.trim_end_matches(['.', ',', ';', ':', '!', '?', '*', '_', '\'']);
    for (open, close) in [('(', ')'), ('[', ']')] {
      if link.ends_with(close) && link.matches(open).count() < link.matches(close).count() {
        link = &link[..link.len() - 1];
      }
    }
    if link == before {
      return link;
    }
  }
}

/// The rows under a reply that name what it offers, numbered for `/copy N`, laid out from
/// `indent` and wrapped at `width`. Chip rows count from the first footer row.
pub(super) fn footer(
  targets: &[Target],
  indent: usize,
  width: usize,
) -> (Vec<Line<'static>>, Vec<Chip>) {
  let mut lines: Vec<Line<'static>> = Vec::new();
  let mut chips = Vec::new();
  if targets.is_empty() || width <= indent + 8 {
    return (lines, chips);
  }
  let room = width - indent;
  let lead = "copy ";
  let mut row: Vec<Span<'static>> = vec![
    Span::raw(" ".repeat(indent)),
    Span::styled(lead, Style::default().fg(MUTED)),
  ];
  let mut used = lead.len();
  for (index, target) in targets.iter().enumerate() {
    let number = format!("⧉ {} ", index + 1);
    let label = label(target);
    let wanted = number.width() + label.width();
    let gap = if used > lead.len() { 2 } else { 0 };
    if used + gap + wanted > room && used > lead.len() {
      lines.push(Line::from(std::mem::take(&mut row)));
      row = vec![Span::raw(" ".repeat(indent + lead.len()))];
      used = lead.len();
    } else if gap > 0 {
      row.push(Span::raw("  "));
      used += gap;
    }
    let label = fit(&label, room.saturating_sub(used + number.width()));
    let start = indent + used;
    let end = start + number.width() + label.width();
    row.push(Span::styled(
      number,
      Style::default().fg(CYAN).add_modifier(Modifier::BOLD),
    ));
    row.push(Span::styled(label, Style::default().fg(MUTED)));
    chips.push(Chip {
      row: lines.len(),
      start,
      end,
      target: target.clone(),
    });
    used = end - indent;
  }
  lines.push(Line::from(row));
  (lines, chips)
}

fn label(target: &Target) -> String {
  match target.kind {
    Kind::Link => {
      let bare = target
        .text
        .trim_start_matches("https://")
        .trim_start_matches("http://");
      fit(bare, LINK_LABEL)
    }
    Kind::Code => {
      let first = target
        .text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
      fit(&format!("code: {first}"), CODE_LABEL)
    }
  }
}

fn fit(text: &str, width: usize) -> String {
  if text.width() <= width {
    return text.into();
  }
  let mut out = String::new();
  for c in text.chars() {
    if out.width() + c.to_string().width() + 1 > width {
      break;
    }
    out.push(c);
  }
  out.push('…');
  out
}

/// What `/copy` takes: the whole of the latest reply, or its Nth target.
pub(super) fn pick(text: &str, choice: &str) -> Result<(String, String), String> {
  let choice = choice.trim();
  if choice.is_empty() {
    return Ok(("the last reply".into(), text.into()));
  }
  let found = targets(text);
  let number: usize = choice
    .parse()
    .map_err(|_| format!("/copy takes a number from the reply's copy row, not {choice:?}"))?;
  match number.checked_sub(1).and_then(|index| found.get(index)) {
    Some(target) => Ok((
      match target.kind {
        Kind::Link => format!("link {number}"),
        Kind::Code => format!("code block {number}"),
      },
      target.text.clone(),
    )),
    None if found.is_empty() => Err("the last reply has no links or code blocks".into()),
    None => Err(format!(
      "the last reply has {} to copy; pick 1 to {}",
      found.len(),
      found.len()
    )),
  }
}

#[cfg(test)]
#[path = "../../../tests/tui/copy.rs"]
mod tests;
