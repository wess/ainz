use serde_json::json;

use super::read;

#[test]
fn text_links_and_embedded_files_become_one_prompt() {
  let (text, images) = read(&[
    json!({"type": "text", "text": "look at "}),
    json!({"type": "resource_link", "uri": "file:///w/a.rs", "name": "a.rs"}),
    json!({"type": "resource", "resource": {"uri": "file:///w/b.rs", "text": "fn b() {}"}}),
  ])
  .unwrap();
  assert!(text.starts_with("look at [@a.rs](file:///w/a.rs)"));
  assert!(text.contains("<context ref=\"file:///w/b.rs\">\nfn b() {}\n</context>"));
  assert!(images.is_empty());
}

#[test]
fn an_image_keeps_its_bytes() {
  let (_, images) =
    read(&[json!({"type": "image", "data": "eA==", "mimeType": "image/png"})]).unwrap();
  assert_eq!(images[0].url, "data:image/png;base64,eA==");
}

#[test]
fn audio_and_an_empty_prompt_are_refused() {
  assert!(read(&[json!({"type": "audio", "data": "", "mimeType": "audio/wav"})]).is_err());
  assert!(read(&[json!({"type": "text", "text": "  "})]).is_err());
  assert!(read(&[]).is_err());
}
