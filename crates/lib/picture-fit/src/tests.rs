use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use model_wire::picture::Format;
use std::io::Cursor;

use super::{LONGEST_SIDE_LOOKED_AT, fitted};

fn encoded(side: (u32, u32), alpha: u8, format: ImageFormat) -> Vec<u8> {
    let image = RgbaImage::from_fn(side.0, side.1, |x, y| {
        Rgba([
            (x % 251) as u8,
            (y % 241) as u8,
            ((x * y) % 239) as u8,
            alpha,
        ])
    });
    let image = match format {
        ImageFormat::Jpeg => DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(image).to_rgb8()),
        _ => DynamicImage::ImageRgba8(image),
    };
    let mut bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut bytes), format)
        .unwrap();
    bytes
}

#[test]
fn a_screenshot_is_sent_as_a_copy_no_larger_than_the_model_looks_at() {
    let fitted = fitted(&encoded((1179, 2556), 255, ImageFormat::Png));
    let fitted = fitted.unwrap();
    assert_eq!((fitted.format, fitted.side), (Format::Png, (1179, 2556)));
    let copy = fitted.copy.unwrap();
    assert_eq!(copy.side.1, LONGEST_SIDE_LOOKED_AT);
    assert!(!copy.transparency_on_white);
    assert_eq!(model_wire::picture::format(&copy.bytes), Some(Format::Jpeg));
}

#[test]
fn a_jpeg_the_model_looks_at_whole_goes_as_it_is() {
    let fitted = fitted(&encoded((640, 480), 255, ImageFormat::Jpeg));
    assert!(fitted.unwrap().copy.is_none());
}

#[test]
fn what_shows_through_an_image_is_white_and_said_so() {
    let fitted = fitted(&encoded((1600, 10), 0, ImageFormat::Png));
    let copy = fitted.unwrap().copy.unwrap();
    assert!(copy.told().ends_with("its transparency shown on white"));
    let read = image::load_from_memory(&copy.bytes).unwrap().to_rgb8();
    assert!(
        read.pixels()
            .all(|pixel| pixel.0.iter().all(|channel| *channel > 250))
    );
}

#[test]
fn what_is_no_image_and_what_no_provider_takes_say_why() {
    let refused = |file: &[u8]| fitted(file).err().unwrap();
    assert!(refused(b"a note").contains("not a png"));
    assert!(refused(&encoded((8001, 1), 255, ImageFormat::Png)).contains("8000 px on a side"));
}
