//! The screen a demo terminal starts with: a prompt, colourful `ls`, a hyperlink, every text
//! attribute and an image.

use super::FakeTerminal;
use moorline_api::term::{ImagePlacement, TermSize, TerminalModel};
use std::sync::Arc;

/// Link on the demo screen (OSC 8).
pub const DEMO_LINK: &str = "https://example.com/moorline/docs";

const DEMO_OUTPUT: &str = concat!(
    "\x1b]0;deploy@web-1: ~\x07",
    "\x1b]133;A\x07\x1b[1;32mdeploy@web-1\x1b[0m:\x1b[1;34m~\x1b[0m$ ls --color\r\n",
    "\x1b]133;C\x07\x1b[1;34mapp\x1b[0m  \x1b[1;32mdeploy.sh\x1b[0m  notes.txt  ",
    "\x1b[1;36mcurrent\x1b[0m\r\n",
    "\x1b]133;D;0\x07",
    "\x1b]133;A\x07\x1b[1;32mdeploy@web-1\x1b[0m:\x1b[1;34m~\x1b[0m$ cat motd\r\n",
    "\x1b]133;C\x07Docs: \x1b]8;;https://example.com/moorline/docs\x1b\\",
    "\x1b[4;36mhttps://example.com/moorline/docs\x1b[0m\x1b]8;;\x1b\\\r\n",
    "Colors: \x1b[38;2;255;128;0mtruecolor\x1b[0m \x1b[38;5;196m256-color\x1b[0m ",
    "\x1b[30;46mansi bg\x1b[0m \x1b[7minverse\x1b[0m\r\n",
    "Styles: \x1b[1mbold\x1b[0m \x1b[2mdim\x1b[0m \x1b[3mitalic\x1b[0m \x1b[4munderline\x1b[0m ",
    "\x1b[4:3;58;5;196mcurly\x1b[0m \x1b[21mdouble\x1b[0m \x1b[9mstrike\x1b[0m \x1b[53moverline\x1b[0m\r\n",
    "Image:\r\n\r\n\r\n\r\n",
    "\x1b]133;D;0\x07",
    "\x1b]133;A\x07\x1b[1;32mdeploy@web-1\x1b[0m:\x1b[1;34m~\x1b[0m$ ",
);

/// Image size in cells and pixels.
const IMAGE_COLS: u16 = 12;
const IMAGE_ROWS: u16 = 3;
const IMAGE_WIDTH: u32 = 96;
const IMAGE_HEIGHT: u32 = 48;

impl FakeTerminal {
    /// A terminal showing the demo screen (prompt, `ls`, a link, colours, styles) with an image.
    pub fn demo(size: TermSize, scrollback_lines: usize) -> Self {
        let mut terminal = Self::blank(size, scrollback_lines);
        terminal.advance(DEMO_OUTPUT.as_bytes());
        let image_line = terminal.lines.len().saturating_sub(4);
        terminal.images.push(ImagePlacement {
            image_id: 1,
            row: i64::try_from(image_line).unwrap_or(0),
            col: 0,
            cols: IMAGE_COLS,
            rows: IMAGE_ROWS,
            z_index: 0,
            rgba: Arc::new(checkerboard()),
            width_px: IMAGE_WIDTH,
            height_px: IMAGE_HEIGHT,
        });
        terminal.take_events();
        terminal
    }
}

/// A two-colour checkerboard in RGBA8.
fn checkerboard() -> Vec<u8> {
    let mut rgba = Vec::new();
    for y in 0..IMAGE_HEIGHT {
        for x in 0..IMAGE_WIDTH {
            let light = (x / 12 + y / 12) % 2 == 0;
            let pixel = if light {
                [0x3b, 0x82, 0xf6, 0xff]
            } else {
                [0x1e, 0x29, 0x3b, 0xff]
            };
            rgba.extend_from_slice(&pixel);
        }
    }
    rgba
}
