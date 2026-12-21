//! Decoded pixels of the images on screen, by image and crop: an image is decoded once, and a
//! crop (Kitty source rectangle) is cut once, so ids stay stable for the view's texture cache.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use wezterm_term::image::{ImageData, ImageDataType};

/// Which pixels of which image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ImageKey {
    hash: [u8; 32],
    /// x0, y0, x1, y1 in pixels; the whole image is `FULL`.
    crop: [u32; 4],
}

const FULL: [u32; 4] = [0, 0, u32::MAX, u32::MAX];
/// Largest image shown, in RGBA bytes (a 4K frame is 33 MB): wezterm already holds every image,
/// and this cache would hold a second copy.
const MAX_IMAGE_BYTES: u64 = 128 << 20;

#[derive(Clone)]
pub(super) struct Decoded {
    pub(super) id: u64,
    pub(super) rgba: Arc<Vec<u8>>,
    pub(super) width: u32,
    pub(super) height: u32,
}

/// Decoded pixels of the images on screen, by image and crop.
#[derive(Default)]
pub(super) struct ImageCache {
    decoded: HashMap<ImageKey, Decoded>,
}

impl ImageCache {
    pub(super) fn get(
        &mut self,
        data: &ImageData,
        texture: [f32; 4],
    ) -> Option<(ImageKey, Decoded)> {
        let hash = data.hash();
        let full_key = ImageKey { hash, crop: FULL };
        let full = match self.decoded.entry(full_key) {
            Entry::Occupied(known) => known.get().clone(),
            Entry::Vacant(slot) => {
                let (rgba, width, height) = decode(data)?;
                let image = Decoded {
                    id: image_id(&full_key),
                    rgba: Arc::new(rgba),
                    width,
                    height,
                };
                slot.insert(image).clone()
            }
        };
        let crop = pixel_crop(texture, full.width, full.height);
        if crop == [0, 0, full.width, full.height] {
            return Some((full_key, full));
        }
        let key = ImageKey { hash, crop };
        let image = self
            .decoded
            .entry(key)
            .or_insert_with(|| cropped(&full, crop, image_id(&key)));
        Some((key, image.clone()))
    }

    /// Forgets images no longer on screen (the full image stays while a crop of it is used).
    pub(super) fn retain(&mut self, used: &[ImageKey]) {
        self.decoded.retain(|key, _| {
            used.iter()
                .any(|u| u == key || (key.crop == FULL && u.hash == key.hash))
        });
    }
}

fn image_id(key: &ImageKey) -> u64 {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

/// RGBA8 pixels of the first frame, unless the image is larger than `MAX_IMAGE_BYTES`.
fn decode(data: &ImageData) -> Option<(Vec<u8>, u32, u32)> {
    let encoded = match &*data.data() {
        ImageDataType::Rgba8 {
            data,
            width,
            height,
            ..
        } => return fits(*width, *height).then(|| (data.clone(), *width, *height)),
        ImageDataType::AnimRgba8 {
            frames,
            width,
            height,
            ..
        } => {
            let frame = frames.first().filter(|_| fits(*width, *height));
            return frame.map(|frame| (frame.clone(), *width, *height));
        }
        ImageDataType::EncodedFile(bytes) => bytes.clone(),
        ImageDataType::EncodedLease(lease) => lease.get_data().ok()?,
    };
    decode_file(encoded)
}

/// Decodes an image file (PNG, GIF, …) once its header shows that the pixels fit.
fn decode_file(encoded: Vec<u8>) -> Option<(Vec<u8>, u32, u32)> {
    let image = ImageDataType::EncodedFile(encoded);
    let (width, height) = image.dimensions().ok()?;
    if !fits(width, height) {
        return None;
    }
    match image.decode() {
        ImageDataType::Rgba8 {
            data,
            width,
            height,
            ..
        } => Some((data, width, height)),
        ImageDataType::AnimRgba8 {
            mut frames,
            width,
            height,
            ..
        } if !frames.is_empty() => Some((frames.swap_remove(0), width, height)),
        _ => None,
    }
}

fn fits(width: u32, height: u32) -> bool {
    // Saturating: a header can claim 2^32 - 1 pixels a side, and u64 overflows at the × 4.
    let bytes = u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(4);
    let fits = bytes <= MAX_IMAGE_BYTES;
    if !fits {
        tracing::debug!(width, height, "image too large to show");
    }
    fits
}

fn pixel_crop(texture: [f32; 4], width: u32, height: u32) -> [u32; 4] {
    let at = |value: f32, size: u32, round: fn(f32) -> f32| {
        let size_f = size as f32;
        (round(value.clamp(0.0, 1.0) * size_f) as u32).min(size)
    };
    let crop = [
        at(texture[0], width, f32::floor),
        at(texture[1], height, f32::floor),
        at(texture[2], width, f32::ceil),
        at(texture[3], height, f32::ceil),
    ];
    if crop[2] <= crop[0] || crop[3] <= crop[1] {
        [0, 0, width, height]
    } else {
        crop
    }
}

fn cropped(full: &Decoded, crop: [u32; 4], id: u64) -> Decoded {
    let [x0, y0, x1, y1] = crop.map(|v| v as usize);
    let stride = full.width as usize * 4;
    let mut rgba = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
    for y in y0..y1 {
        let row = y * stride;
        rgba.extend_from_slice(
            full.rgba
                .get(row + x0 * 4..row + x1 * 4)
                .unwrap_or_default(),
        );
    }
    Decoded {
        id,
        rgba: Arc::new(rgba),
        width: crop[2] - crop[0],
        height: crop[3] - crop[1],
    }
}

#[cfg(test)]
mod tests;
