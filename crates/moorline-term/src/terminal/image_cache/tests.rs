use super::*;

fn raw(width: u32, height: u32, data: Vec<u8>) -> ImageData {
    ImageData::with_data(ImageDataType::Rgba8 {
        data,
        width,
        height,
        hash: [7; 32],
    })
}

#[test]
fn images_larger_than_the_limit_are_not_decoded() {
    assert!(fits(4096, 8192), "exactly MAX_IMAGE_BYTES");
    assert!(!fits(4096, 8193));
    assert!(!fits(u32::MAX, u32::MAX), "no overflow");
    let huge = raw(70_000, 70_000, Vec::new());
    assert!(decode(&huge).is_none());
    assert!(
        ImageCache::default()
            .get(&huge, [0.0, 0.0, 1.0, 1.0])
            .is_none()
    );
    let small = raw(1, 1, vec![1, 2, 3, 4]);
    assert_eq!(decode(&small), Some((vec![1, 2, 3, 4], 1, 1)));
}
