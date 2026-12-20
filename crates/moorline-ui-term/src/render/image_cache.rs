//! Terminal images (Sixel, Kitty, iTerm2) as gpui textures, one per `image_id`, converted
//! once and dropped from the GPU atlas when they leave the screen.

use gpui::RenderImage;
use moorline_api::term::ImagePlacement;
use std::collections::HashMap;
use std::sync::Arc;

/// Largest image turned into a texture (pixels); bigger ones are skipped.
const MAX_IMAGE_PIXELS: u64 = 4096 * 4096;

#[derive(Default)]
pub(crate) struct ImageCache {
    textures: HashMap<u64, (Arc<Vec<u8>>, Arc<RenderImage>)>,
}

impl ImageCache {
    /// The texture of `placement`, made on first use.
    pub(crate) fn texture(&mut self, placement: &ImagePlacement) -> Option<Arc<RenderImage>> {
        if let Some((rgba, image)) = self.textures.get(&placement.image_id)
            && Arc::ptr_eq(rgba, &placement.rgba)
        {
            return Some(image.clone());
        }
        let image = to_render_image(placement)?;
        self.textures
            .insert(placement.image_id, (placement.rgba.clone(), image.clone()));
        Some(image)
    }

    /// Forgets textures whose ids are not in `shown`; returns them for the atlas to drop.
    pub(crate) fn retain(&mut self, shown: &[u64]) -> Vec<Arc<RenderImage>> {
        let gone: Vec<u64> = self
            .textures
            .keys()
            .filter(|id| !shown.contains(id))
            .copied()
            .collect();
        gone.iter()
            .filter_map(|id| self.textures.remove(id))
            .map(|(_, image)| image)
            .collect()
    }
}

/// RGBA8 from the model to the BGRA8 frame gpui uploads.
fn to_render_image(placement: &ImagePlacement) -> Option<Arc<RenderImage>> {
    let pixels = u64::from(placement.width_px) * u64::from(placement.height_px);
    if pixels == 0 || pixels > MAX_IMAGE_PIXELS {
        return None;
    }
    if u64::try_from(placement.rgba.len()).ok()? != pixels * 4 {
        tracing::debug!(
            image = placement.image_id,
            "terminal image size does not match its pixels"
        );
        return None;
    }
    let mut bgra = placement.rgba.as_ref().clone();
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(placement.width_px, placement.height_px, bgra)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placement(id: u64, width: u32, height: u32, rgba: Vec<u8>) -> ImagePlacement {
        ImagePlacement {
            image_id: id,
            row: 0,
            col: 0,
            cols: 2,
            rows: 1,
            z_index: 0,
            rgba: Arc::new(rgba),
            width_px: width,
            height_px: height,
        }
    }

    #[test]
    fn textures_are_converted_once_and_swapped_to_bgra() {
        let mut cache = ImageCache::default();
        let red = placement(7, 1, 1, vec![255, 0, 0, 255]);
        let first = cache.texture(&red).unwrap();
        assert_eq!(first.as_bytes(0), Some(&[0u8, 0, 255, 255][..]));
        let again = cache.texture(&red).unwrap();
        assert!(Arc::ptr_eq(&first, &again));
        assert_eq!(cache.retain(&[7]).len(), 0);
        assert_eq!(cache.retain(&[]).len(), 1);
    }

    #[test]
    fn broken_or_huge_images_are_skipped() {
        let mut cache = ImageCache::default();
        assert!(cache.texture(&placement(1, 2, 2, vec![0; 3])).is_none());
        assert!(cache.texture(&placement(2, 0, 0, vec![])).is_none());
        assert!(cache.texture(&placement(3, 5000, 5000, vec![])).is_none());
    }
}
