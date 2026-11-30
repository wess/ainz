use super::{Kind, Target, footer, pick, targets};

fn link(text: &str) -> Target {
  Target {
    kind: Kind::Link,
    text: text.into(),
  }
}

#[test]
fn a_bare_link_comes_out_whole() {
  let long = "https://console.cloud.google.com/logs/query;query=resource.type%3D%22cloud_run_revision%22%0Aresource.labels.service_name%3D%22api%22?project=naxos-2020";
  assert_eq!(
    targets(&format!("1. Slow requests\n\n{long}\n\nThis lists")),
    vec![link(long)]
  );
}

#[test]
fn markdown_and_prose_around_a_link_are_left_behind() {
  let text = "open [Logs](https://a.example/logs?x=1) and (https://b.example/q). See **https://c.example/p**, then https://d.example/w_(x).";
  assert_eq!(
    targets(text),
    vec![
      link("https://a.example/logs?x=1"),
      link("https://b.example/q"),
      link("https://c.example/p"),
      link("https://d.example/w_(x)"),
    ]
  );
}

#[test]
fn a_fenced_block_is_one_target_and_keeps_its_links() {
  let text = "before https://x.example\n\n```\nresource.type=\"cloud_run_revision\"\nhttpRequest.latency>\"2s\" https://in.example\n```\nafter https://x.example";
  assert_eq!(
    targets(text),
    vec![
      link("https://x.example"),
      Target {
        kind: Kind::Code,
        text: "resource.type=\"cloud_run_revision\"\nhttpRequest.latency>\"2s\" https://in.example"
          .into(),
      },
    ]
  );
}

#[test]
fn a_block_left_open_still_counts() {
  let found = targets("~~~sh\nbun test");
  assert_eq!(found.len(), 1);
  assert_eq!(found[0].text, "bun test");
}

#[test]
fn chips_wrap_and_stay_inside_the_width() {
  let found: Vec<Target> = (0..6)
    .map(|n| {
      link(&format!(
        "https://example.com/a/long/path/number/{n}/that/runs/on"
      ))
    })
    .collect();
  let (lines, chips) = footer(&found, 14, 80);
  assert!(lines.len() > 1);
  assert_eq!(chips.len(), 6);
  for chip in &chips {
    assert!(chip.start >= 14 && chip.end <= 80, "{chip:?}");
  }
  for line in &lines {
    assert!(line.width() <= 80);
  }
  // chips on one row never overlap
  for pair in chips.windows(2) {
    if pair[0].row == pair[1].row {
      assert!(pair[0].end < pair[1].start);
    }
  }
}

#[test]
fn copy_takes_the_reply_or_one_target() {
  let text = "see https://a.example and\n```\ncode\n```";
  assert_eq!(pick(text, "").unwrap().1, text);
  assert_eq!(
    pick(text, "1").unwrap(),
    ("link 1".into(), "https://a.example".into())
  );
  assert_eq!(
    pick(text, "2").unwrap(),
    ("code block 2".into(), "code".into())
  );
  assert!(pick(text, "3").is_err());
  assert!(pick(text, "x").is_err());
  assert!(pick("no links", "1").is_err());
}
