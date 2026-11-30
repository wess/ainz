//! An ACP prompt is a list of content blocks; a run takes text and pictures. Text and links read
//! as written, an embedded file comes in as context the model can quote, and an image keeps its
//! bytes.

use ainz::protocol::Image;
use serde_json::Value;

pub(crate) fn read(blocks: &[Value]) -> Result<(String, Vec<Image>), String> {
  let mut text = String::new();
  let mut images = Vec::new();
  for block in blocks {
    let field = |name: &str| block.get(name).and_then(Value::as_str);
    match field("type") {
      Some("text") => text.push_str(field("text").unwrap_or_default()),
      Some("resource_link") => {
        let uri = field("uri").ok_or("a resource link needs a uri")?;
        let name = field("name").unwrap_or(uri);
        text.push_str(&format!("[@{name}]({uri})"));
      }
      Some("resource") => {
        let resource = block
          .get("resource")
          .ok_or("a resource block needs a resource")?;
        let uri = resource
          .get("uri")
          .and_then(Value::as_str)
          .unwrap_or_default();
        match resource.get("text").and_then(Value::as_str) {
          Some(body) => {
            text.push_str(&format!("\n<context ref=\"{uri}\">\n{body}\n</context>\n"));
          }
          None => text.push_str(&format!("[@{uri}]({uri})")),
        }
      }
      Some("image") => {
        let data = field("data").ok_or("an image block needs data")?;
        let media = field("mimeType").ok_or("an image block needs a mimeType")?;
        images.push(Image {
          url: format!("data:{media};base64,{data}"),
          detail: None,
          path: None,
        });
      }
      Some(other) => return Err(format!("Ainz does not take {other} content")),
      None => return Err("a content block needs a type".into()),
    }
  }
  if text.trim().is_empty() && images.is_empty() {
    return Err("the prompt is empty".into());
  }
  Ok((text, images))
}

#[cfg(test)]
#[path = "../../tests/acp/prompt.rs"]
mod tests;
