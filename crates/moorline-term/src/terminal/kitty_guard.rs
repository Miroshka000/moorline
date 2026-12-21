//! Kitty graphics may name a local file, a temporary file (deleted once read) or shared memory to
//! take an image from. Over SSH the terminal runs on this machine, so those names are this
//! machine's, chosen by whatever the server prints: such requests are dropped before wezterm sees
//! them, and so is compressed data, which a few KiB can inflate to gigabytes before any size
//! check. Images sent in the stream itself still work. Security finding I5-01
//! (`docs/security/findings.md`).

use termwiz::escape::Action;
use termwiz::escape::apc::{KittyImage, KittyImageCompression, KittyImageData, KittyImageTransmit};

/// Whether wezterm may apply `action`: false for a kitty image request this terminal refuses.
pub(super) fn allowed(action: &Action) -> bool {
    let Action::KittyImage(image) = action else {
        return true;
    };
    match image.as_ref() {
        KittyImage::TransmitData { transmit, .. }
        | KittyImage::TransmitDataAndDisplay { transmit, .. }
        | KittyImage::TransmitFrame { transmit, .. }
        | KittyImage::Query { transmit } => in_stream(transmit),
        KittyImage::Display { .. }
        | KittyImage::Delete { .. }
        | KittyImage::ComposeFrame { .. } => true,
    }
}

/// The image data came in the stream, uncompressed.
fn in_stream(transmit: &KittyImageTransmit) -> bool {
    matches!(
        transmit.data,
        KittyImageData::Direct(_) | KittyImageData::DirectBin(_)
    ) && matches!(transmit.compression, KittyImageCompression::None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use termwiz::escape::parser::Parser;

    fn actions(bytes: &[u8]) -> Vec<Action> {
        let mut parsed = Vec::new();
        Parser::new().parse(bytes, |action| parsed.push(action));
        parsed
    }

    #[test]
    fn only_uncompressed_images_in_the_stream_pass() {
        let path = "L3RtcC94"; // "/tmp/x"
        for refused in [
            format!("\x1b_Ga=q,i=1,t=f;{path}\x1b\\"),
            format!("\x1b_Ga=T,i=1,t=t,f=32,s=1,v=1;{path}\x1b\\"),
            format!("\x1b_Ga=t,i=1,t=s;{path}\x1b\\"),
            "\x1b_Ga=T,i=1,f=32,s=1,v=1,o=z;eJxjYGBgAAAABAAB\x1b\\".to_owned(),
        ] {
            let parsed = actions(refused.as_bytes());
            assert!(!parsed.iter().all(allowed), "{refused:?}: {parsed:?}");
        }
        for passed in [
            "\x1b_Ga=T,i=1,f=32,s=1,v=1;AAAA/w==\x1b\\",
            "\x1b_Ga=q,i=1,f=24,s=1,v=1;AAAA\x1b\\",
            "\x1b_Ga=p,i=1\x1b\\\x1b_Ga=d\x1b\\",
            "plain text\x1b[31m",
        ] {
            assert!(actions(passed.as_bytes()).iter().all(allowed), "{passed:?}");
        }
    }
}
