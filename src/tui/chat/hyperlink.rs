//! OSC 8 over the copy chips that name a link, so cmd+click opens the whole link and the
//! terminal's own "copy link" copies it, with the mouse left to the terminal. ratatui writes
//! cells and knows nothing of hyperlinks, so once it has drawn a frame the chips are written
//! again, the same cells, inside the link.

use std::io::{self, Write};

use crossterm::{
  cursor::{MoveTo, RestorePosition, SavePosition},
  queue,
  style::{Print, PrintStyledContent, ResetColor, StyledContent},
};
use ratatui::{backend::IntoCrossterm, buffer::Buffer};

use super::{Rect, copy};

pub(super) struct Link {
  x: u16,
  y: u16,
  url: String,
  cells: Vec<ratatui::buffer::Cell>,
}

/// The cells under each link chip as the frame finally has them, colours from the theme and all.
pub(super) fn capture(buffer: &Buffer, chips: &[(Rect, copy::Target)]) -> Vec<Link> {
  chips
    .iter()
    .filter(|(_, target)| target.kind == copy::Kind::Link)
    // the link goes inside an escape sequence; one that could end it early is not drawn as one
    .filter(|(_, target)| !target.text.chars().any(char::is_control))
    .filter_map(|(area, target)| {
      let cells = (area.x..area.right())
        .map(|x| buffer.cell((x, area.y)).cloned())
        .collect::<Option<Vec<_>>>()?;
      Some(Link {
        x: area.x,
        y: area.y,
        url: target.text.clone(),
        cells,
      })
    })
    .collect()
}

pub(super) fn paint(out: &mut impl Write, links: &[Link]) -> io::Result<()> {
  if links.is_empty() {
    return Ok(());
  }
  queue!(out, SavePosition)?;
  for link in links {
    queue!(
      out,
      MoveTo(link.x, link.y),
      Print(format!("\x1b]8;;{}\x1b\\", link.url))
    )?;
    for cell in &link.cells {
      queue!(
        out,
        PrintStyledContent(StyledContent::new(
          cell.style().into_crossterm(),
          cell.symbol()
        ))
      )?;
    }
    queue!(out, Print("\x1b]8;;\x1b\\"), ResetColor)?;
  }
  queue!(out, RestorePosition)?;
  out.flush()
}
