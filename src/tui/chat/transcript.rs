use super::*;

pub(super) fn entry_lines(entry: &Entry, expanded: bool, width: usize) -> Vec<Line<'static>> {
  match &entry.tool {
    Some(tool) => call_lines(entry, tool, expanded, width),
    None => said_lines(entry, width),
  }
}

fn said_lines(entry: &Entry, width: usize) -> Vec<Line<'static>> {
  let (nick, color) = match entry.kind {
    EntryKind::User => ("<you>", CYAN),
    EntryKind::Assistant => ("<Ainz>", ACTIVE),
    EntryKind::System | EntryKind::Cancelled => ("***", YELLOW),
    EntryKind::Tool => ("tool", MAGENTA),
    EntryKind::Error => ("***", RED),
    EntryKind::Completed => ("***", ACTIVE),
  };
  let time = if width >= 32 {
    format!(" {} ", entry.at)
  } else {
    " ".into()
  };
  let prefix = Line::from(vec![
    Span::styled(time, Style::default().fg(MUTED)),
    Span::styled(
      format!("{nick:>6} "),
      Style::default().fg(color).add_modifier(Modifier::BOLD),
    ),
  ]);
  let options = termweave::Options {
    width,
    prefix: termweave::ratatui::from_line(&prefix),
    theme: termweave::Theme {
      text: termweave::ratatui::from_style(Style::default().fg(INK)),
      heading: termweave::Style {
        bold: true,
        ..Default::default()
      },
      code: termweave::ratatui::from_style(Style::default().fg(CYAN)),
      link: termweave::ratatui::from_style(
        Style::default().fg(CYAN).add_modifier(Modifier::UNDERLINED),
      ),
      marker: termweave::ratatui::from_style(Style::default().fg(MUTED)),
    },
  };
  let document = if matches!(entry.kind, EntryKind::Assistant) {
    match &entry.stream {
      Some(stream) => stream.snapshot(&options),
      None => termweave::render(&entry.text, &options),
    }
  } else {
    let style = Style::default().fg(if matches!(entry.kind, EntryKind::User | EntryKind::Tool) {
      INK
    } else {
      color
    });
    let body = entry
      .text
      .lines()
      .map(|text| termweave::Line::styled(text, termweave::ratatui::from_style(style)))
      .collect();
    termweave::wrap(body, &options)
  };
  let mut lines = document.ratatui().lines;
  lines.extend(copy_footer(entry, width).0);
  lines
}

/// The copy row under a finished reply, and where its chips sit counting from the row's top.
pub(super) fn copy_footer(entry: &Entry, width: usize) -> (Vec<Line<'static>>, Vec<copy::Chip>) {
  if !matches!(entry.kind, EntryKind::Assistant) || entry.stream.is_some() || entry.tool.is_some() {
    return (Vec::new(), Vec::new());
  }
  let targets = copy::targets(&entry.text);
  copy::footer(&targets, prefix_width(entry, width), width)
}

/// How far a message's own text sits from the buffer's edge: the clock and the nick.
fn prefix_width(entry: &Entry, width: usize) -> usize {
  let time = if width >= 32 { entry.at.len() + 2 } else { 1 };
  time + 7
}

/// A tool call, drawn as the command line it is: a mark for how it went, what ran, what it ran
/// on, and what it wrote underneath.
///
/// The rows are wrapped here rather than left for the widget to fold, so a call that overruns
/// the buffer hangs under its own text the way a message does, and so one row of this is one
/// row of the buffer.
fn call_lines(entry: &Entry, tool: &ToolLine, expanded: bool, width: usize) -> Vec<Line<'static>> {
  let (glyph, color) = tool.state.glyph();
  let head = Line::from(vec![
    Span::styled(format!(" {}  ", entry.at), Style::default().fg(MUTED)),
    Span::styled(
      format!("{glyph} "),
      Style::default().fg(color).add_modifier(Modifier::BOLD),
    ),
    Span::styled(
      format!("{:<8}", clip(&tool.name, 8)),
      Style::default().fg(MAGENTA).add_modifier(Modifier::BOLD),
    ),
  ]);
  let mut subject = vec![termweave::Span::new(
    tool.subject.clone(),
    termweave::ratatui::from_style(Style::default().fg(INK)),
  )];
  if !tool.note.is_empty() {
    subject.push(termweave::Span::new(
      format!(" · {}", tool.note),
      termweave::ratatui::from_style(Style::default().fg(MUTED)),
    ));
  }
  let mut lines = wrapped(vec![termweave::Line { spans: subject }], &head, width);
  // while it runs, the last line it wrote; once it is over, the first few, or all of them
  let body: Vec<String> = match (&tool.live, &entry.detail, expanded) {
    (_, Some(detail), true) => display_output_lines(detail),
    (live, _, _) if !live.is_empty() => vec![if display_json(live) {
      json_summary(live)
    } else {
      live.clone()
    }],
    // one line of output is hidden unless expanded because the note already carries the signal
    (_, Some(detail), false) if !display_json(detail) => preview(detail),
    (_, Some(detail), false) if display_json(detail) => vec![json_summary(detail)],
    (_, Some(_), false) => Vec::new(),
    _ => Vec::new(),
  };
  let indent = Line::raw("           ");
  let muted = termweave::ratatui::from_style(Style::default().fg(MUTED));
  for line in body {
    lines.extend(wrapped(
      vec![termweave::Line::styled(
        if expanded { line } else { clip(&line, 160) },
        muted,
      )],
      &indent,
      width,
    ));
  }
  lines
}

/// Lays rows out under a prefix that only the first of them carries, which is what gives the
/// buffer its hanging wraps.
fn wrapped(body: Vec<termweave::Line>, prefix: &Line<'_>, width: usize) -> Vec<Line<'static>> {
  termweave::wrap(
    body,
    &termweave::Options {
      width,
      prefix: termweave::ratatui::from_line(prefix),
      theme: termweave::Theme::default(),
    },
  )
  .ratatui()
  .lines
}

/// The first few lines of what a call wrote, and a count of what is not shown.
fn preview(detail: &str) -> Vec<String> {
  let mut lines = detail.lines().filter(|line| !line.trim().is_empty());
  let shown: Vec<String> = lines.by_ref().take(3).map(str::to_string).collect();
  match lines.count() {
    0 => shown,
    rest => [shown, vec![format!("… +{rest} lines · Ctrl+O expand")]].concat(),
  }
}

fn display_output_lines(detail: &str) -> Vec<String> {
  if display_json(detail) {
    return vec![json_summary(detail)];
  }
  detail
    .lines()
    .map(str::trim)
    .filter(|line| !line.trim().is_empty())
    .map(str::to_string)
    .collect()
}

fn display_json(detail: &str) -> bool {
  let detail = detail.trim();
  if detail.is_empty() {
    return false;
  }
  serde_json::from_str::<serde_json::Value>(detail).is_ok()
}

fn json_summary(detail: &str) -> String {
  match serde_json::from_str::<serde_json::Value>(detail.trim()) {
    Ok(value) => match value {
      serde_json::Value::Array(values) => format!("{: >8} JSON array", values.len()),
      serde_json::Value::Object(values) => {
        format!("{: >8} JSON keys", values.len())
      }
      _ => "     JSON value".into(),
    },
    Err(_) => "     JSON-like output".into(),
  }
}
