//! A frame with a Sixel image and a Kitty image (cells are 8×16 px).

use crate::common::terminal;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use moorline_api::term::ImagePlacement;

/// 16×12 px, red: two sixel bands of six rows, sixteen full columns each.
const SIXEL_RED: &[u8] = b"\x1bPq\"1;1;16;12#0;2;100;0;0#0!16~-#0!16~\x1b\\";

/// 16×32 px of one colour, sent as raw RGBA (`f=32`), placed at the cursor (`a=T`), quietly.
fn kitty_image(rgba: [u8; 4]) -> Vec<u8> {
    let pixels: Vec<u8> = rgba.iter().copied().cycle().take(16 * 32 * 4).collect();
    let payload = STANDARD.encode(pixels);
    format!("\x1b_Gf=32,s=16,v=32,a=T,q=2;{payload}\x1b\\").into_bytes()
}

fn by_size(images: &[ImagePlacement], width: u32, height: u32) -> &ImagePlacement {
    images
        .iter()
        .find(|image| (image.width_px, image.height_px) == (width, height))
        .unwrap_or_else(|| panic!("no {width}×{height} image in {images:?}"))
}

#[test]
fn sixel_and_kitty_images_become_placements() {
    let mut t = terminal();
    t.advance(b"sixel:");
    t.advance(SIXEL_RED);
    t.advance(b"\r\nkitty:");
    t.advance(&kitty_image([0, 255, 0, 255]));
    let images = t.images();
    assert_eq!(images.len(), 2, "{images:?}");
    let sixel = by_size(&images, 16, 12);
    assert_eq!((sixel.row, sixel.col, sixel.cols, sixel.rows), (0, 6, 2, 1));
    assert_eq!(sixel.rgba.len(), 16 * 12 * 4);
    assert_eq!(&sixel.rgba[..4], &[255, 0, 0, 255]);
    let kitty = by_size(&images, 16, 32);
    assert_eq!((kitty.col, kitty.cols, kitty.rows), (6, 2, 2));
    assert!(kitty.row > sixel.row);
    assert!(kitty.rgba.chunks(4).all(|pixel| pixel == [0, 255, 0, 255]));
    assert_ne!(sixel.image_id, kitty.image_id);
    let again: Vec<u64> = t.images().iter().map(|image| image.image_id).collect();
    let first: Vec<u64> = images.iter().map(|image| image.image_id).collect();
    assert_eq!(again, first, "ids stay stable for the view's texture cache");
}

#[test]
fn an_image_cut_by_the_viewport_keeps_its_full_placement() {
    let mut t = terminal();
    t.advance(&kitty_image([0, 0, 255, 255]));
    let placed = t.images();
    assert_eq!(placed.len(), 1);
    assert_eq!((placed[0].row, placed[0].rows), (0, 2));
    // Scroll by one line: the image's first row leaves the screen, its second stays.
    let to_bottom = usize::try_from(23 - t.cursor().row).unwrap();
    t.advance("\r\n".repeat(to_bottom + 1).as_bytes());
    let cut = t.images();
    assert_eq!(cut.len(), 1, "{cut:?}");
    assert_eq!((cut[0].row, cut[0].rows), (-1, 2));
    assert_eq!(cut[0].image_id, placed[0].image_id);
    t.advance("\r\n".repeat(24).as_bytes());
    assert!(t.images().is_empty());
    t.scroll_to(t.scrollback_len());
    assert_eq!(t.images().len(), 1, "the image is in the scrollback");
}

/// A 4×2 px magenta PNG.
const PNG_MAGENTA: &str = "iVBORw0KGgoAAAANSUhEUgAAAAQAAAACCAIAAADwyuo0AAAAEElEQVR4nGP4z/AfjhiQOQDPSg/x91bjWQAAAABJRU5ErkJggg==";

#[test]
fn an_iterm2_inline_png_is_decoded() {
    let mut t = terminal();
    t.advance(format!("\x1b]1337;File=inline=1:{PNG_MAGENTA}\x07").as_bytes());
    let images = t.images();
    assert_eq!(images.len(), 1, "{images:?}");
    let image = &images[0];
    assert_eq!((image.width_px, image.height_px), (4, 2));
    assert_eq!((image.cols, image.rows), (1, 1));
    assert!(
        image
            .rgba
            .chunks(4)
            .all(|pixel| pixel == [255, 0, 255, 255])
    );
}
